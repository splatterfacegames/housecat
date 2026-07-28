//! Database migrations

use rusqlite::Connection;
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

    // Run migrations sequentially
    eprintln!("Running migrations from {} to {}", current + 1, SCHEMA_VERSION);
    for version in (current + 1)..=SCHEMA_VERSION {
        run_migration(conn, version)?;
    }

    Ok(())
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
