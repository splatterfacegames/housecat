//! Database layer for HouseCat
//!
//! Uses SQLite with rusqlite for local-first data storage.

pub mod schema;
pub mod migrations;
pub mod connection;
pub mod datetime;
pub mod tm_repo;
pub mod glossary_repo;
pub mod project_repo;
pub mod segment_repo;
pub mod character_repo;

pub use connection::*;
pub use datetime::{parse_datetime, parse_datetime_opt};
pub use schema::*;
pub use tm_repo::TmRepository;
pub use glossary_repo::GlossaryRepository;
pub use project_repo::ProjectRepository;
pub use segment_repo::SegmentRepository;
pub use character_repo::CharacterRepository;

/// Run database migrations
pub fn run_migrations(db: &Database) -> Result<(), migrations::MigrationError> {
    let mut conn = db.get().map_err(|e| migrations::MigrationError::Sqlite(rusqlite::Error::InvalidParameterName(e.to_string())))?;
    migrations::migrate(&mut conn)
}
