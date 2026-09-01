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

/// Repair character-card tables from pre-project-card builds. This is kept
/// independent of schema_version because some affected databases recorded v3.
pub fn repair_legacy_character_cards(conn: &mut Connection) -> MigrationResult<()> {
    let version = get_version(conn)?;
    if version > 4 {
        return Err(MigrationError::CannotDowngrade(version, SCHEMA_VERSION));
    }
    if version == 4
        && (!table_exists(conn, "project_character_cards")?
            || !column_exists(conn, "character_cards", "voice_profile")?)
    {
        return Err(MigrationError::MigrationFailed(4, "Schema version 4 does not match the known legacy character-card lineage".into()));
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
        if version == 4 {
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
    if version == 4 {
        tx.execute("DELETE FROM schema_version WHERE version > ?", [SCHEMA_VERSION])?;
        tx.execute("INSERT OR IGNORE INTO schema_version (version) VALUES (?)", [SCHEMA_VERSION])?;
    }
    tx.commit()?;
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
    fn migrate_is_idempotent() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();

        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();

        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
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
}
