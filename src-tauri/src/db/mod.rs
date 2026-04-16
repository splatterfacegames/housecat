//! Database layer for HouseCat
//!
//! Uses SQLite with rusqlite for local-first data storage.

pub mod schema;
pub mod migrations;
pub mod connection;
pub mod tm_repo;
pub mod glossary_repo;
pub mod project_repo;
pub mod segment_repo;
pub mod character_card_repo;
pub mod revision_repo;
pub mod prompt_repo;

pub use connection::*;
pub use schema::*;
pub use tm_repo::TmRepository;
pub use glossary_repo::GlossaryRepository;
pub use project_repo::ProjectRepository;
pub use segment_repo::SegmentRepository;
pub use character_card_repo::{CharacterCardRepository, CharacterCard, CharacterCardGroup};
pub use revision_repo::{RevisionRepository, SegmentRevision, RevisionSourceType};
pub use prompt_repo::PromptRepository;

/// Run database migrations
pub fn run_migrations(db: &Database) -> Result<(), migrations::MigrationError> {
    let mut conn = db.get().map_err(|e| migrations::MigrationError::Sqlite(rusqlite::Error::InvalidParameterName(e.to_string())))?;
    migrations::migrate(&mut conn)
}
