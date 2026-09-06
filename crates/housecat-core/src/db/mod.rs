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
pub mod character_repo;
pub mod voice_repo;
pub mod revision_repo;
pub mod prompt_repo;
pub(crate) mod operation_repo;

pub use connection::*;
pub use schema::*;
pub use tm_repo::TmRepository;
pub use glossary_repo::GlossaryRepository;
pub use project_repo::ProjectRepository;
pub use segment_repo::SegmentRepository;
pub use character_card_repo::{CharacterCardRepository, CharacterCard, CharacterCardGroup};
pub use character_repo::CharacterRepository;
pub use voice_repo::VoiceRepository;
pub use revision_repo::{RevisionRepository, SegmentRevision, RevisionSourceType};
pub use prompt_repo::PromptRepository;
pub use operation_repo::OperationRepoError;
pub(crate) use operation_repo::{
    NewOperation, NewOperationChange, OperationRepository, StoredOperation,
};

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

/// Parse a UUID stored as text.
///
/// Returns a conversion error rather than panicking: a single malformed id in a
/// real user database must fail one row, not take down the process.
pub(crate) fn parse_db_uuid(s: &str) -> rusqlite::Result<uuid::Uuid> {
    uuid::Uuid::parse_str(s).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

/// Fixtures shared by repository tests.
///
/// `PRAGMA foreign_keys = ON`, so anything that writes a segment needs a real
/// project and a real file to hang it off.
#[cfg(test)]
pub(crate) mod test_support {
    use super::Database;
    use uuid::Uuid;

    /// Insert a minimal project row and return its id.
    pub(crate) fn insert_test_project(db: &Database) -> Uuid {
        let id = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            r#"
            INSERT INTO projects (id, name, source_lang, target_lang, path, settings)
            VALUES (?, ?, 'ja-JP', 'en-US', '.', '{}')
            "#,
            rusqlite::params![id.to_string(), format!("test-project-{}", id)],
        )
        .unwrap();
        id
    }

    /// Insert a minimal file row in a project and return its id.
    pub(crate) fn insert_test_file(db: &Database, project_id: &Uuid) -> Uuid {
        let id = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            r#"
            INSERT INTO project_files (id, project_id, filename, format, relative_path)
            VALUES (?, ?, ?, 'txt', ?)
            "#,
            rusqlite::params![
                id.to_string(),
                project_id.to_string(),
                format!("{}.txt", id),
                format!("{}.txt", id),
            ],
        )
        .unwrap();
        id
    }
}

/// Run database migrations
pub fn run_migrations(db: &Database) -> Result<(), migrations::MigrationError> {
    let mut conn = db.get().map_err(|e| migrations::MigrationError::Sqlite(rusqlite::Error::InvalidParameterName(e.to_string())))?;
    migrations::migrate(&mut conn)
}
