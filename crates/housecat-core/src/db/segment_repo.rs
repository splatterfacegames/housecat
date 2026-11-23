//! Segment repository

use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{
    AttributionSource, MatchInfo, PhaseSource, Segment, SegmentMetadata, SegmentNote,
    SegmentStatus, TargetState,
};

use super::{Database, DbError, DbResult};

/// Segment Repository
pub struct SegmentRepository<'a> {
    db: &'a Database,
}

pub type SegmentContext = (Option<Segment>, Segment, Option<Segment>);

impl<'a> SegmentRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    /// Create a segment
    pub fn create_segment(&self, segment: &Segment) -> DbResult<()> {
        let conn = self.db.get()?;
        let target_state = segment
            .target_state()
            .map_err(|error| DbError::Validation(error.to_string()))?;
        let match_info_json = segment
            .match_info
            .as_ref()
            .map(|m| serde_json::to_string(m).unwrap_or_default());
        let notes_json = serde_json::to_string(&segment.notes).unwrap_or_default();
        let metadata_json = serde_json::to_string(&segment.metadata).unwrap_or_default();

        conn.execute(
            r#"
            INSERT INTO segments 
            (id, file_id, project_id, idx, source, target, target_present, status, locked, match_info, notes, metadata, created_at, modified_at, modified_by, speaker_raw, speaker_id, speaker_source, phase_id, phase_source)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                segment.id.to_string(),
                segment.file_id.to_string(),
                segment.project_id.to_string(),
                segment.index,
                segment.source,
                target_state.target(),
                target_state.is_present(),
                status_to_str(&segment.status),
                segment.locked,
                match_info_json,
                notes_json,
                metadata_json,
                segment.created_at.to_rfc3339(),
                segment.modified_at.to_rfc3339(),
                segment.modified_by,
                segment.speaker_raw,
                segment.speaker_id.map(|v| v.to_string()),
                segment.speaker_source.map(|v| v.as_str()),
                segment.phase_id.map(|v| v.to_string()),
                segment.phase_source.map(|v| v.as_str()),
            ],
        )?;
        Ok(())
    }

    /// Get segment by ID
    pub fn get_segment(&self, id: &Uuid) -> DbResult<Option<Segment>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM segments WHERE id = ?",
                [id.to_string()],
                Self::row_to_segment,
            )
            .optional()?;
        Ok(result)
    }

    /// List segments in a file
    pub fn list_segments_by_file(&self, file_id: &Uuid) -> DbResult<Vec<Segment>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM segments WHERE file_id = ? ORDER BY idx")?;

        log::info!("Loading segments for file");

        let segments = stmt
            .query_map([file_id.to_string()], |row| {
                match Self::row_to_segment(row) {
                    Ok(seg) => Ok(seg),
                    Err(e) => {
                        log::error!("Failed to parse segment row: invalid_segment_row");
                        Err(e)
                    }
                }
            })?
            .collect::<Result<Vec<_>, _>>()?;

        log::info!("Loaded {} segments", segments.len());
        Ok(segments)
    }

    /// List segments in a project
    pub fn list_segments_by_project(&self, project_id: &Uuid) -> DbResult<Vec<Segment>> {
        let conn = self.db.get()?;
        let mut stmt =
            conn.prepare("SELECT * FROM segments WHERE project_id = ? ORDER BY file_id, idx")?;
        let segments = stmt
            .query_map([project_id.to_string()], Self::row_to_segment)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(segments)
    }

    /// List segments by status
    pub fn list_segments_by_status(
        &self,
        project_id: &Uuid,
        status: SegmentStatus,
    ) -> DbResult<Vec<Segment>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM segments WHERE project_id = ? AND status = ? ORDER BY file_id, idx",
        )?;
        let segments = stmt
            .query_map(
                [project_id.to_string(), status_to_str(&status).to_string()],
                Self::row_to_segment,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(segments)
    }

    /// Get segment with context (preceding and following)
    pub fn get_segment_with_context(&self, id: &Uuid) -> DbResult<Option<SegmentContext>> {
        let segment = match self.get_segment(id)? {
            Some(s) => s,
            None => return Ok(None),
        };

        let conn = self.db.get()?;

        // Get preceding segment. The first segment of a file has none: index
        // 0 minus one must not wrap back onto the segment itself.
        let prev: Option<Segment> = match segment.index.checked_sub(1) {
            Some(previous_index) => conn
                .query_row(
                    "SELECT * FROM segments WHERE file_id = ? AND idx = ?",
                    params![segment.file_id.to_string(), previous_index],
                    Self::row_to_segment,
                )
                .optional()?,
            None => None,
        };

        // Get following segment
        let next: Option<Segment> = conn
            .query_row(
                "SELECT * FROM segments WHERE file_id = ? AND idx = ?",
                params![segment.file_id.to_string(), segment.index + 1],
                Self::row_to_segment,
            )
            .optional()?;

        Ok(Some((prev, segment, next)))
    }

    /// Update segment target through the legacy string bridge: nonempty text
    /// is present, empty text is absent (`TargetState::from_legacy`). It
    /// cannot express a present-empty target; adapters that hold the pair
    /// call [`SegmentRepository::update_segment_target_state`] instead.
    pub fn update_segment_target(
        &self,
        id: &Uuid,
        target: &str,
        status: SegmentStatus,
    ) -> DbResult<()> {
        let state = TargetState::from_legacy(target.to_owned());
        self.update_segment_target_state(id, &state, status)
    }

    /// Update a segment's target to an explicit presence pair, writing
    /// `target` and `target_present` in one statement. This is the
    /// presence-aware repository update the adapters use when they hold the
    /// pair and no operation journal applies (packet L00-02, item 1); the
    /// journaled paths are the V1/V2 edit services.
    pub fn update_segment_target_state(
        &self,
        id: &Uuid,
        state: &TargetState,
        status: SegmentStatus,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE segments 
            SET target = ?, target_present = ?, status = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
            WHERE id = ?
            "#,
            params![state.target(), state.is_present(), status_to_str(&status), id.to_string()],
        )?;
        Ok(())
    }

    /// Update segment match info
    pub fn update_segment_match_info(
        &self,
        id: &Uuid,
        match_info: Option<&MatchInfo>,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        let match_info_json = match_info.map(|m| serde_json::to_string(m).unwrap_or_default());
        conn.execute(
            "UPDATE segments SET match_info = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            params![match_info_json, id.to_string()],
        )?;
        Ok(())
    }

    /// Update segment target with match info (for pre-translation)
    pub fn update_segment_with_match(
        &self,
        id: &Uuid,
        target: &str,
        status: SegmentStatus,
        match_info: Option<MatchInfo>,
    ) -> DbResult<()> {
        let state = TargetState::from_legacy(target.to_owned());
        let conn = self.db.get()?;
        let match_info_json = match_info.map(|m| serde_json::to_string(&m).unwrap_or_default());
        conn.execute(
            r#"
            UPDATE segments 
            SET target = ?, target_present = ?, status = ?, match_info = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
            WHERE id = ?
            "#,
            params![state.target(), state.is_present(), status_to_str(&status), match_info_json, id.to_string()],
        )?;
        Ok(())
    }

    /// Lock/unlock segment
    pub fn set_segment_locked(&self, id: &Uuid, locked: bool) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "UPDATE segments SET locked = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            params![locked, id.to_string()],
        )?;
        Ok(())
    }

    /// Update segment status
    pub fn update_segment_status(&self, id: &Uuid, status: SegmentStatus) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "UPDATE segments SET status = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            params![status_to_str(&status), id.to_string()],
        )?;
        Ok(())
    }

    /// Add note to segment
    pub fn add_segment_note(&self, id: &Uuid, note: &SegmentNote) -> DbResult<()> {
        let conn = self.db.get()?;

        // Get current notes
        let notes_json: Option<String> = conn.query_row(
            "SELECT notes FROM segments WHERE id = ?",
            [id.to_string()],
            |row| row.get(0),
        )?;

        let mut notes: Vec<SegmentNote> = notes_json
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        notes.push(note.clone());

        let new_notes_json = serde_json::to_string(&notes).unwrap_or_default();
        conn.execute(
            "UPDATE segments SET notes = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            params![new_notes_json, id.to_string()],
        )?;

        Ok(())
    }

    /// Delete segment
    pub fn delete_segment(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute("DELETE FROM segments WHERE id = ?", [id.to_string()])?;
        Ok(())
    }

    /// Delete all segments in a file
    pub fn delete_segments_by_file(&self, file_id: &Uuid) -> DbResult<usize> {
        let conn = self.db.get()?;
        let count = conn.execute(
            "DELETE FROM segments WHERE file_id = ?",
            [file_id.to_string()],
        )?;
        Ok(count)
    }

    /// Bulk insert segments
    pub fn bulk_insert_segments(&self, segments: &[Segment]) -> DbResult<usize> {
        if segments.is_empty() {
            return Ok(0);
        }

        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;

        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO segments
                (id, file_id, project_id, idx, source, target, target_present, status, locked, staged, match_info, notes, metadata, created_at, modified_at, modified_by, speaker_raw, speaker_id, speaker_source, phase_id, phase_source)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )?;

            for segment in segments {
                let target_state = segment
                    .target_state()
                    .map_err(|error| DbError::Validation(error.to_string()))?;
                let match_info_json = segment
                    .match_info
                    .as_ref()
                    .map(|m| serde_json::to_string(m).unwrap_or_default());
                let notes_json = serde_json::to_string(&segment.notes).unwrap_or_default();
                let metadata_json = serde_json::to_string(&segment.metadata).unwrap_or_default();

                stmt.execute(params![
                    segment.id.to_string(),
                    segment.file_id.to_string(),
                    segment.project_id.to_string(),
                    segment.index,
                    segment.source,
                    target_state.target(),
                    target_state.is_present(),
                    status_to_str(&segment.status),
                    segment.locked,
                    segment.staged,
                    match_info_json,
                    notes_json,
                    metadata_json,
                    segment.created_at.to_rfc3339(),
                    segment.modified_at.to_rfc3339(),
                    segment.modified_by,
                    segment.speaker_raw,
                    segment.speaker_id.map(|v| v.to_string()),
                    segment.speaker_source.map(|v| v.as_str()),
                    segment.phase_id.map(|v| v.to_string()),
                    segment.phase_source.map(|v| v.as_str()),
                ])?;
            }
        }

        tx.commit()?;
        Ok(segments.len())
    }

    /// Find identical segments (for auto-propagation)
    pub fn find_identical_segments(
        &self,
        project_id: &Uuid,
        source: &str,
        exclude_id: &Uuid,
    ) -> DbResult<Vec<Segment>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM segments WHERE project_id = ? AND source = ? AND id != ? ORDER BY file_id, idx",
        )?;
        let segments = stmt
            .query_map(
                [
                    project_id.to_string(),
                    source.to_string(),
                    exclude_id.to_string(),
                ],
                Self::row_to_segment,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(segments)
    }

    /// Get project statistics
    pub fn get_project_stats(&self, project_id: &Uuid) -> DbResult<SegmentStats> {
        let conn = self.db.get()?;

        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM segments WHERE project_id = ?",
            [project_id.to_string()],
            |row| row.get(0),
        )?;

        let translated: i64 = conn.query_row(
            "SELECT COUNT(*) FROM segments WHERE project_id = ? AND status != 'draft'",
            [project_id.to_string()],
            |row| row.get(0),
        )?;

        let reviewed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM segments WHERE project_id = ? AND status IN ('reviewed', 'approved')",
            [project_id.to_string()],
            |row| row.get(0),
        )?;

        let approved: i64 = conn.query_row(
            "SELECT COUNT(*) FROM segments WHERE project_id = ? AND status = 'approved'",
            [project_id.to_string()],
            |row| row.get(0),
        )?;

        let locked: i64 = conn.query_row(
            "SELECT COUNT(*) FROM segments WHERE project_id = ? AND locked = 1",
            [project_id.to_string()],
            |row| row.get(0),
        )?;

        Ok(SegmentStats {
            total: total as u32,
            translated: translated as u32,
            reviewed: reviewed as u32,
            approved: approved as u32,
            locked: locked as u32,
        })
    }

    // =========================================================
    // Staging operations
    // =========================================================

    /// Stage segments for commit
    pub fn stage_segments(&self, segment_ids: &[Uuid]) -> DbResult<usize> {
        if segment_ids.is_empty() {
            return Ok(0);
        }

        let conn = self.db.get()?;
        let placeholders = segment_ids
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("UPDATE segments SET staged = 1 WHERE id IN ({placeholders})");

        let params: Vec<String> = segment_ids.iter().map(|id| id.to_string()).collect();
        let param_refs: Vec<&dyn rusqlite::ToSql> =
            params.iter().map(|p| p as &dyn rusqlite::ToSql).collect();

        let count = conn.execute(&sql, param_refs.as_slice())?;
        Ok(count)
    }

    /// Unstage segments
    pub fn unstage_segments(&self, segment_ids: &[Uuid]) -> DbResult<usize> {
        if segment_ids.is_empty() {
            return Ok(0);
        }

        let conn = self.db.get()?;
        let placeholders = segment_ids
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("UPDATE segments SET staged = 0 WHERE id IN ({placeholders})");

        let params: Vec<String> = segment_ids.iter().map(|id| id.to_string()).collect();
        let param_refs: Vec<&dyn rusqlite::ToSql> =
            params.iter().map(|p| p as &dyn rusqlite::ToSql).collect();

        let count = conn.execute(&sql, param_refs.as_slice())?;
        Ok(count)
    }

    /// Get all staged segments for a project
    pub fn get_staged_segments(&self, project_id: &Uuid) -> DbResult<Vec<Segment>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM segments WHERE project_id = ? AND staged = 1 ORDER BY file_id, idx",
        )?;
        let segments = stmt
            .query_map([project_id.to_string()], Self::row_to_segment)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(segments)
    }

    /// Clear all staged flags for a project (after commit)
    pub fn clear_staged(&self, project_id: &Uuid) -> DbResult<usize> {
        let conn = self.db.get()?;
        let count = conn.execute(
            "UPDATE segments SET staged = 0 WHERE project_id = ? AND staged = 1",
            [project_id.to_string()],
        )?;
        Ok(count)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    /// Attribute a segment to a character, or clear the attribution with `None`.
    pub fn set_speaker(
        &self,
        id: &Uuid,
        speaker_id: Option<&Uuid>,
        source: Option<AttributionSource>,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        // Provenance without an attribution would be a lie, so clearing one
        // clears the other.
        let source = speaker_id.and(source);
        conn.execute(
            "UPDATE segments SET speaker_id = ?, speaker_source = ? WHERE id = ?",
            params![
                speaker_id.map(|id| id.to_string()),
                source.map(|s| s.as_str()),
                id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Set one segment's narrative phase, or clear it with `None`.
    pub fn set_phase(
        &self,
        id: &Uuid,
        phase_id: Option<&Uuid>,
        source: Option<PhaseSource>,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        let source = phase_id.and(source);
        conn.execute(
            "UPDATE segments SET phase_id = ?, phase_source = ? WHERE id = ?",
            params![
                phase_id.map(|id| id.to_string()),
                source.map(|s| s.as_str()),
                id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Stamp a narrative phase onto many segments at once, or clear it.
    pub fn bulk_set_phase(
        &self,
        segment_ids: &[Uuid],
        phase_id: Option<&Uuid>,
        source: Option<PhaseSource>,
    ) -> DbResult<usize> {
        if segment_ids.is_empty() {
            return Ok(0);
        }

        let source = phase_id.and(source);
        let conn = self.db.get()?;
        let placeholders = segment_ids
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "UPDATE segments SET phase_id = ?, phase_source = ? WHERE id IN ({})",
            placeholders
        );

        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![
            Box::new(phase_id.map(|id| id.to_string())),
            Box::new(source.map(|s| s.as_str().to_string())),
        ];
        params.extend(
            segment_ids
                .iter()
                .map(|id| Box::new(id.to_string()) as Box<dyn rusqlite::ToSql>),
        );
        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let count = conn.execute(&sql, param_refs.as_slice())?;
        Ok(count)
    }

    pub(crate) fn row_to_segment(row: &Row) -> rusqlite::Result<Segment> {
        // Use named column access for robustness (handles both fresh DBs and migrated DBs)
        let match_info: Option<MatchInfo> = row
            .get::<_, Option<String>>("match_info")?
            .and_then(|s| serde_json::from_str(&s).ok());

        let notes: Vec<SegmentNote> = row
            .get::<_, Option<String>>("notes")?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let metadata: SegmentMetadata = row
            .get::<_, Option<String>>("metadata")?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let created_at = crate::db::parse_datetime(&row.get::<_, String>("created_at")?);
        let modified_at = crate::db::parse_datetime(&row.get::<_, String>("modified_at")?);

        let target = row.get::<_, String>("target")?;
        let target_present =
            strict_boolean(row.get::<_, i64>("target_present")?, "target_present")?;
        TargetState::try_new(target.clone(), target_present).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;

        Ok(Segment {
            id: Uuid::parse_str(&row.get::<_, String>("id")?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
            file_id: Uuid::parse_str(&row.get::<_, String>("file_id")?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
            project_id: Uuid::parse_str(&row.get::<_, String>("project_id")?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    2,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
            index: row.get::<_, i64>("idx")? as u32,
            source: row.get("source")?,
            target,
            target_present,
            status: str_to_status(&row.get::<_, String>("status")?),
            locked: row.get("locked")?,
            staged: row.get("staged")?,
            match_info,
            notes,
            metadata,
            created_at,
            modified_at,
            modified_by: row.get("modified_by")?,
            revision: row.get("edit_revision")?,
            speaker_raw: row.get("speaker_raw")?,
            speaker_id: row
                .get::<_, Option<String>>("speaker_id")?
                .map(|s| crate::db::parse_db_uuid(&s))
                .transpose()?,
            speaker_source: row
                .get::<_, Option<String>>("speaker_source")?
                .as_deref()
                .and_then(AttributionSource::from_db_str),
            phase_id: row
                .get::<_, Option<String>>("phase_id")?
                .map(|s| crate::db::parse_db_uuid(&s))
                .transpose()?,
            phase_source: row
                .get::<_, Option<String>>("phase_source")?
                .as_deref()
                .and_then(PhaseSource::from_db_str),
        })
    }
}

/// Segment statistics
#[derive(Debug, Clone)]
pub struct SegmentStats {
    pub total: u32,
    pub translated: u32,
    pub reviewed: u32,
    pub approved: u32,
    pub locked: u32,
}

impl SegmentStats {
    pub fn progress(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.translated as f32 / self.total as f32) * 100.0
        }
    }
}

fn status_to_str(status: &SegmentStatus) -> &'static str {
    match status {
        SegmentStatus::Draft => "draft",
        SegmentStatus::Translated => "translated",
        SegmentStatus::Reviewed => "reviewed",
        SegmentStatus::Approved => "approved",
        SegmentStatus::Rejected => "rejected",
    }
}

fn strict_boolean(value: i64, column: &str) -> rusqlite::Result<bool> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Integer,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("{column} must be 0 or 1"),
            )),
        )),
    }
}

fn str_to_status(s: &str) -> SegmentStatus {
    match s {
        "draft" => SegmentStatus::Draft,
        "translated" => SegmentStatus::Translated,
        "reviewed" => SegmentStatus::Reviewed,
        "approved" => SegmentStatus::Approved,
        "rejected" => SegmentStatus::Rejected,
        _ => SegmentStatus::Draft,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Database, Uuid, Uuid) {
        let db = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings) VALUES (?1,'P','en','ja','/p','{}')",
            [project_id.to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO project_files(id,project_id,filename,format,relative_path) VALUES (?1,?2,'f','json','f')",
            [file_id.to_string(), project_id.to_string()],
        ).unwrap();
        drop(conn);
        (db, project_id, file_id)
    }

    #[test]
    fn legacy_target_writers_store_derived_presence_and_non_target_writes_preserve_it() {
        let (db, project_id, file_id) = fixture();
        let repo = SegmentRepository::new(&db);
        let mut segment = Segment::new(file_id, project_id, 0, "Hello".to_string());
        segment.set_target("Bonjour".into());
        repo.create_segment(&segment).unwrap();
        assert!(
            repo.get_segment(&segment.id)
                .unwrap()
                .unwrap()
                .target_present
        );

        repo.update_segment_target(&segment.id, "", SegmentStatus::Draft)
            .unwrap();
        assert!(
            !repo
                .get_segment(&segment.id)
                .unwrap()
                .unwrap()
                .target_present
        );

        repo.update_segment_with_match(&segment.id, "Salut", SegmentStatus::Translated, None)
            .unwrap();
        let matched = repo.get_segment(&segment.id).unwrap().unwrap();
        assert_eq!(matched.target, "Salut");
        assert!(matched.target_present);
        repo.update_segment_target_state(
            &segment.id,
            &TargetState::present(String::new()),
            SegmentStatus::Translated,
        )
        .unwrap();
        repo.set_segment_locked(&segment.id, true).unwrap();
        let stored = repo.get_segment(&segment.id).unwrap().unwrap();
        assert_eq!(stored.target, "");
        assert!(stored.target_present);
        assert!(stored.locked);
    }

    #[test]
    fn create_and_bulk_insert_reject_inconsistent_programmatic_pairs() {
        let (db, project_id, file_id) = fixture();
        let repo = SegmentRepository::new(&db);
        let mut invalid = Segment::new(file_id, project_id, 0, "Hello".into());
        invalid.target = "nonempty without presence".into();
        assert!(matches!(
            repo.create_segment(&invalid),
            Err(DbError::Validation(_))
        ));
        assert!(matches!(
            repo.bulk_insert_segments(&[invalid]),
            Err(DbError::Validation(_))
        ));
    }
}
