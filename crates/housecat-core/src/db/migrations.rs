//! Database migrations

use rusqlite::{Connection, OptionalExtension};
use thiserror::Error;

use super::schema::SCHEMA_VERSION;

#[derive(Error, Debug)]
pub enum MigrationError {
    #[error("Database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    
    #[error("Migration {0} failed: {1}")]
    MigrationFailed(i32, String),
    
    #[error("Cannot downgrade from version {0} to {1}")]
    CannotDowngrade(i32, i32),
}

pub type MigrationResult<T> = Result<T, MigrationError>;

/// Get current database schema version
pub fn get_version(conn: &Connection) -> MigrationResult<i32> {
    let version: i32 = conn.query_row(
        "SELECT MAX(version) FROM schema_version",
        [],
        |row| row.get(0),
    ).unwrap_or(0);
    
    Ok(version)
}

/// Run all pending migrations
pub fn migrate(conn: &mut Connection) -> MigrationResult<()> {
    let current = get_version(conn)?;

    eprintln!("Database schema version: current={}, target={}", current, SCHEMA_VERSION);

    if current > SCHEMA_VERSION {
        return Err(MigrationError::CannotDowngrade(current, SCHEMA_VERSION));
    }

    if current == SCHEMA_VERSION {
        eprintln!("Database is up to date, no migrations needed");
        return Ok(());
    }

    // A schema change is about to happen. The startup backup keeps only
    // `DEFAULT_KEEP` rotations and the app may restart many times before a
    // migration-induced problem is noticed, so take a snapshot that the
    // rotation cannot reach (`prune_old_backups` only removes files with the
    // `housecat-` prefix; this one is deliberately named differently).
    pre_migration_snapshot(conn, SCHEMA_VERSION);

    migrate_to(conn, SCHEMA_VERSION)
}

/// Run migrations sequentially up to and including `target`.
///
/// Production code calls [`migrate`]; this exists so the migration test
/// harness can construct a database pinned at a historical schema version.
/// It deliberately does *not* take the pre-migration snapshot.
#[doc(hidden)]
pub fn migrate_to(conn: &mut Connection, target: i32) -> MigrationResult<()> {
    let current = get_version(conn)?;

    if current > target {
        return Err(MigrationError::CannotDowngrade(current, target));
    }

    if current == target {
        return Ok(());
    }

    eprintln!("Running migrations from {} to {}", current + 1, target);
    for version in (current + 1)..=target {
        run_migration(conn, version)?;
    }

    Ok(())
}

/// Copy the database to `backups/pre-v<target>-<timestamp>.db` next to it,
/// using `VACUUM INTO` (safe on an open connection).
///
/// Best-effort: a failure here is logged loudly but does not abort the
/// migration. Refusing to start the application because a backup directory is
/// not writable is a worse outcome than proceeding, and `backup_on_startup`
/// has already taken a rotating copy earlier in the same boot.
fn pre_migration_snapshot(conn: &Connection, target: i32) {
    use std::path::Path;

    let path = match conn.path() {
        Some(p) if !p.is_empty() && p != ":memory:" => p.to_string(),
        // In-memory database: nothing to snapshot.
        _ => return,
    };

    let db_path = Path::new(&path);
    let Some(dir) = db_path.parent() else { return };

    // `backups/` sits next to the database file, matching `init.rs`.
    let backups_dir = dir.join("backups");
    if let Err(e) = std::fs::create_dir_all(&backups_dir) {
        eprintln!("WARNING: could not create {:?} for pre-migration snapshot: {}", backups_dir, e);
        return;
    }

    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let dest = backups_dir.join(format!("pre-v{}-{}.db", target, stamp));

    // VACUUM INTO refuses to overwrite an existing file.
    if dest.exists() {
        if let Err(e) = std::fs::remove_file(&dest) {
            eprintln!("WARNING: could not replace {:?}: {}", dest, e);
            return;
        }
    }

    match conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()]) {
        Ok(_) => eprintln!("Pre-migration snapshot written to {:?}", dest),
        Err(e) => eprintln!("WARNING: pre-migration snapshot failed: {}", e),
    }
}

/// Run a specific migration
fn run_migration(conn: &mut Connection, version: i32) -> MigrationResult<()> {
    let tx = conn.transaction()?;
    
    match version {
        // Version 1 is the initial schema, handled by schema.rs
        1 => {},

        // Version 2: Add staged column to segments for commit flow
        // (column may already exist in base schema for new databases)
        2 => {
            eprintln!("Migration 2: Adding staged column to segments table (if not exists)");
            let has_column: bool = tx.query_row(
                "SELECT COUNT(*) > 0 FROM pragma_table_info('segments') WHERE name = 'staged'",
                [],
                |row| row.get(0),
            ).unwrap_or(false);

            if !has_column {
                tx.execute_batch(r#"
                    ALTER TABLE segments ADD COLUMN staged INTEGER NOT NULL DEFAULT 0;
                "#)?;
                eprintln!("Migration 2: Added staged column");
            } else {
                eprintln!("Migration 2: staged column already exists, skipping");
            }
        },

        // Version 3: Add LLM-integrated translation workflow tables
        3 => {
            eprintln!("Migration 3: Adding LLM translation workflow tables");
            tx.execute_batch(r#"
                -- Character Card Groups
                CREATE TABLE IF NOT EXISTS character_card_groups (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    description TEXT,
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
                );

                -- Character Cards (must be created before segment_revisions due to FK)
                CREATE TABLE IF NOT EXISTS character_cards (
                    id TEXT PRIMARY KEY,
                    group_id TEXT,
                    name TEXT NOT NULL,
                    voice_profile TEXT NOT NULL,
                    vocabulary_notes TEXT,
                    example_segment_ids TEXT NOT NULL DEFAULT '[]',
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                    FOREIGN KEY (group_id) REFERENCES character_card_groups(id) ON DELETE SET NULL
                );

                CREATE INDEX IF NOT EXISTS idx_cc_group ON character_cards(group_id);
                CREATE INDEX IF NOT EXISTS idx_cc_name ON character_cards(name);

                -- Translation Prompts (must be created before segment_revisions due to FK)
                CREATE TABLE IF NOT EXISTS translation_prompts (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    version INTEGER NOT NULL DEFAULT 1,
                    model_target TEXT NOT NULL DEFAULT 'any' CHECK (model_target IN ('translategemma', 'gemma4', 'any')),
                    system_prompt TEXT NOT NULL,
                    user_template TEXT NOT NULL,
                    character_card_ids TEXT NOT NULL DEFAULT '[]',
                    parent_id TEXT,
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                    FOREIGN KEY (parent_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
                );

                CREATE INDEX IF NOT EXISTS idx_tp_name ON translation_prompts(name);
                CREATE INDEX IF NOT EXISTS idx_tp_model_target ON translation_prompts(model_target);
                CREATE INDEX IF NOT EXISTS idx_tp_parent ON translation_prompts(parent_id);
                CREATE INDEX IF NOT EXISTS idx_tp_name_version ON translation_prompts(name, version);

                -- Segment Revisions
                CREATE TABLE IF NOT EXISTS segment_revisions (
                    id TEXT PRIMARY KEY,
                    segment_id TEXT NOT NULL,
                    version INTEGER NOT NULL,
                    target_text TEXT NOT NULL,
                    source_type TEXT NOT NULL CHECK (source_type IN ('human', 'mt', 'refinement', 'import')),
                    character_card_id TEXT,
                    prompt_id TEXT,
                    notes TEXT,
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    created_by TEXT,
                    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
                    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE SET NULL,
                    FOREIGN KEY (prompt_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
                );

                CREATE INDEX IF NOT EXISTS idx_sr_segment ON segment_revisions(segment_id);
                CREATE INDEX IF NOT EXISTS idx_sr_segment_version ON segment_revisions(segment_id, version);
                CREATE INDEX IF NOT EXISTS idx_sr_character_card ON segment_revisions(character_card_id);
                CREATE INDEX IF NOT EXISTS idx_sr_prompt ON segment_revisions(prompt_id);
                CREATE INDEX IF NOT EXISTS idx_sr_source_type ON segment_revisions(source_type);

                -- Project-Character Card Links
                CREATE TABLE IF NOT EXISTS project_character_cards (
                    project_id TEXT NOT NULL,
                    character_card_id TEXT NOT NULL,
                    PRIMARY KEY (project_id, character_card_id),
                    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
                    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
                );
            "#)?;
            eprintln!("Migration 3: Successfully added LLM translation workflow tables");
        },

        // Version 4: Add is_deleted column to translation_prompts for soft delete support
        // (column may already exist in base schema for new databases)
        4 => {
            eprintln!("Migration 4: Adding is_deleted column to translation_prompts (if not exists)");
            // Check if column already exists
            let has_column: bool = tx.query_row(
                "SELECT COUNT(*) > 0 FROM pragma_table_info('translation_prompts') WHERE name = 'is_deleted'",
                [],
                |row| row.get(0),
            ).unwrap_or(false);

            if !has_column {
                tx.execute_batch(r#"
                    ALTER TABLE translation_prompts ADD COLUMN is_deleted INTEGER NOT NULL DEFAULT 0;
                "#)?;
                eprintln!("Migration 4: Added is_deleted column");
            } else {
                eprintln!("Migration 4: is_deleted column already exists, skipping");
            }
            // Create index (IF NOT EXISTS handles idempotency)
            tx.execute_batch(r#"
                CREATE INDEX IF NOT EXISTS idx_tp_deleted ON translation_prompts(is_deleted);
            "#)?;
            eprintln!("Migration 4: Successfully completed");
        },

        // Version 5: Voice model -- characters, phases, aliases, phase
        // boundaries, plus speaker/phase columns on segments and voice-scope
        // keys on translation_units.
        //
        // Purely additive: no table rebuilds, no data rewrites, no DROP.
        // Every ALTER is an ADD COLUMN with no DEFAULT, which is O(1)
        // metadata-only in SQLite and legal under `PRAGMA foreign_keys = ON`
        // precisely because the implied default is NULL.
        5 => {
            eprintln!("Migration 5: Adding voice model tables and columns");

            // Tables first: the ADD COLUMNs below reference them.
            tx.execute_batch(r#"
                CREATE TABLE IF NOT EXISTS characters (
                    id TEXT PRIMARY KEY,
                    key TEXT NOT NULL UNIQUE,
                    name TEXT NOT NULL,
                    series TEXT,
                    description TEXT,
                    is_placeholder INTEGER NOT NULL DEFAULT 0,
                    default_phase_id TEXT,
                    notes TEXT,
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
                );

                CREATE INDEX IF NOT EXISTS idx_char_name ON characters(name);
                CREATE INDEX IF NOT EXISTS idx_char_series ON characters(series);

                CREATE TABLE IF NOT EXISTS character_phases (
                    id TEXT PRIMARY KEY,
                    character_id TEXT NOT NULL,
                    key TEXT NOT NULL,
                    phase_index INTEGER NOT NULL,
                    name TEXT NOT NULL,
                    description TEXT,
                    card_format TEXT,
                    card_json TEXT,
                    voice_spec TEXT,
                    example_segment_ids TEXT NOT NULL DEFAULT '[]',
                    legacy_file_id TEXT,
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                    UNIQUE (character_id, key),
                    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE
                );

                CREATE INDEX IF NOT EXISTS idx_cp_character ON character_phases(character_id, phase_index);
                CREATE INDEX IF NOT EXISTS idx_cp_legacy ON character_phases(legacy_file_id);

                CREATE TABLE IF NOT EXISTS character_aliases (
                    id TEXT PRIMARY KEY,
                    character_id TEXT NOT NULL,
                    project_id TEXT,
                    alias TEXT NOT NULL,
                    alias_normalized TEXT NOT NULL,
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
                    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
                );

                CREATE UNIQUE INDEX IF NOT EXISTS idx_ca_unique
                    ON character_aliases(IFNULL(project_id, ''), alias_normalized);
                CREATE INDEX IF NOT EXISTS idx_ca_character ON character_aliases(character_id);

                CREATE TABLE IF NOT EXISTS project_characters (
                    project_id TEXT NOT NULL,
                    character_id TEXT NOT NULL,
                    default_phase_id TEXT,
                    PRIMARY KEY (project_id, character_id),
                    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
                    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
                    FOREIGN KEY (default_phase_id) REFERENCES character_phases(id) ON DELETE SET NULL
                );

                CREATE TABLE IF NOT EXISTS character_phase_boundaries (
                    id TEXT PRIMARY KEY,
                    project_id TEXT NOT NULL,
                    file_id TEXT NOT NULL,
                    character_id TEXT NOT NULL,
                    phase_id TEXT NOT NULL,
                    from_idx INTEGER NOT NULL,
                    from_segment_id TEXT,
                    note TEXT,
                    decided_by TEXT NOT NULL DEFAULT 'human' CHECK (decided_by IN ('human','agent')),
                    created_at TEXT NOT NULL DEFAULT (datetime('now')),
                    UNIQUE (file_id, character_id, from_idx),
                    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
                    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE,
                    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
                    FOREIGN KEY (phase_id) REFERENCES character_phases(id) ON DELETE CASCADE
                );

                CREATE INDEX IF NOT EXISTS idx_cpb_file ON character_phase_boundaries(file_id, character_id, from_idx);
                CREATE INDEX IF NOT EXISTS idx_cpb_project ON character_phase_boundaries(project_id);
            "#)?;

            // Columns. Each guarded, in the order they appear in SCHEMA_SQL so
            // a migrated database ends up with the same column ordering as a
            // fresh one.
            for (table, column, ddl) in [
                ("segments", "speaker_raw",
                 "ALTER TABLE segments ADD COLUMN speaker_raw TEXT"),
                ("segments", "speaker_id",
                 "ALTER TABLE segments ADD COLUMN speaker_id TEXT REFERENCES characters(id) ON DELETE SET NULL"),
                ("segments", "speaker_source",
                 "ALTER TABLE segments ADD COLUMN speaker_source TEXT"),
                ("segments", "phase_id",
                 "ALTER TABLE segments ADD COLUMN phase_id TEXT REFERENCES character_phases(id) ON DELETE SET NULL"),
                ("segments", "phase_source",
                 "ALTER TABLE segments ADD COLUMN phase_source TEXT"),
                ("translation_units", "voice_character_key",
                 "ALTER TABLE translation_units ADD COLUMN voice_character_key TEXT"),
                ("translation_units", "voice_phase_key",
                 "ALTER TABLE translation_units ADD COLUMN voice_phase_key TEXT"),
            ] {
                let has_column: bool = tx.query_row(
                    "SELECT COUNT(*) > 0 FROM pragma_table_info(?1) WHERE name = ?2",
                    rusqlite::params![table, column],
                    |row| row.get(0),
                ).unwrap_or(false);

                if !has_column {
                    tx.execute_batch(ddl)?;
                    eprintln!("Migration 5: Added {}.{}", table, column);
                } else {
                    eprintln!("Migration 5: {}.{} already exists, skipping", table, column);
                }
            }

            // Indexes over the new columns, necessarily after the ALTERs.
            // These are NOT in SCHEMA_SQL: that batch runs against existing
            // databases before migrations, where the columns do not yet exist.
            tx.execute_batch(r#"
                CREATE INDEX IF NOT EXISTS idx_seg_speaker ON segments(speaker_id);
                CREATE INDEX IF NOT EXISTS idx_seg_phase ON segments(phase_id);
                CREATE INDEX IF NOT EXISTS idx_seg_unattributed ON segments(project_id, speaker_raw);

                CREATE INDEX IF NOT EXISTS idx_tu_voice ON translation_units(voice_character_key, voice_phase_key);
                CREATE INDEX IF NOT EXISTS idx_tu_hash_voice
                    ON translation_units(source_hash, voice_character_key, voice_phase_key);
            "#)?;

            eprintln!("Migration 5: Successfully completed");
        },

        // Version 6: Atomic edit operation foundation.
        6 => {
            eprintln!("Migration 6: Adding operation journal and edit revision tokens");

            // A unique index is the durable backstop for history ordering. Do
            // not guess how to repair pre-existing duplicates: choosing or
            // renumbering a user revision would lose audit meaning. Report the
            // first concrete conflict and let the surrounding transaction roll
            // back every v6 schema statement.
            let duplicate: Option<(String, i64, i64)> = tx
                .query_row(
                    r#"
                    SELECT segment_id, version, COUNT(*)
                    FROM segment_revisions
                    GROUP BY segment_id, version
                    HAVING COUNT(*) > 1
                    ORDER BY segment_id, version
                    LIMIT 1
                    "#,
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;

            if let Some((segment_id, revision_version, count)) = duplicate {
                return Err(MigrationError::MigrationFailed(
                    version,
                    format!(
                        "duplicate segment revision versions prevent v6 migration: \
                         segment {segment_id} has version {revision_version} {count} times"
                    ),
                ));
            }

            tx.execute_batch(
                r#"
                ALTER TABLE segments
                    ADD COLUMN edit_revision INTEGER NOT NULL DEFAULT 0
                    CHECK (edit_revision >= 0);

                ALTER TABLE segment_revisions ADD COLUMN operation_id TEXT;
                ALTER TABLE segment_revisions ADD COLUMN edit_revision INTEGER;

                CREATE TABLE operations (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    actor_id TEXT NOT NULL,
                    request_schema INTEGER NOT NULL CHECK (request_schema > 0),
                    request_sha256 TEXT NOT NULL,
                    request_json TEXT NOT NULL,
                    outcome_json TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    committed_at TEXT NOT NULL
                );

                CREATE TABLE operation_changes (
                    operation_id TEXT NOT NULL,
                    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
                    entity_kind TEXT NOT NULL,
                    entity_id TEXT NOT NULL,
                    before_revision INTEGER CHECK (before_revision IS NULL OR before_revision >= 0),
                    after_revision INTEGER CHECK (after_revision IS NULL OR after_revision >= 0),
                    before_json TEXT,
                    after_json TEXT,
                    PRIMARY KEY (operation_id, ordinal),
                    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE CASCADE
                );

                CREATE TABLE edit_drafts (
                    client_id TEXT NOT NULL,
                    project_id TEXT NOT NULL,
                    segment_id TEXT NOT NULL,
                    base_revision INTEGER NOT NULL CHECK (base_revision >= 0),
                    generation INTEGER NOT NULL CHECK (generation >= 0),
                    latest_target TEXT NOT NULL,
                    pending_operation_id TEXT,
                    pending_generation INTEGER CHECK (
                        pending_generation IS NULL OR pending_generation >= 0
                    ),
                    pending_request_json TEXT,
                    state TEXT NOT NULL CHECK (
                        state IN ('dirty', 'pending', 'failed', 'conflict')
                    ),
                    error_code TEXT,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (client_id, segment_id)
                );

                CREATE UNIQUE INDEX idx_sr_segment_version_unique
                    ON segment_revisions(segment_id, version);
                CREATE INDEX idx_sr_operation
                    ON segment_revisions(operation_id);
                CREATE INDEX idx_operation_changes_entity
                    ON operation_changes(entity_kind, entity_id);
                CREATE INDEX idx_edit_drafts_project
                    ON edit_drafts(project_id);
                "#,
            )?;

            eprintln!("Migration 6: Successfully completed");
        },

        _ => {
            return Err(MigrationError::MigrationFailed(
                version,
                "Unknown migration version".to_string(),
            ));
        }
    }
    
    // Record migration
    tx.execute(
        "INSERT INTO schema_version (version) VALUES (?)",
        [version],
    )?;
    
    tx.commit()?;
    
    log::info!("Applied migration version {}", version);
    Ok(())
}

/// Migration definition for future use
#[derive(Debug)]
pub struct Migration {
    pub version: i32,
    pub description: &'static str,
    pub sql: &'static str,
}

/// List of all migrations
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        description: "Initial schema",
        sql: "", // Handled by schema.rs
    },
    Migration {
        version: 2,
        description: "Add staged column for commit flow",
        sql: "ALTER TABLE segments ADD COLUMN staged INTEGER NOT NULL DEFAULT 0;",
    },
    Migration {
        version: 3,
        description: "Add LLM translation workflow tables (segment_revisions, character_cards, character_card_groups, project_character_cards, translation_prompts)",
        sql: "", // Multi-statement migration handled in run_migration()
    },
    Migration {
        version: 4,
        description: "Add is_deleted column to translation_prompts for soft delete and versioning support",
        sql: "", // Multi-statement migration handled in run_migration()
    },
    Migration {
        version: 5,
        description: "Voice model: characters, character_phases, character_aliases, project_characters, character_phase_boundaries; speaker/phase columns on segments; voice scope keys on translation_units",
        sql: "", // Multi-statement migration handled in run_migration()
    },
    Migration {
        version: 6,
        description: "Atomic edit operation journal, revision tokens, and recoverable drafts",
        sql: "", // Multi-statement migration handled in run_migration()
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn test_get_version() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let version = get_version(&conn).unwrap();
        assert_eq!(version, 1);
    }
}
