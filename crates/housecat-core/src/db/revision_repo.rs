//! Segment revision repository
//!
//! Handles storage and retrieval of segment revision history.

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Database, DbResult};
use crate::models::TargetState;

/// Source type for a segment revision
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RevisionSourceType {
    /// Human translation (manual edit)
    Human,
    /// Machine translation (MT provider)
    Mt,
    /// LLM refinement of existing translation
    Refinement,
    /// Imported from file
    Import,
}

impl RevisionSourceType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Mt => "mt",
            Self::Refinement => "refinement",
            Self::Import => "import",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "human" => Self::Human,
            "mt" => Self::Mt,
            "refinement" => Self::Refinement,
            "import" => Self::Import,
            _ => Self::Human,
        }
    }
}

/// A segment revision representing a point-in-time snapshot of a translation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentRevision {
    /// Unique identifier
    pub id: Uuid,
    /// Parent segment ID
    pub segment_id: Uuid,
    /// Version number (1-based, incrementing)
    pub version: u32,
    /// Target text at this revision
    pub target_text: String,
    /// Whether this revision contains a target, including intentional empty.
    pub target_present: bool,
    /// Source of this revision (human, mt, refinement, import)
    pub source_type: RevisionSourceType,
    /// Character card used for LLM translation (if applicable)
    pub character_card_id: Option<Uuid>,
    /// Prompt template used for LLM translation (if applicable)
    pub prompt_id: Option<Uuid>,
    /// Notes about this revision
    pub notes: Option<String>,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Who created this revision
    pub created_by: Option<String>,
}

impl SegmentRevision {
    /// Create a new segment revision
    pub fn new(
        segment_id: Uuid,
        version: u32,
        target_text: String,
        source_type: RevisionSourceType,
    ) -> Self {
        let state = TargetState::from_legacy(target_text);
        Self::with_target_state(segment_id, version, state, source_type)
    }

    pub(crate) fn with_target_state(
        segment_id: Uuid,
        version: u32,
        target_state: TargetState,
        source_type: RevisionSourceType,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            segment_id,
            version,
            target_text: target_state.target().to_owned(),
            target_present: target_state.is_present(),
            source_type,
            character_card_id: None,
            prompt_id: None,
            notes: None,
            created_at: Utc::now(),
            created_by: None,
        }
    }

    /// Create a revision with LLM context
    pub fn with_llm_context(
        segment_id: Uuid,
        version: u32,
        target_text: String,
        source_type: RevisionSourceType,
        character_card_id: Option<Uuid>,
        prompt_id: Option<Uuid>,
        notes: Option<String>,
    ) -> Self {
        let state = TargetState::from_legacy(target_text);
        Self::with_llm_context_target_state(
            segment_id,
            version,
            state,
            source_type,
            character_card_id,
            prompt_id,
            notes,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn with_llm_context_target_state(
        segment_id: Uuid,
        version: u32,
        target_state: TargetState,
        source_type: RevisionSourceType,
        character_card_id: Option<Uuid>,
        prompt_id: Option<Uuid>,
        notes: Option<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            segment_id,
            version,
            target_text: target_state.target().to_owned(),
            target_present: target_state.is_present(),
            source_type,
            character_card_id,
            prompt_id,
            notes,
            created_at: Utc::now(),
            created_by: None,
        }
    }
}

/// Segment Revision Repository
pub struct RevisionRepository<'a> {
    db: &'a Database,
}

impl<'a> RevisionRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a new revision entry
    pub fn create_revision(
        &self,
        segment_id: &Uuid,
        target_text: &str,
        source_type: RevisionSourceType,
        character_card_id: Option<&Uuid>,
        prompt_id: Option<&Uuid>,
        notes: Option<&str>,
    ) -> DbResult<SegmentRevision> {
        self.create_revision_target_state(
            segment_id,
            &TargetState::from_legacy(target_text.to_owned()),
            source_type,
            character_card_id,
            prompt_id,
            notes,
        )
    }

    pub(crate) fn create_revision_target_state(
        &self,
        segment_id: &Uuid,
        target_state: &TargetState,
        source_type: RevisionSourceType,
        character_card_id: Option<&Uuid>,
        prompt_id: Option<&Uuid>,
        notes: Option<&str>,
    ) -> DbResult<SegmentRevision> {
        let conn = self.db.get()?;

        // Get the next version number for this segment
        let next_version: u32 = conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM segment_revisions WHERE segment_id = ?",
                [segment_id.to_string()],
                |row| row.get(0),
            )
            .unwrap_or(1);

        let revision = SegmentRevision::with_llm_context_target_state(
            *segment_id,
            next_version,
            target_state.clone(),
            source_type,
            character_card_id.copied(),
            prompt_id.copied(),
            notes.map(String::from),
        );

        conn.execute(
            r#"
            INSERT INTO segment_revisions
            (id, segment_id, version, target_text, target_present, source_type, character_card_id, prompt_id, notes, created_at, created_by)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                revision.id.to_string(),
                revision.segment_id.to_string(),
                revision.version,
                revision.target_text,
                revision.target_present,
                revision.source_type.as_str(),
                revision.character_card_id.map(|id| id.to_string()),
                revision.prompt_id.map(|id| id.to_string()),
                revision.notes,
                revision.created_at.to_rfc3339(),
                revision.created_by,
            ],
        )?;

        Ok(revision)
    }

    /// Get all revisions for a segment, ordered by version descending (newest first)
    pub fn get_revisions_for_segment(&self, segment_id: &Uuid) -> DbResult<Vec<SegmentRevision>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM segment_revisions WHERE segment_id = ? ORDER BY version DESC",
        )?;

        let revisions = stmt
            .query_map([segment_id.to_string()], |row| Self::row_to_revision(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(revisions)
    }

    /// Get a specific revision by ID
    pub fn get_revision(&self, id: &Uuid) -> DbResult<Option<SegmentRevision>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM segment_revisions WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_revision(row),
            )
            .optional()?;

        Ok(result)
    }

    /// Get the latest revision for a segment
    pub fn get_latest_revision(&self, segment_id: &Uuid) -> DbResult<Option<SegmentRevision>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM segment_revisions WHERE segment_id = ? ORDER BY version DESC LIMIT 1",
                [segment_id.to_string()],
                |row| Self::row_to_revision(row),
            )
            .optional()?;

        Ok(result)
    }

    /// Get a specific version of a segment's revision
    pub fn get_revision_by_version(
        &self,
        segment_id: &Uuid,
        version: u32,
    ) -> DbResult<Option<SegmentRevision>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM segment_revisions WHERE segment_id = ? AND version = ?",
                params![segment_id.to_string(), version],
                |row| Self::row_to_revision(row),
            )
            .optional()?;

        Ok(result)
    }

    /// Get revision count for a segment
    pub fn get_revision_count(&self, segment_id: &Uuid) -> DbResult<u32> {
        let conn = self.db.get()?;
        let count: u32 = conn.query_row(
            "SELECT COUNT(*) FROM segment_revisions WHERE segment_id = ?",
            [segment_id.to_string()],
            |row| row.get(0),
        )?;

        Ok(count)
    }

    /// Delete all revisions for a segment (used when segment is deleted)
    pub fn delete_revisions_for_segment(&self, segment_id: &Uuid) -> DbResult<usize> {
        let conn = self.db.get()?;
        let count = conn.execute(
            "DELETE FROM segment_revisions WHERE segment_id = ?",
            [segment_id.to_string()],
        )?;

        Ok(count)
    }

    /// Get revisions by source type for a segment
    pub fn get_revisions_by_source_type(
        &self,
        segment_id: &Uuid,
        source_type: RevisionSourceType,
    ) -> DbResult<Vec<SegmentRevision>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM segment_revisions WHERE segment_id = ? AND source_type = ? ORDER BY version DESC",
        )?;

        let revisions = stmt
            .query_map(
                params![segment_id.to_string(), source_type.as_str()],
                |row| Self::row_to_revision(row),
            )?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(revisions)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_revision(row: &Row) -> rusqlite::Result<SegmentRevision> {
        // Parse datetimes with fallback for SQLite's datetime format
        let created_at_str: String = row.get("created_at")?;
        let created_at = chrono::DateTime::parse_from_rfc3339(&created_at_str)
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .or_else(|_| {
                // Try SQLite datetime format: "YYYY-MM-DD HH:MM:SS"
                chrono::NaiveDateTime::parse_from_str(&created_at_str, "%Y-%m-%d %H:%M:%S")
                    .map(|dt| dt.and_utc())
            })
            .unwrap_or_else(|_| chrono::Utc::now());

        // Parse optional UUIDs
        let character_card_id: Option<Uuid> = row
            .get::<_, Option<String>>("character_card_id")?
            .and_then(|s| Uuid::parse_str(&s).ok());

        let prompt_id: Option<Uuid> = row
            .get::<_, Option<String>>("prompt_id")?
            .and_then(|s| Uuid::parse_str(&s).ok());

        let target_text = row.get::<_, String>("target_text")?;
        let target_present = match row.get::<_, i64>("target_present")? {
            0 => false,
            1 => true,
            value => {
                return Err(rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Integer,
                    Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("target_present must be 0 or 1, got {value}"),
                    )),
                ))
            }
        };
        TargetState::try_new(target_text.clone(), target_present).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;

        Ok(SegmentRevision {
            id: Uuid::parse_str(&row.get::<_, String>("id")?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
            segment_id: Uuid::parse_str(&row.get::<_, String>("segment_id")?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
            version: row.get::<_, i64>("version")? as u32,
            target_text,
            target_present,
            source_type: RevisionSourceType::from_str(&row.get::<_, String>("source_type")?),
            character_card_id,
            prompt_id,
            notes: row.get("notes")?,
            created_at,
            created_by: row.get("created_by")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_revision_source_type_roundtrip() {
        let types = [
            RevisionSourceType::Human,
            RevisionSourceType::Mt,
            RevisionSourceType::Refinement,
            RevisionSourceType::Import,
        ];

        for source_type in types {
            let s = source_type.as_str();
            let parsed = RevisionSourceType::from_str(s);
            assert_eq!(source_type, parsed);
        }
    }

    #[test]
    fn test_segment_revision_new() {
        let segment_id = Uuid::new_v4();
        let revision = SegmentRevision::new(
            segment_id,
            1,
            "Test translation".to_string(),
            RevisionSourceType::Human,
        );

        assert_eq!(revision.segment_id, segment_id);
        assert_eq!(revision.version, 1);
        assert_eq!(revision.target_text, "Test translation");
        assert!(revision.target_present);
        assert_eq!(revision.source_type, RevisionSourceType::Human);
        assert!(revision.character_card_id.is_none());
        assert!(revision.prompt_id.is_none());

        let intentional_empty = SegmentRevision::with_target_state(
            segment_id,
            2,
            TargetState::present(String::new()),
            RevisionSourceType::Human,
        );
        assert_eq!(intentional_empty.target_text, "");
        assert!(intentional_empty.target_present);
    }

    #[test]
    fn repository_persists_legacy_and_exact_target_states() {
        let db = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let segment_id = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Revision fixture','en','fr','.','{}')",
            [project_id.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files(id,project_id,filename,format,relative_path)
             VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
            [file_id.to_string(), project_id.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present)
             VALUES (?,?,?,0,'Source','',0)",
            [
                segment_id.to_string(),
                file_id.to_string(),
                project_id.to_string(),
            ],
        )
        .unwrap();
        drop(conn);

        let repo = RevisionRepository::new(&db);
        let absent = repo
            .create_revision(&segment_id, "", RevisionSourceType::Human, None, None, None)
            .unwrap();
        assert!(!absent.target_present);
        let present_empty = repo
            .create_revision_target_state(
                &segment_id,
                &TargetState::present(String::new()),
                RevisionSourceType::Human,
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(present_empty.version, 2);
        assert!(present_empty.target_present);
        assert!(
            repo.get_latest_revision(&segment_id)
                .unwrap()
                .unwrap()
                .target_present
        );
    }
}
