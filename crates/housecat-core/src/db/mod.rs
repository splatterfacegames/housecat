//! Database layer for HouseCat
//!
//! Uses SQLite with rusqlite for local-first data storage.

pub mod schema;
pub mod migrations;
pub mod connection;
pub mod backup;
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

/// Parse a timestamp written either by Rust (`to_rfc3339()`) or by SQLite
/// (`datetime('now')` produces "YYYY-MM-DD HH:MM:SS" in UTC, no offset).
/// Both formats exist in real databases, so reads must accept both.
/// Falls back to the Unix epoch instead of panicking on corrupt data.
pub(crate) fn parse_db_timestamp(s: &str) -> chrono::DateTime<chrono::Utc> {
    use chrono::{DateTime, NaiveDateTime, Utc};

    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return dt.with_timezone(&Utc);
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        return naive.and_utc();
    }
    DateTime::<Utc>::UNIX_EPOCH
}

/// Run database migrations
pub fn run_migrations(db: &Database) -> Result<(), migrations::MigrationError> {
    let mut conn = db.get().map_err(|e| migrations::MigrationError::Sqlite(rusqlite::Error::InvalidParameterName(e.to_string())))?;
    migrations::migrate(&mut conn)
}
