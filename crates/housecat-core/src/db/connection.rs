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
                     PRAGMA synchronous = FULL;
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

        Ok(db)
    }

    /// Create an in-memory database (for testing)
    pub fn in_memory() -> DbResult<Self> {
        let manager = SqliteConnectionManager::memory()
            .with_init(|conn| {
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
        let conn = self.get()?;
        conn.execute_batch(SCHEMA_SQL)?;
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

    /// Execute an atomic write operation, reserving the writer before reading.
    /// All participating repository calls must use this transaction rather than
    /// acquire another pooled connection. Return only after commit succeeds.
    pub fn transaction<F, T>(&self, f: F) -> DbResult<T>
    where
        F: FnOnce(&rusqlite::Transaction<'_>) -> DbResult<T>,
    {
        let mut conn = self.get()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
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
        
        let page_count: i64 = conn.query_row(
            "PRAGMA page_count;",
            [],
            |row| row.get(0),
        )?;
        
        let page_size: i64 = conn.query_row(
            "PRAGMA page_size;",
            [],
            |row| row.get(0),
        )?;
        
        let freelist_count: i64 = conn.query_row(
            "PRAGMA freelist_count;",
            [],
            |row| row.get(0),
        )?;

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
    fn file_pool_connections_use_full_commit_durability() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("durable.db")).unwrap();
        let connections: Vec<_> = (0..8).map(|_| db.get().unwrap()).collect();
        for conn in &connections {
            let synchronous: i64 = conn.query_row("PRAGMA synchronous", [], |row| row.get(0)).unwrap();
            assert_eq!(synchronous, 2, "every pooled writer must use FULL durability");
        }
    }

    #[test]
    fn transaction_reserves_writer_before_reading_and_rolls_back_failed_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("atomic.db")).unwrap();
        let competitor = rusqlite::Connection::open(db.path()).unwrap();
        competitor.busy_timeout(std::time::Duration::ZERO).unwrap();
        let result: DbResult<()> = db.transaction(|conn| {
            let competing_write = competitor.execute_batch("BEGIN IMMEDIATE");
            if competing_write.is_ok() {
                competitor.execute_batch("ROLLBACK").unwrap();
            }
            assert!(matches!(competing_write,
                Err(rusqlite::Error::SqliteFailure(ref error, _))
                    if error.code == rusqlite::ErrorCode::DatabaseBusy),
                "writer reservation must precede snapshot reads");
            conn.execute("INSERT INTO app_settings (key, value) VALUES ('atomic', 'pending')", [])?;
            conn.execute("INSERT INTO table_that_does_not_exist VALUES (1)", [])?;
            Ok(())
        });
        assert!(result.is_err());
        let count: i64 = competitor.query_row(
            "SELECT COUNT(*) FROM app_settings WHERE key = 'atomic'", [], |row| row.get(0),
        ).unwrap();
        assert_eq!(count, 0, "failed operation must roll back earlier writes");
        competitor.execute_batch("BEGIN IMMEDIATE; ROLLBACK").unwrap();
    }

    #[test]
    fn test_transaction() {
        let db = Database::in_memory().unwrap();
        
        let result = db.transaction(|conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES ('test', 'value')",
                [],
            )?;
            Ok(42)
        }).unwrap();
        
        assert_eq!(result, 42);
        
        let conn = db.get().unwrap();
        let value: String = conn.query_row(
            "SELECT value FROM app_settings WHERE key = 'test'",
            [],
            |row| row.get(0),
        ).unwrap();
        
        assert_eq!(value, "value");
    }
}
