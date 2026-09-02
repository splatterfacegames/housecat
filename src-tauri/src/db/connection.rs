//! Database connection management

use std::path::PathBuf;
use std::sync::Arc;

use r2d2::{Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::OpenFlags;
use thiserror::Error;

use super::schema::SCHEMA_SQL;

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
                    if version > 5 {
                        // Never let SCHEMA_SQL run against a database newer than
                        // this build; it may destroy data needed by that schema.
                        return Err(DbError::Migration(format!(
                            "database schema version {} is newer than supported version {}",
                            version,
                            super::schema::SCHEMA_VERSION
                        )));
                    }
                    let requires_legacy_repair = if version == super::schema::SCHEMA_VERSION {
                        super::migrations::requires_legacy_character_card_repair(&conn)
                            .map_err(|e| DbError::Migration(e.to_string()))?
                    } else {
                        false
                    };
                    let requires_parser_metadata = super::migrations::requires_parser_metadata_column(&conn)
                        .map_err(|e| DbError::Migration(e.to_string()))?;
                    // Preserve snapshots for every historical v1/v2/v4/v5
                    // lineage; the shape predicate additionally catches a
                    // legacy repair whose database records the current v3.
                    version != super::schema::SCHEMA_VERSION || requires_legacy_repair || requires_parser_metadata
                }
                Err(_) => true,
            };
            if needs_backup {
                super::migrations::backup_before_schema_initialization(&path)
                    .map_err(|e| DbError::Migration(e.to_string()))?;
            }
        }
        let manager = SqliteConnectionManager::file(&path)
            .with_flags(
                OpenFlags::SQLITE_OPEN_READ_WRITE
                    | OpenFlags::SQLITE_OPEN_CREATE
                    | OpenFlags::SQLITE_OPEN_FULL_MUTEX,
            )
            .with_init(|conn| {
                // Enable WAL mode for better concurrency
                conn.execute_batch(
                    "PRAGMA journal_mode = WAL;
                     PRAGMA synchronous = NORMAL;
                     PRAGMA foreign_keys = ON;
                     PRAGMA busy_timeout = 5000;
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

    /// Initialize the database schema
    fn initialize(&self) -> DbResult<()> {
        let mut conn = self.get()?;
        // Repair legacy card tables before the current schema's project index
        // is created; this also covers databases whose version was recorded as
        // current by an earlier build.
        super::migrations::repair_legacy_character_cards(&mut conn)
            .map_err(|e| DbError::Migration(e.to_string()))?;
        conn.execute_batch(SCHEMA_SQL)?;
        super::migrations::ensure_parser_metadata_column(&conn)
            .map_err(|e| DbError::Migration(e.to_string()))?;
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

    #[test]
    fn test_in_memory_database() {
        let db = Database::in_memory().unwrap();
        let stats = db.stats().unwrap();
        assert!(stats.page_count > 0);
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
}
