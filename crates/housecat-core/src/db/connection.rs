//! Database connection management

use std::path::PathBuf;
use std::sync::Arc;

use r2d2::{Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::OpenFlags;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum DbError {
    #[error("Database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Connection pool error: {0}")]
    Pool(#[from] r2d2::Error),

    #[error("Database not initialized")]
    NotInitialized,

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Migration error: {0}")]
    Migration(String),
}

pub type DbResult<T> = Result<T, DbError>;

/// Put the database file at `path` in WAL mode, once, before any pooled
/// connection opens it.
///
/// WAL is a property of the file. Asking for it in each pooled connection's
/// set-up alone races on a new file: the switch needs the file to itself, so
/// one that is asked for while the pool opens a second connection can quietly
/// stay in rollback mode (the pragma reports the mode it is left in rather
/// than failing). In rollback mode one connection's write blocks every other
/// connection, and an open that needs a second connection waited until the
/// pool timed out ("timed out waiting for connection"). Here the switch is
/// made on a lone connection and checked, retried briefly if the file is
/// busy.
fn enable_wal(path: &std::path::Path) -> DbResult<()> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
    )?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let mut mode = String::new();
    for _ in 0..20 {
        mode = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get::<_, String>(0))?;
        if mode.eq_ignore_ascii_case("wal") {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err(DbError::Validation(format!(
        "could not put {} in WAL mode; it stayed in {mode} mode",
        path.display()
    )))
}

/// Database connection pool
pub struct Database {
    pool: Pool<SqliteConnectionManager>,
    path: PathBuf,
}

impl Database {
    /// Create a new database connection pool
    pub fn new(path: PathBuf) -> DbResult<Self> {
        // A legacy database may be changed by SCHEMA_SQL below (CREATE TABLE
        // IF NOT EXISTS can add modern tables), so snapshot it first.
        if path.as_os_str() != ":memory:"
            && path.exists()
            && std::fs::metadata(&path)
                .map(|m| m.len() > 0)
                .unwrap_or(false)
        {
            let needs_backup = match rusqlite::Connection::open_with_flags(
                &path,
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            ) {
                Ok(conn) => {
                    let version = super::migrations::get_version(&conn)
                        .map_err(|e| DbError::Migration(e.to_string()))?;
                    if version > super::schema::SCHEMA_VERSION {
                        // Never let SCHEMA_SQL run against a database newer than
                        // this build; it may destroy data needed by that schema.
                        // Bounded by SCHEMA_VERSION rather than a literal: the
                        // message always said "newer than supported version",
                        // and a hardcoded ceiling silently rejects legitimate
                        // databases the moment the ladder grows past it.
                        return Err(DbError::Migration(format!(
                            "database schema version {} is newer than supported version {}",
                            version,
                            super::schema::SCHEMA_VERSION
                        )));
                    }
                    let requires_compatibility_repair =
                        if version == 9 || version == super::schema::SCHEMA_VERSION {
                            super::migrations::requires_compatibility_mutation(&conn)
                                .map_err(|e| DbError::Migration(e.to_string()))?
                        } else {
                            false
                        };
                    // Schema 11 is one-way: before anything changes, the
                    // database is copied to `<db>.pre-v11` (the first copy is
                    // kept, never overwritten). That copy is the way back.
                    if version < super::migrations::v11::V11 {
                        super::migrations::snapshot_pre_v11(&conn, &path)
                            .map_err(|e| DbError::Migration(e.to_string()))?;
                    }
                    // Preserve snapshots for every historical v1/v2/v4/v5
                    // lineage; the shape predicate additionally catches a
                    // legacy repair whose database records the current v3.
                    version != super::schema::SCHEMA_VERSION || requires_compatibility_repair
                }
                Err(_) => true,
            };
            if needs_backup {
                super::migrations::backup_before_schema_initialization(&path)
                    .map_err(|e| DbError::Migration(e.to_string()))?;
            }
        }
        if path.as_os_str() != ":memory:" {
            enable_wal(&path)?;
        }
        let manager = SqliteConnectionManager::file(&path)
            .with_flags(
                OpenFlags::SQLITE_OPEN_READ_WRITE
                    | OpenFlags::SQLITE_OPEN_CREATE
                    | OpenFlags::SQLITE_OPEN_FULL_MUTEX,
            )
            .with_init(|conn| {
                // Enable WAL mode for better concurrency
                // The busy timeout first: a connection opened while another
                // writes must wait for it, not fail at once (and the pool
                // would retry a failing connection until it times out).
                conn.execute_batch(
                    "PRAGMA busy_timeout = 5000;
                     PRAGMA journal_mode = WAL;
                     PRAGMA synchronous = NORMAL;
                     PRAGMA foreign_keys = ON;
                     PRAGMA cache_size = -64000;", // 64MB cache
                )?;
                Ok(())
            });

        let pool = Pool::builder()
            .max_size(8)
            .min_idle(Some(1))
            .build(manager)?;

        let db = Self { pool, path };
        db.initialize()?;
        if db.path.as_os_str() != ":memory:" {
            // The v11 report, readable beside the database as text. Written
            // once: a later open finds the file and leaves it alone.
            if let Ok(conn) = db.get() {
                if let Err(error) = super::migrations::write_v11_report_file(&conn, &db.path) {
                    eprintln!("Schema 11: the migration report could not be written beside the database: {error}");
                }
            }
            super::project_backup::recover_pending_restores(&db)
                .map_err(|e| DbError::Migration(e.to_string()))?;
        }

        Ok(db)
    }

    /// Create an in-memory database (for testing)
    pub fn in_memory() -> DbResult<Self> {
        let manager = SqliteConnectionManager::memory().with_init(|conn| {
            conn.execute_batch("PRAGMA foreign_keys = ON;")?;
            Ok(())
        });

        let pool = Pool::builder().max_size(1).build(manager)?;

        let db = Self {
            pool,
            path: PathBuf::from(":memory:"),
        };
        db.initialize()?;

        Ok(db)
    }

    /// Bring the database to the declared schema.
    ///
    /// Open sequence: legacy card repair, then convergence on `SCHEMA_SQL`
    /// (tables, every declared column, indexes, triggers), then the ordered
    /// data steps up to `SCHEMA_VERSION`, then the version stamp. The
    /// convergence and the data steps share one transaction inside
    /// `migrate`, so a data step cannot observe columns it added itself as
    /// pre-existing. An in-memory database has no version history to walk
    /// and only converges.
    fn initialize(&self) -> DbResult<()> {
        let mut conn = self.get()?;
        // Repair legacy card tables before the current schema's project index
        // is created; this also covers databases whose version was recorded as
        // current by an earlier build.
        super::migrations::repair_legacy_character_cards(&mut conn)
            .map_err(|e| DbError::Migration(e.to_string()))?;
        // Convergence and the data steps must complete before startup
        // recovery inspects restore_journal's publication columns.
        // File-backed databases were snapshotted in `new` before this point.
        if self.path.as_os_str() == ":memory:" {
            super::migrations::converge(&mut conn).map_err(|e| DbError::Migration(e.to_string()))?;
        } else {
            super::migrations::migrate(&mut conn).map_err(|e| DbError::Migration(e.to_string()))?;
        }
        Ok(())
    }

    /// Get a connection from the pool
    pub fn get(&self) -> DbResult<PooledConnection<SqliteConnectionManager>> {
        Ok(self.pool.get()?)
    }

    /// Get the database path
    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// Execute a transaction
    pub fn transaction<F, T>(&self, f: F) -> DbResult<T>
    where
        F: FnOnce(&rusqlite::Connection) -> DbResult<T>,
    {
        let mut conn = self.get()?;
        let tx = conn.transaction()?;
        let result = f(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    /// Backup the database to a file
    pub fn backup(&self, dest_path: &PathBuf) -> DbResult<()> {
        let src = self.get()?;
        let mut dest = rusqlite::Connection::open(dest_path)?;

        let backup = rusqlite::backup::Backup::new(&src, &mut dest)?;
        backup.run_to_completion(100, std::time::Duration::from_millis(10), None)?;

        Ok(())
    }

    /// Vacuum the database to reclaim space
    pub fn vacuum(&self) -> DbResult<()> {
        let conn = self.get()?;
        conn.execute_batch("VACUUM;")?;
        Ok(())
    }

    /// Get database statistics
    pub fn stats(&self) -> DbResult<DbStats> {
        let conn = self.get()?;

        let page_count: i64 = conn.query_row("PRAGMA page_count;", [], |row| row.get(0))?;

        let page_size: i64 = conn.query_row("PRAGMA page_size;", [], |row| row.get(0))?;

        let freelist_count: i64 = conn.query_row("PRAGMA freelist_count;", [], |row| row.get(0))?;

        Ok(DbStats {
            size_bytes: page_count * page_size,
            page_count,
            freelist_count,
        })
    }
}

impl Clone for Database {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            path: self.path.clone(),
        }
    }
}

/// Database statistics
#[derive(Debug, Clone)]
pub struct DbStats {
    pub size_bytes: i64,
    pub page_count: i64,
    pub freelist_count: i64,
}

impl DbStats {
    pub fn size_mb(&self) -> f64 {
        self.size_bytes as f64 / (1024.0 * 1024.0)
    }
}

/// Shared database handle for use across the application
pub type SharedDatabase = Arc<Database>;

/// Create a shared database instance
pub fn create_shared_database(path: PathBuf) -> DbResult<SharedDatabase> {
    Ok(Arc::new(Database::new(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new database file is in WAL mode before any pooled connection uses
    /// it, so a write on one connection does not block opening another.
    #[test]
    fn a_new_database_file_is_in_wal_mode_and_a_second_connection_opens_during_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fresh.db");
        let db = Database::new(path.clone()).unwrap();
        let plain = rusqlite::Connection::open(&path).unwrap();
        let mode: String = plain.query_row("PRAGMA journal_mode", [], |row| row.get(0)).unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");

        let mut writer = db.get().unwrap();
        let tx = writer.transaction().unwrap();
        tx.execute("CREATE TABLE IF NOT EXISTS wal_probe (x INTEGER)", []).unwrap();
        // Two more connections while the write is open: in rollback mode
        // their set-up would wait on the writer.
        let first = db.get().unwrap();
        let second = db.get().unwrap();
        let count: i64 = first.query_row("SELECT COUNT(*) FROM projects", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 0);
        drop((first, second));
        tx.commit().unwrap();
    }

    #[test]
    fn test_in_memory_database() {
        let db = Database::in_memory().unwrap();
        let stats = db.stats().unwrap();
        assert!(stats.page_count > 0);
    }

    #[test]
    fn in_memory_schema_enforces_target_presence_without_migration_triggers() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let project_id = uuid::Uuid::new_v4().to_string();
        let file_id = uuid::Uuid::new_v4().to_string();
        let segment_id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Presence fixture','en','fr','.','{}')",
            [&project_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files(id,project_id,filename,format,relative_path)
             VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
            [&file_id, &project_id],
        )
        .unwrap();

        assert!(conn
            .execute(
                "INSERT INTO segments(id,file_id,project_id,idx,source,target)
                 VALUES (?,?,?,0,'Source','ambiguous')",
                [&segment_id, &file_id, &project_id],
            )
            .is_err());
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present)
             VALUES (?,?,?,0,'Source','',1)",
            [&segment_id, &file_id, &project_id],
        )
        .unwrap();
        assert!(conn
            .execute(
                "INSERT INTO segment_revisions
                 (id,segment_id,version,target_text,target_present,source_type)
                 VALUES ('bad-revision',?,1,CAST(X'' AS BLOB),1,'human')",
                [&segment_id],
            )
            .is_err());
        assert!(conn
            .execute(
                "INSERT INTO edit_drafts
                 (client_id,project_id,segment_id,base_revision,generation,
                  latest_target,latest_target_present,state,updated_at)
                 VALUES ('client',?,?,0,0,'nonempty',0,'dirty','2026-09-09T00:00:00Z')",
                [&project_id, &segment_id],
            )
            .is_err());
    }

    #[test]
    fn test_transaction() {
        let db = Database::in_memory().unwrap();

        let result = db
            .transaction(|conn| {
                conn.execute(
                    "INSERT INTO app_settings (key, value) VALUES ('test', 'value')",
                    [],
                )?;
                Ok(42)
            })
            .unwrap();

        assert_eq!(result, 42);

        let conn = db.get().unwrap();
        let value: String = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'test'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(value, "value");
    }

    #[test]
    fn startup_migrates_restore_journal_before_recovery_reads_publication_columns() {
        let path = std::env::temp_dir().join(format!(
            "housecat-restore-migration-{}.db",
            uuid::Uuid::new_v4()
        ));
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
                 INSERT INTO schema_version VALUES (1);
                 CREATE TABLE restore_journal(
                    restore_id TEXT PRIMARY KEY, token TEXT NOT NULL,
                    project_id TEXT NOT NULL, destination TEXT NOT NULL,
                    row_ids TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'pending'
                 );",
            )
            .unwrap();
        }
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        let columns = {
            let mut stmt = conn.prepare("PRAGMA table_info(restore_journal)").unwrap();
            stmt.query_map([], |row| row.get::<_, String>(1))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert!(columns.iter().any(|column| column == "publish_path"));
        assert!(columns.iter().any(|column| column == "publish_state"));
        drop(conn);
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}

/// A database on which nothing that is written stays.
///
/// Some operations are several statements on several pooled connections with
/// no transaction around them (the voice and narrative-character services).
/// They cannot be previewed by rolling back "their" transaction, because they
/// have none. A rollback view gives them one from outside: it is a
/// [`Database`] whose pool holds exactly one connection, and that connection
/// is inside a transaction for as long as the view lives. Every `get()`
/// returns that connection, so every read sees what the operation has written
/// so far, and dropping the view rolls all of it back. The code that runs is
/// the real code, unchanged.
///
/// Two limits, both loud rather than silent: code that opens a transaction of
/// its own on a view fails ("cannot start a transaction within a
/// transaction"), and code that holds one connection while asking for another
/// would wait forever on a pool of one (the in-memory test database is
/// already a pool of one, so the services are free of that).
pub struct RollbackView<'a> {
    database: ViewDatabase<'a>,
}

enum ViewDatabase<'a> {
    /// A file: a second pool of one connection on the same file.
    Own(Database),
    /// In memory there is only the one connection; the view is the database
    /// itself with its connection inside a transaction.
    Shared(&'a Database),
}

impl std::ops::Deref for RollbackView<'_> {
    type Target = Database;

    fn deref(&self) -> &Database {
        match &self.database {
            ViewDatabase::Own(database) => database,
            ViewDatabase::Shared(database) => database,
        }
    }
}

impl Drop for RollbackView<'_> {
    fn drop(&mut self) {
        // If this fails the connection is dropped with the pool (a file) and
        // SQLite rolls back anyway; nothing here can commit.
        if let Ok(conn) = self.get() {
            let _ = conn.execute_batch("ROLLBACK");
        }
    }
}

impl Database {
    /// Open a [`RollbackView`] of this database. It holds SQLite's write lock
    /// until it is dropped, so keep it for one operation and no longer.
    pub fn rollback_view(&self) -> DbResult<RollbackView<'_>> {
        let database = if self.path.as_os_str() == ":memory:" {
            ViewDatabase::Shared(self)
        } else {
            let manager = SqliteConnectionManager::file(&self.path)
                .with_flags(OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_FULL_MUTEX)
                .with_init(|conn| {
                    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
                    Ok(())
                });
            // One connection, never retired: the transaction lives on it.
            let pool = Pool::builder()
                .max_size(1)
                .min_idle(Some(1))
                .max_lifetime(None)
                .idle_timeout(None)
                .build(manager)?;
            ViewDatabase::Own(Database { pool, path: self.path.clone() })
        };
        let view = RollbackView { database };
        view.get()?.execute_batch("BEGIN IMMEDIATE")?;
        Ok(view)
    }
}

/// What a service does with its transaction once every check has passed and
/// every row is written.
///
/// A preview is the real operation rolled back: the same reads, the same
/// refusals and the same writes on the same transaction, which is then
/// dropped instead of committed. That is what makes a dry run exact rather
/// than a second copy of the service's checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Commit {
    /// Keep the writes.
    #[default]
    Write,
    /// Roll the transaction back: nothing is kept, the result says what
    /// would have been.
    RollBack,
}

impl Commit {
    /// `RollBack` for a dry run, `Write` otherwise.
    pub fn for_dry_run(dry_run: bool) -> Self {
        if dry_run {
            Self::RollBack
        } else {
            Self::Write
        }
    }

    pub fn is_preview(self) -> bool {
        self == Self::RollBack
    }

    /// End `tx` the way this says.
    pub fn finish(self, tx: rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
        match self {
            Self::Write => tx.commit(),
            Self::RollBack => tx.rollback(),
        }
    }
}
