//! Database layer for HouseCat
//!
//! Uses SQLite with rusqlite for local-first data storage.

pub mod character_repo;
pub mod connection;
pub mod datetime;
pub mod glossary_repo;
pub mod migrations;
pub mod project_backup;
pub mod project_repo;
pub mod schema;
pub mod segment_repo;
pub mod tm_repo;

pub use character_repo::CharacterRepository;
pub use connection::*;
pub use datetime::{parse_datetime, parse_datetime_opt};
pub use glossary_repo::GlossaryRepository;
pub use project_backup::{backup_project, restore_project, ProjectBackupError};
pub use project_repo::ProjectRepository;
pub use schema::*;
pub use segment_repo::SegmentRepository;
pub use tm_repo::TmRepository;

/// Run database migrations
pub fn run_migrations(db: &Database) -> Result<(), migrations::MigrationError> {
    let mut conn = db.get().map_err(|e| {
        migrations::MigrationError::Sqlite(rusqlite::Error::InvalidParameterName(e.to_string()))
    })?;
    migrations::migrate_with_backup(&mut conn, db.path())
}
