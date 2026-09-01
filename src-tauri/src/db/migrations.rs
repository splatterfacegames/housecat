//! Database migrations

use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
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

    #[error("Failed to back up database before migration: {0}")]
    Backup(#[source] std::io::Error),

    #[error("Cannot back up an in-memory database")]
    InMemoryBackup,
}

pub type MigrationResult<T> = Result<T, MigrationError>;

/// Get current database schema version
pub fn get_version(conn: &Connection) -> MigrationResult<i32> {
    let version: i32 = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |row| {
            row.get(0)
        })
        .unwrap_or(0);

    Ok(version)
}

/// Run all pending migrations
pub fn migrate(conn: &mut Connection) -> MigrationResult<()> {
    migrate_transaction(conn)
}

/// Migrate a file-backed database, creating a durable copy before changing it.
/// The backup is named `database.bak-v<N>` where N is the current schema version.
pub fn migrate_with_backup(conn: &mut Connection, database_path: &Path) -> MigrationResult<()> {
    let current = get_version(conn)?;
    if current < SCHEMA_VERSION {
        create_migration_backup(conn, database_path, current)?;
    }
    migrate_transaction(conn)
}

fn migrate_transaction(conn: &mut Connection) -> MigrationResult<()> {
    let current = get_version(conn)?;

    println!(
        "Database schema version: current={}, target={}",
        current, SCHEMA_VERSION
    );

    if current > SCHEMA_VERSION {
        return Err(MigrationError::CannotDowngrade(current, SCHEMA_VERSION));
    }

    // Keep compatibility repair and every pending migration in one transaction.
    // This prevents a later failure from leaving DDL/data changes behind.
    let tx = conn.transaction()?;
    ensure_restore_publish_columns(&tx)?;
    if current == SCHEMA_VERSION {
        tx.commit()?;
        println!("Database is up to date, no migrations needed");
        return Ok(());
    }
    println!(
        "Running migrations from {} to {}",
        current + 1,
        SCHEMA_VERSION
    );
    for version in (current + 1)..=SCHEMA_VERSION {
        run_migration(&tx, version)?;
    }
    tx.commit()?;

    Ok(())
}

fn ensure_restore_publish_columns(conn: &Connection) -> MigrationResult<()> {
    if !column_exists(conn, "restore_journal", "publish_path")? {
        conn.execute(
            "ALTER TABLE restore_journal ADD COLUMN publish_path TEXT",
            [],
        )?;
    }
    if !column_exists(conn, "restore_journal", "publish_state")? {
        conn.execute("ALTER TABLE restore_journal ADD COLUMN publish_state TEXT NOT NULL DEFAULT 'not_started'", [])?;
    }
    Ok(())
}

/// Repair character-card tables from pre-project-card builds. This is kept
/// independent of schema_version because some affected databases recorded v3.
pub fn repair_legacy_character_cards(conn: &mut Connection) -> MigrationResult<()> {
    let version = get_version(conn)?;
    if version > 5 {
        return Err(MigrationError::CannotDowngrade(version, SCHEMA_VERSION));
    }
    if version >= 4 && !known_legacy_character_schema(conn)? {
        return Err(MigrationError::MigrationFailed(version, "schema version does not match known character-card lineage".into()));
    }
    if !table_exists(conn, "character_cards")? {
        return Ok(());
    }
    if column_exists(conn, "character_cards", "project_id")?
        && column_exists(conn, "character_cards", "avatar_path")?
        && column_exists(conn, "character_cards", "revision")?
        && column_exists(conn, "character_cards", "created_at")?
        && column_exists(conn, "character_cards", "modified_at")?
    {
        if table_exists(conn, "project_character_cards_legacy")?
            && !table_exists(conn, "project_character_cards")?
        {
            let tx = conn.transaction()?;
            tx.execute_batch("CREATE TABLE project_character_cards (
                project_id TEXT NOT NULL, character_card_id TEXT NOT NULL,
                PRIMARY KEY (project_id, character_card_id),
                FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
                FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
            );
            INSERT INTO project_character_cards SELECT project_id, character_card_id FROM project_character_cards_legacy;")?;
            tx.commit()?;
        }
        if version >= 4 {
            conn.execute("DELETE FROM schema_version WHERE version > ?", [SCHEMA_VERSION])?;
            conn.execute("INSERT OR IGNORE INTO schema_version (version) VALUES (?)", [SCHEMA_VERSION])?;
        }
        return Ok(());
    }
    let tx = conn.transaction()?;
    if !table_exists(&tx, "projects")? {
        return Err(MigrationError::MigrationFailed(3, "Cannot map legacy character cards: projects table is missing".into()));
    }
    if !table_exists(&tx, "project_character_cards")? {
        return Err(MigrationError::MigrationFailed(3, "Cannot map legacy character cards: project_character_cards is missing".into()));
    }
    let has_voice_profile = column_exists(&tx, "character_cards", "voice_profile")?;
    let has_created = column_exists(&tx, "character_cards", "created_at")?;
    let has_updated = column_exists(&tx, "character_cards", "updated_at")?;
    let has_modified = column_exists(&tx, "character_cards", "modified_at")?;
    let has_data = column_exists(&tx, "character_cards", "data")?;
    let data_expr = if has_data && has_voice_profile {
        "json_set(c.data, '$.voice_profile', c.voice_profile)".to_string()
    } else if has_data {
        "c.data".to_string()
    } else if has_voice_profile {
        "json_object('name', c.name, 'description', c.voice_profile, 'voice_profile', c.voice_profile)".to_string()
    } else {
        return Err(MigrationError::MigrationFailed(3, "Cannot preserve legacy character card: no data or voice_profile column".into()));
    };
    tx.execute_batch("ALTER TABLE character_cards RENAME TO character_cards_legacy;")?;
    // Keep the historical many-to-many graph intact as an archive; the
    // current card contract has one canonical project_id, while all original
    // associations remain queryable for later per-project linking.
    tx.execute_batch("ALTER TABLE project_character_cards RENAME TO project_character_cards_legacy;")?;
    tx.execute_batch(CHARACTER_CARD_TABLES)?;
    let project_expr = "(SELECT pcc.project_id FROM project_character_cards_legacy pcc WHERE pcc.character_card_id = c.id ORDER BY pcc.project_id LIMIT 1)";
    let created_expr = if has_created { "c.created_at" } else { "strftime('%Y-%m-%dT%H:%M:%SZ','now')" };
    let modified_expr = if has_updated { "c.updated_at" } else if has_modified { "c.modified_at" } else { "strftime('%Y-%m-%dT%H:%M:%SZ','now')" };
    tx.execute_batch(&format!(
        "INSERT INTO character_cards (id, project_id, name, data, avatar_path, revision, created_at, modified_at)
         SELECT c.id, {project_expr}, c.name, {data_expr}, NULL, 1,
                {created_expr}, {modified_expr}
         FROM character_cards_legacy c;"
    ))?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS project_character_cards (
        project_id TEXT NOT NULL,
        character_card_id TEXT NOT NULL,
        PRIMARY KEY (project_id, character_card_id),
        FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
        FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
    );
    INSERT INTO project_character_cards (project_id, character_card_id)
      SELECT project_id, character_card_id FROM project_character_cards_legacy;")?;
    if version >= 4 {
        tx.execute("DELETE FROM schema_version WHERE version > ?", [SCHEMA_VERSION])?;
        tx.execute("INSERT OR IGNORE INTO schema_version (version) VALUES (?)", [SCHEMA_VERSION])?;
    }
    tx.commit()?;
    Ok(())
}

/// Run a specific migration
fn run_migration(conn: &Connection, version: i32) -> MigrationResult<()> {
    match version {
        // Version 1 is the initial schema, handled by schema.rs
        1 => {}

        // Version 2: Add staged column to segments for commit flow
        2 => {
            // A database created from the current schema already has the column;
            // only databases created before it need the ALTER.
            if !column_exists(conn, "segments", "staged")? {
                conn.execute_batch(
                    r#"
                    ALTER TABLE segments ADD COLUMN staged INTEGER NOT NULL DEFAULT 0;
                "#,
                )?;
            }
        }

        // Version 3: Character cards, card revisions, speaker links, rework queue
        3 => {
            // Repair early development databases whose existing card table
            // predates project ownership before creating the project index.
            // Database startup performs the full lineage repair; this fallback
            // keeps direct migration callers safe for the additive case.
            if table_exists(conn, "character_cards")?
                && !column_exists(conn, "character_cards", "project_id")?
            {
                if !column_exists(conn, "character_cards", "name")? {
                    // An object with the character-card name but none of its
                    // required columns is a malformed legacy schema. Preserve
                    // the transactional failure contract with a SQLite error.
                    conn.execute_batch("ALTER TABLE character_cards ADD COLUMN id TEXT")?;
                }
                conn.execute_batch(
                    "ALTER TABLE character_cards ADD COLUMN project_id TEXT NOT NULL DEFAULT '';",
                )?;
            }
            conn.execute_batch(CHARACTER_CARD_TABLES)?;
        }

        _ => {
            return Err(MigrationError::MigrationFailed(
                version,
                "Unknown migration version".to_string(),
            ));
        }
    }

    // Record migration
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (?)",
        [version],
    )?;

    log::info!("Applied migration version {}", version);
    Ok(())
}

const MAX_MIGRATION_BACKUPS: usize = 5;

fn create_migration_backup(
    conn: &Connection,
    database_path: &Path,
    current_version: i32,
) -> MigrationResult<PathBuf> {
    if database_path == Path::new(":memory:") {
        return Err(MigrationError::InMemoryBackup);
    }
    let parent = database_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(MigrationError::Backup)?;
    let file_name = database_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("housecat.db");
    let backup_path = loop {
        let candidate = unique_backup_path(parent, file_name, current_version);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => break candidate,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(MigrationError::Backup(error)),
        }
    };
    let result = (|| -> MigrationResult<()> {
        let mut dest = Connection::open(&backup_path)
            .map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        let backup = rusqlite::backup::Backup::new(conn, &mut dest)
            .map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        backup
            .run_to_completion(100, std::time::Duration::from_millis(10), None)
            .map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&backup_path);
        return Err(error);
    }

    let prefix = format!("{}.bak-v", file_name);
    let mut backups: Vec<_> = fs::read_dir(parent)
        .map_err(MigrationError::Backup)?
        .filter_map(Result::ok)
        .filter(|entry| is_owned_backup_name(&entry.file_name().to_string_lossy(), &prefix))
        .collect();
    backups.sort_by_key(|entry| entry.metadata().and_then(|m| m.modified()).ok());
    while backups.len() > MAX_MIGRATION_BACKUPS {
        let old = backups.remove(0);
        fs::remove_file(old.path()).map_err(MigrationError::Backup)?;
    }
    Ok(backup_path)
}

/// Snapshot an existing database before schema creation can mutate it.
pub fn backup_before_schema_initialization(database_path: &Path) -> MigrationResult<PathBuf> {
    if database_path == Path::new(":memory:") || !database_path.exists() {
        return Err(MigrationError::InMemoryBackup);
    }
    let source =
        Connection::open_with_flags(database_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let current = get_version(&source).unwrap_or(0);
    create_migration_backup(&source, database_path, current)
}

fn unique_backup_path(parent: &Path, file_name: &str, version: i32) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut path = parent.join(format!("{}.bak-v{}-{}", file_name, version, stamp));
    let mut attempt = 0u32;
    while path.exists() {
        attempt += 1;
        path = parent.join(format!(
            "{}.bak-v{}-{}-{}",
            file_name, version, stamp, attempt
        ));
    }
    path
}

fn is_owned_backup_name(name: &str, prefix: &str) -> bool {
    let Some(suffix) = name.strip_prefix(prefix) else {
        return false;
    };
    let mut parts = suffix.split('-');
    parts
        .next()
        .is_some_and(|version| !version.is_empty() && version.chars().all(|c| c.is_ascii_digit()))
        && parts
            .next()
            .is_some_and(|stamp| !stamp.is_empty() && stamp.chars().all(|c| c.is_ascii_digit()))
        && parts.next().map_or(true, |attempt| {
            !attempt.is_empty()
                && attempt.chars().all(|c| c.is_ascii_digit())
                && parts.next().is_none()
        })
}

/// Whether `table` already has a column named `column`
fn column_exists(conn: &Connection, table: &str, column: &str) -> MigrationResult<bool> {
    let count: i32 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        [table, column],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn known_legacy_character_schema(conn: &Connection) -> MigrationResult<bool> {
    if !table_exists(conn, "projects")? || !table_exists(conn, "project_character_cards")? {
        return Ok(false);
    }
    if !table_exists(conn, "character_cards")? || !exact_table_signature(conn, "project_character_cards", &[("project_id", "TEXT", true, 1), ("character_card_id", "TEXT", true, 2)])? || !relation_has_expected_foreign_keys(conn)? {
        return Ok(false);
    }
    let legacy = [("id", "TEXT", false, 1), ("name", "TEXT", true, 0), ("voice_profile", "TEXT", true, 0), ("created_at", "TEXT", true, 0), ("updated_at", "TEXT", true, 0)];
    let current = [("id", "TEXT", false, 1), ("project_id", "TEXT", true, 0), ("name", "TEXT", true, 0), ("data", "TEXT", true, 0), ("avatar_path", "TEXT", false, 0), ("revision", "INTEGER", true, 0), ("created_at", "TEXT", true, 0), ("modified_at", "TEXT", true, 0)];
    Ok(exact_table_signature(conn, "character_cards", &legacy)? || exact_table_signature(conn, "character_cards", &current)?)
}

fn relation_has_expected_foreign_keys(conn: &Connection) -> MigrationResult<bool> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_list(\"project_character_cards\")")?;
    let actual = stmt.query_map([], |row| Ok((row.get::<_, String>(2)?, row.get::<_, String>(3)?, row.get::<_, String>(4)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(actual.len() == 2 && actual.iter().any(|v| v.0 == "projects" && v.1 == "project_id" && v.2 == "id") && actual.iter().any(|v| v.0 == "character_cards" && v.1 == "character_card_id" && v.2 == "id"))
}

fn exact_table_signature(conn: &Connection, table: &str, expected: &[(&str, &str, bool, i32)]) -> MigrationResult<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", quote_identifier(table)?))?;
    let actual = stmt.query_map([], |row| Ok((row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, i32>(3)? != 0, row.get::<_, i32>(5)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, e)| a.0 == e.0 && a.1.eq_ignore_ascii_case(e.1) && a.2 == e.2 && a.3 == e.3))
}

fn quote_identifier(value: &str) -> MigrationResult<String> {
    if value.is_empty() || value.contains('\0') {
        return Err(MigrationError::MigrationFailed(0, "invalid identifier".into()));
    }
    Ok(format!("\"{}\"", value.replace('\"', "\"\"")))
}

fn table_exists(conn: &Connection, table: &str) -> MigrationResult<bool> {
    let count: i32 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

/// Tables introduced in version 3. Written with IF NOT EXISTS so a database
/// created from the current schema and one created before it converge.
const CHARACTER_CARD_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS character_cards (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    name TEXT NOT NULL,
    data TEXT NOT NULL,
    avatar_path TEXT,
    revision INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_cards_project ON character_cards(project_id);

CREATE TABLE IF NOT EXISTS project_character_cards (
    project_id TEXT NOT NULL,
    character_card_id TEXT NOT NULL,
    PRIMARY KEY (project_id, character_card_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS character_card_revisions (
    card_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    data TEXT NOT NULL,
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    PRIMARY KEY (card_id, revision),
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS speaker_card_links (
    project_id TEXT NOT NULL,
    speaker TEXT NOT NULL,
    card_id TEXT NOT NULL,
    PRIMARY KEY (project_id, speaker),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS rework_requests (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    segment_id TEXT NOT NULL,
    card_id TEXT NOT NULL,
    card_revision INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'done', 'dismissed')),
    assignee TEXT NOT NULL DEFAULT 'unassigned' CHECK (assignee IN ('unassigned', 'human', 'ai')),
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    resolved_at TEXT,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_rework_project ON rework_requests(project_id, status);
CREATE UNIQUE INDEX IF NOT EXISTS idx_rework_open
    ON rework_requests(segment_id, card_id) WHERE status IN ('pending', 'in_progress');
"#;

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
        description: "Character cards, revisions, speaker links and rework queue",
        sql: CHARACTER_CARD_TABLES,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use tempfile::tempdir;
    use rusqlite::OptionalExtension;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_get_version() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let version = get_version(&conn).unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn migrating_a_freshly_created_schema_succeeds() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();

        migrate(&mut conn).unwrap();

        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert!(column_exists(&conn, "segments", "staged").unwrap());
        assert!(column_exists(&conn, "restore_journal", "publish_path").unwrap());
        assert!(column_exists(&conn, "restore_journal", "publish_state").unwrap());
    }

    #[test]
    fn migration_2_adds_staged_when_missing() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch("ALTER TABLE segments DROP COLUMN staged;")
            .unwrap();
        assert!(!column_exists(&conn, "segments", "staged").unwrap());

        migrate(&mut conn).unwrap();

        assert!(column_exists(&conn, "segments", "staged").unwrap());
    }

    #[test]
    fn malformed_historical_schema_rolls_back_without_advancing_version() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch("DROP TABLE segments; DELETE FROM schema_version WHERE version >= 2;")
            .unwrap();
        let error = migrate(&mut conn).unwrap_err();
        assert!(matches!(error, MigrationError::Sqlite(_)));
        assert_eq!(get_version(&conn).unwrap(), 1);
        assert!(!table_exists(&conn, "segments").unwrap());
    }

    #[test]
    fn later_migration_failure_rolls_back_an_earlier_ddl_and_compatibility_repair() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch(
            "DROP TABLE rework_requests;
             DROP TABLE speaker_card_links;
             DROP TABLE character_card_revisions;
             DROP TABLE character_cards;
             ALTER TABLE segments DROP COLUMN staged;
             ALTER TABLE restore_journal DROP COLUMN publish_path;
             ALTER TABLE restore_journal DROP COLUMN publish_state;
             DELETE FROM schema_version WHERE version >= 2;
             CREATE TABLE character_cards (id TEXT PRIMARY KEY);",
        )
        .unwrap();
        assert!(!column_exists(&conn, "segments", "staged").unwrap());
        assert!(!column_exists(&conn, "restore_journal", "publish_path").unwrap());

        let error = migrate(&mut conn).unwrap_err();
        assert!(matches!(error, MigrationError::Sqlite(_)));
        assert_eq!(get_version(&conn).unwrap(), 1);
        assert!(!column_exists(&conn, "segments", "staged").unwrap());
        assert!(!column_exists(&conn, "restore_journal", "publish_path").unwrap());
        // The pre-existing conflicting object is unchanged; no partial v3
        // objects were created by the failed operation.
        assert!(table_exists(&conn, "character_cards").unwrap());
        assert!(!table_exists(&conn, "character_card_revisions").unwrap());
    }

    #[test]
    fn migration_3_creates_character_card_tables_on_an_older_database() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch(
            "DROP TABLE rework_requests;
             DROP TABLE speaker_card_links;
             DROP TABLE character_card_revisions;
             DROP TABLE character_cards;
             DELETE FROM schema_version WHERE version >= 3;",
        )
        .unwrap();
        assert!(!table_exists(&conn, "character_cards").unwrap());

        migrate(&mut conn).unwrap();

        assert!(table_exists(&conn, "character_cards").unwrap());
        assert!(table_exists(&conn, "character_card_revisions").unwrap());
        assert!(table_exists(&conn, "speaker_card_links").unwrap());
        assert!(table_exists(&conn, "rework_requests").unwrap());
    }


    #[test]
    fn migrate_is_idempotent() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();

        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();

        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn file_migration_creates_a_versioned_backup_with_surviving_data() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("housecat.db");
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('sentinel', 'keep')",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM schema_version WHERE version >= 2", [])
            .unwrap();
        drop(conn);
        drop(db);

        let db = Database::new(path.clone()).unwrap();
        let mut conn = db.get().unwrap();
        migrate_with_backup(&mut conn, &path).unwrap();

        let backup = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("housecat.db.bak-v1-")
            })
            .unwrap();
        let backup_conn = Connection::open(backup).unwrap();
        let value: String = backup_conn
            .query_row(
                "SELECT value FROM app_settings WHERE key='sentinel'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "keep");
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn v2_fixture_migration_creates_v2_backup() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("housecat.db");
        // This is a real on-disk v2 shape, rather than a modern database with
        // its version number edited after construction.
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(include_str!("../../tests/fixtures/historical_v2.sql"))
            .unwrap();
        drop(raw);
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        drop(conn);
        drop(db);

        let db = Database::new(path.clone()).unwrap();
        let mut conn = db.get().unwrap();
        migrate_with_backup(&mut conn, &path).unwrap();

        let backup = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("housecat.db.bak-v2-")
            })
            .unwrap();
        let backup_conn = Connection::open(backup).unwrap();
        let value: String = backup_conn
            .query_row(
                "SELECT value FROM app_settings WHERE key='historical-sentinel'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "keep-v2");
        let target: String = conn
            .query_row(
                "SELECT target FROM segments WHERE id='segment-v2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(target, "さようなら");
        assert_eq!(
            conn.query_row(
                "SELECT target FROM translation_units WHERE id='tu-v2'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "さようなら"
        );
        assert_eq!(
            conn.query_row(
                "SELECT target_term FROM glossary_entries WHERE id='entry-v2'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "犬"
        );
        assert_eq!(
            conn.query_row(
                "SELECT priority FROM project_tm_links WHERE project_id='project-v2'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row("SELECT model FROM mt_configs WHERE id='mt-v2'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            "legacy-model-v2"
        );
        assert_eq!(
            conn.query_row(
                "SELECT name FROM voice_profiles WHERE id='voice-v2'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "Legacy voice v2"
        );
        assert_eq!(
            conn.query_row(
                "SELECT max_examples FROM style_references WHERE id='style-v2'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            6
        );
    }

    #[test]
    fn migration_refuses_to_run_when_backup_destination_cannot_be_written() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        let dir = tempdir().unwrap();
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"x").unwrap();
        let destination = blocker.join("housecat.db");
        let error = migrate_with_backup(&mut conn, &destination).unwrap_err();
        assert!(matches!(error, MigrationError::Backup(_)));
        assert_eq!(get_version(&conn).unwrap(), 1);
    }

    #[test]
    fn retention_parser_requires_the_entire_owned_basename() {
        let prefix = "housecat.db.bak-v";
        assert!(is_owned_backup_name("housecat.db.bak-v2-123-4", prefix));
        assert!(!is_owned_backup_name(
            "housecat.db.bak-v2-123-notes",
            prefix
        ));
        assert!(!is_owned_backup_name(
            "housecat.db.bak-v2-123-4-notes",
            prefix
        ));
    }

    #[test]
    fn raw_v1_fixture_is_backed_up_before_schema_initialization_and_survives() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("legacy-v1.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../../tests/fixtures/historical_v1.sql"))
            .unwrap();
        drop(conn);
        let db = Database::new(path.clone()).unwrap();
        let mut migrated = db.get().unwrap();
        migrate_with_backup(&mut migrated, &path).unwrap();
        assert_eq!(get_version(&migrated).unwrap(), SCHEMA_VERSION);
        let target: String = migrated
            .query_row(
                "SELECT target FROM segments WHERE id='segment-v1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(target, "こんにちは");
        let checks: (String, String, String, i64, i64, String) = migrated
            .query_row("SELECT tm.name,tu.target,ge.target_term,pl.priority,pgl.priority,mt.model FROM translation_memories tm JOIN translation_units tu ON tu.tm_id=tm.id JOIN glossary_entries ge ON ge.id='entry-v1' JOIN project_tm_links pl ON pl.tm_id=tm.id JOIN project_glossary_links pgl ON pgl.glossary_id=ge.glossary_id JOIN mt_configs mt ON mt.id='mt-v1' WHERE tm.id='tm-v1'", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))
            .unwrap();
        assert_eq!(
            checks,
            (
                "Legacy TM".into(),
                "こんにちは".into(),
                "猫".into(),
                2,
                3,
                "legacy-model".into()
            )
        );
        assert_eq!(
            migrated
                .query_row(
                    "SELECT name FROM voice_profiles WHERE id='voice-v1'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "Legacy voice"
        );
        assert_eq!(
            migrated
                .query_row(
                    "SELECT max_examples FROM style_references WHERE id='style-v1'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            7
        );
        assert!(fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .starts_with("legacy-v1.db.bak-v1-")));
    }

    #[test]
    fn database_startup_repairs_file_backed_v4_cards_and_is_idempotent() {
        let path = std::env::temp_dir().join(format!("housecat-v4-{}.db", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
            INSERT INTO schema_version VALUES (4);
            CREATE TABLE clients(id TEXT PRIMARY KEY, name TEXT NOT NULL);
            CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, source_lang TEXT NOT NULL, target_lang TEXT NOT NULL, path TEXT NOT NULL, settings TEXT NOT NULL, stats TEXT NOT NULL DEFAULT '{}', client_id TEXT);
            INSERT INTO projects (id,name,source_lang,target_lang,path,settings,stats,client_id) VALUES ('p1','One','en','ja','/one','{}','{}',NULL);
            INSERT INTO projects (id,name,source_lang,target_lang,path,settings,stats,client_id) VALUES ('p2','Two','en','ja','/two','{}','{}',NULL);
            CREATE TABLE character_cards(id TEXT PRIMARY KEY, name TEXT NOT NULL, voice_profile TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
            INSERT INTO character_cards VALUES ('c1','Hero','calm, precise','2020-01-01','2020-02-02');
            CREATE TABLE project_character_cards(project_id TEXT NOT NULL, character_card_id TEXT NOT NULL, PRIMARY KEY(project_id, character_card_id), FOREIGN KEY(project_id) REFERENCES projects(id), FOREIGN KEY(character_card_id) REFERENCES character_cards(id));
            INSERT INTO project_character_cards VALUES ('p1','c1');
            INSERT INTO project_character_cards VALUES ('p2','c1');
            CREATE TABLE segment_revisions(id TEXT PRIMARY KEY, character_card_id TEXT NOT NULL, body TEXT NOT NULL, FOREIGN KEY(character_card_id) REFERENCES character_cards(id));
            INSERT INTO segment_revisions VALUES ('sr1','c1','old translation');").unwrap();
        drop(conn);

        let db = Database::new(path.clone()).unwrap();
        let check = db.get().unwrap();
        assert!(column_exists(&check, "character_cards", "data").unwrap());
        assert_eq!(check.query_row("SELECT data FROM character_cards WHERE id='c1'", [], |r| r.get::<_, String>(0)).unwrap(), r#"{"name":"Hero","description":"calm, precise","voice_profile":"calm, precise"}"#);
        assert_eq!(check.query_row("SELECT COUNT(*) FROM project_character_cards_legacy WHERE character_card_id='c1'", [], |r| r.get::<_, i32>(0)).unwrap(), 2);
        assert_eq!(check.query_row("SELECT COUNT(*) FROM project_character_cards WHERE character_card_id='c1'", [], |r| r.get::<_, i32>(0)).unwrap(), 2);
        assert_eq!(check.query_row("SELECT body FROM segment_revisions WHERE id='sr1'", [], |r| r.get::<_, String>(0)).unwrap(), "old translation");
        assert_eq!(check.query_row("PRAGMA foreign_key_check", [], |r| r.get::<_, String>(0)).optional().unwrap(), None);
        assert!(check.query_row("SELECT COUNT(*) FROM pragma_foreign_key_list('project_character_cards')", [], |r| r.get::<_, i32>(0)).unwrap() >= 2);
        assert_eq!(check.query_row("SELECT created_at || ':' || modified_at FROM character_cards WHERE id='c1'", [], |r| r.get::<_, String>(0)).unwrap(), "2020-01-01:2020-02-02");
        assert_eq!(check.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        drop(check);
        drop(db);
        let normalized = Connection::open(&path).unwrap();
        normalized.execute_batch("DROP TABLE project_character_cards;").unwrap();
        drop(normalized);
        let db2 = Database::new(path.clone()).unwrap();
        assert_eq!(db2.get().unwrap().query_row("SELECT COUNT(*) FROM character_cards", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(db2.get().unwrap().query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| r.get::<_, i32>(0)).unwrap(), 2);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_relation_copy_failure_rolls_back_and_retries_cleanly() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch("INSERT INTO projects (id,name,source_lang,target_lang,path,settings,stats) VALUES ('p','P','en','ja','/p','{}','{}');
            INSERT INTO character_cards (id,project_id,name,data) VALUES ('c','p','C','{}');
            DROP TABLE project_character_cards;
            CREATE TABLE project_character_cards_legacy(project_id TEXT, character_card_id TEXT);
            INSERT INTO project_character_cards_legacy VALUES ('missing-project','c');").unwrap();

        assert!(repair_legacy_character_cards(&mut conn).is_err());
        assert!(!table_exists(&conn, "project_character_cards").unwrap());
        conn.execute("DELETE FROM project_character_cards_legacy WHERE project_id = 'missing-project'", []).unwrap();
        conn.execute("INSERT INTO project_character_cards_legacy VALUES ('p','c')", []).unwrap();
        repair_legacy_character_cards(&mut conn).unwrap();
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
    }

    #[test]
    fn file_backed_v5_repair_snapshots_original_and_is_idempotent() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("legacy-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE schema_version(version INTEGER PRIMARY KEY); INSERT INTO schema_version VALUES (5);
            CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, source_lang TEXT NOT NULL, target_lang TEXT NOT NULL, created_at TEXT NOT NULL, modified_at TEXT NOT NULL, path TEXT NOT NULL, settings TEXT NOT NULL, stats TEXT NOT NULL DEFAULT '{}', client_id TEXT);
            INSERT INTO projects VALUES ('p','Project','en','ja','2020','2020','/tmp/p','{}','{}',NULL);
            CREATE TABLE character_cards(id TEXT PRIMARY KEY, name TEXT NOT NULL, voice_profile TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
            INSERT INTO character_cards VALUES ('c','Hero','calm','2020','2021');
            CREATE TABLE project_character_cards(project_id TEXT NOT NULL, character_card_id TEXT NOT NULL, PRIMARY KEY(project_id,character_card_id), FOREIGN KEY(project_id) REFERENCES projects(id), FOREIGN KEY(character_card_id) REFERENCES character_cards(id));
            INSERT INTO project_character_cards VALUES ('p','c');").unwrap();
        drop(raw);
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(conn.query_row("SELECT data FROM character_cards WHERE id='c'", [], |r| r.get::<_, String>(0)).unwrap(), r#"{"name":"Hero","description":"calm","voice_profile":"calm"}"#);
        drop(conn);
        drop(db);
        let snapshot = fs::read_dir(dir.path()).unwrap().filter_map(Result::ok).map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("legacy-v5.db.bak-v5-")).unwrap();
        let original = Connection::open(snapshot).unwrap();
        assert_eq!(get_version(&original).unwrap(), 5);
        assert_eq!(original.query_row("SELECT voice_profile FROM character_cards WHERE id='c'", [], |r| r.get::<_, String>(0)).unwrap(), "calm");
        let db2 = Database::new(path).unwrap();
        let check = db2.get().unwrap();
        assert_eq!(check.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(check.query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| r.get::<_, i32>(0)).unwrap(), 1);
    }
}
