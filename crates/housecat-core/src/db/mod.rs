//! Database layer for HouseCat
//!
//! Uses SQLite with rusqlite for local-first data storage.

pub mod archive_store;
pub mod backup;
pub mod card_sheet;
pub mod character_card_repo;
pub mod character_repo;
pub mod connection;
pub mod datetime;
pub mod glossary_repo;
pub mod legacy_archive;
pub mod migrations;
pub mod project_archive_v3;
pub mod project_backup;
pub mod project_repo;
pub mod operation_repo;
pub mod prompt_repo;
pub mod revision_repo;
pub mod schema;
pub mod segment_repo;
pub mod tm_repo;
pub mod variant_repo;
pub mod voice_repo;
pub mod workspace_snapshot_v1;

pub use character_card_repo::CharacterCardRepository;
pub use character_repo::CharacterRepository;
pub use voice_repo::VoiceRepository;
pub use prompt_repo::PromptRepository;
pub use operation_repo::*;
pub use revision_repo::{RevisionRepository, RevisionSourceType};
pub use connection::*;
pub use datetime::{parse_datetime, parse_datetime_opt};

/// Read a UUID stored as text, reporting a column conversion failure rather
/// than panicking on a malformed row.
pub(crate) fn parse_db_uuid(s: &str) -> rusqlite::Result<uuid::Uuid> {
    uuid::Uuid::parse_str(s).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}
pub use glossary_repo::GlossaryRepository;
pub use project_backup::{backup_project, restore_project, ProjectBackupError};
pub use project_repo::ProjectRepository;
pub use schema::*;
pub use segment_repo::SegmentRepository;
pub use tm_repo::TmRepository;
pub use variant_repo::NewVariant;

/// Run database migrations
pub fn run_migrations(db: &Database) -> Result<(), migrations::MigrationError> {
    let mut conn = db.get().map_err(|e| {
        migrations::MigrationError::Sqlite(rusqlite::Error::InvalidParameterName(e.to_string()))
    })?;
    // A file-backed database is snapshotted first, so a failed migration cannot
    // take the only copy with it. An in-memory one has no file to snapshot and
    // nothing that outlives the process, so backing it up is both impossible
    // and pointless - migrate it directly rather than refusing.
    if db.path() == std::path::Path::new(":memory:") {
        return migrations::migrate(&mut conn);
    }
    migrations::migrate_with_backup(&mut conn, db.path())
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
