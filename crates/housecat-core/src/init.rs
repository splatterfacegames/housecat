//! Database initialization for HouseCat.
//!
//! Shared by the Tauri shell and the headless binary: resolves the database
//! path, snapshots a startup backup, opens the connection pool, and runs
//! migrations.

use std::path::PathBuf;

use crate::db::{Database, backup, run_migrations};

/// Errors that can occur during database initialization.
#[derive(Debug, thiserror::Error)]
pub enum InitError {
    /// The platform application data directory could not be determined.
    #[error("Could not determine application data directory")]
    NoDataDir,

    /// Creating the data directory failed.
    #[error("Failed to create data directory: {0}")]
    CreateDataDir(#[source] std::io::Error),

    /// Opening the database connection pool failed.
    #[error(transparent)]
    Database(#[from] crate::db::DbError),

    /// Running migrations failed.
    #[error(transparent)]
    Migration(#[from] crate::db::migrations::MigrationError),
}

/// Initialize the application database.
///
/// With `db_override == None` the database lives at the platform-standard
/// application data directory (desktop behavior). With `Some(path)` the given
/// database file is used instead (headless mode), and the startup backup is
/// placed in a `backups/` directory next to it.
pub fn initialize_database(db_override: Option<PathBuf>) -> Result<Database, InitError> {
    let (data_dir, db_path) = match db_override {
        Some(path) => {
            let dir = path
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            (dir, path)
        }
        None => {
            // Get the application data directory
            let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
                .ok_or(InitError::NoDataDir)?;
            let data_dir = dirs.data_dir().to_path_buf();
            let db_path = data_dir.join("housecat.db");
            (data_dir, db_path)
        }
    };

    std::fs::create_dir_all(&data_dir).map_err(InitError::CreateDataDir)?;

    // Snapshot the database before opening it, so a corrupting bug or
    // failed migration in this session can't take the only copy with it
    let backups_dir = data_dir.join("backups");
    // Diagnostics go to stderr, never stdout: the headless binary writes JSON
    // to stdout and speaks JSON-RPC over stdio, so a stray line there is a
    // protocol error, not just noise.
    match backup::backup_on_startup(&db_path, &backups_dir, backup::DEFAULT_KEEP) {
        Ok(Some(path)) => eprintln!("Database backed up to: {:?}", path),
        Ok(None) => {}
        Err(e) => eprintln!("Warning: database backup failed: {}", e),
    }

    // Create database connection pool
    let db = Database::new(db_path.clone())?;

    // Run migrations
    run_migrations(&db)?;

    eprintln!("Database initialized at: {:?}", db_path);

    Ok(db)
}
