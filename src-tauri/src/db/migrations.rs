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

    println!("Database schema version: current={}, target={}", current, SCHEMA_VERSION);

    if current > SCHEMA_VERSION {
        return Err(MigrationError::CannotDowngrade(current, SCHEMA_VERSION));
    }

    if current == SCHEMA_VERSION {
        println!("Database is up to date, no migrations needed");
        return Ok(());
    }

    // Run migrations sequentially
    println!("Running migrations from {} to {}", current + 1, SCHEMA_VERSION);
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
        2 => {
            // A database created from the current schema already has the column;
            // only databases created before it need the ALTER.
            if !column_exists(&tx, "segments", "staged")? {
                tx.execute_batch(r#"
                    ALTER TABLE segments ADD COLUMN staged INTEGER NOT NULL DEFAULT 0;
                "#)?;
            }
        },

        // Version 3: Character cards, card revisions, speaker links, rework queue
        3 => {
            // Repair early development databases whose existing card table
            // predates project ownership before creating the project index.
            if table_exists(&tx, "character_cards")?
                && !column_exists(&tx, "character_cards", "project_id")?
            {
                tx.execute_batch(
                    "ALTER TABLE character_cards ADD COLUMN project_id TEXT NOT NULL DEFAULT '';",
                )?;
            }
            tx.execute_batch(CHARACTER_CARD_TABLES)?;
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
        "INSERT OR IGNORE INTO schema_version (version) VALUES (?)",
        [version],
    )?;
    
    tx.commit()?;
    
    log::info!("Applied migration version {}", version);
    Ok(())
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
    }

    #[test]
    fn migration_2_adds_staged_when_missing() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch("ALTER TABLE segments DROP COLUMN staged;").unwrap();
        assert!(!column_exists(&conn, "segments", "staged").unwrap());

        migrate(&mut conn).unwrap();

        assert!(column_exists(&conn, "segments", "staged").unwrap());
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
    fn migration_3_repairs_legacy_character_cards_before_creating_project_index() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch(
            "CREATE TABLE character_cards (id TEXT PRIMARY KEY, name TEXT NOT NULL, data TEXT NOT NULL);
             DELETE FROM schema_version WHERE version >= 3;",
        )
        .unwrap();

        migrate(&mut conn).unwrap();

        assert!(column_exists(&conn, "character_cards", "project_id").unwrap());
        let index_exists: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_cards_project'",
                [],
                |row| row.get::<_, i32>(0),
            )
            .unwrap()
            > 0;
        assert!(index_exists);
    }

    fn table_exists(conn: &Connection, table: &str) -> MigrationResult<bool> {
        let count: i32 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    #[test]
    fn migrate_is_idempotent() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();

        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();

        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    }
}
