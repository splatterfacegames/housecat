//! Voice repository — phase boundaries, phase materialization, attribution queue
//!
//! Owns `character_phase_boundaries`, the *only* authoritative record of where a
//! narrative phase begins. Nothing here derives a boundary from segment text:
//! [`VoiceRepository::create_boundary`] takes a fully-formed [`PhaseBoundary`],
//! which cannot be constructed without an explicit phase and anchor index.
//!
//! Also holds the two bulk operations that read and write the `segments` voice
//! columns across many rows at once: the phase materializer's range stamp, and
//! the unattributed-speaker work queue.
//!
//! Like the other repositories this layer is dumb. Which segments *should* carry
//! which phase is decided by `services::voice`; this module only writes what it
//! is told.

use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{DecidedBy, PhaseBoundary, PhaseSource, UnattributedSpeaker};

use super::{parse_db_timestamp, parse_db_uuid, Database, DbResult};

/// Voice Repository
pub struct VoiceRepository<'a> {
    db: &'a Database,
}

impl<'a> VoiceRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Phase boundary CRUD
    // =========================================================

    /// Record a phase boundary.
    ///
    /// `(file_id, character_id, from_idx)` is UNIQUE, so marking the same point
    /// twice is a constraint error rather than a duplicate; callers that want
    /// re-marking to be idempotent should use [`Self::upsert_boundary`].
    pub fn create_boundary(&self, boundary: &PhaseBoundary) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT INTO character_phase_boundaries
            (id, project_id, file_id, character_id, phase_id, from_idx, from_segment_id,
             note, decided_by, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                boundary.id.to_string(),
                boundary.project_id.to_string(),
                boundary.file_id.to_string(),
                boundary.character_id.to_string(),
                boundary.phase_id.to_string(),
                boundary.from_idx,
                boundary.from_segment_id.map(|id| id.to_string()),
                boundary.note,
                boundary.decided_by.as_str(),
                boundary.created_at.to_rfc3339(),
            ],
        )?;

        Ok(())
    }

    /// Record a phase boundary, replacing any existing boundary for the same
    /// `(file_id, character_id, from_idx)`.
    ///
    /// Re-marking a point a human has already marked is a correction, not a
    /// conflict — but it is still explicit: the new phase, note and decider all
    /// come from the caller.
    pub fn upsert_boundary(&self, boundary: &PhaseBoundary) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT INTO character_phase_boundaries
            (id, project_id, file_id, character_id, phase_id, from_idx, from_segment_id,
             note, decided_by, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT (file_id, character_id, from_idx) DO UPDATE SET
                phase_id = excluded.phase_id,
                from_segment_id = excluded.from_segment_id,
                note = excluded.note,
                decided_by = excluded.decided_by
            "#,
            params![
                boundary.id.to_string(),
                boundary.project_id.to_string(),
                boundary.file_id.to_string(),
                boundary.character_id.to_string(),
                boundary.phase_id.to_string(),
                boundary.from_idx,
                boundary.from_segment_id.map(|id| id.to_string()),
                boundary.note,
                boundary.decided_by.as_str(),
                boundary.created_at.to_rfc3339(),
            ],
        )?;

        Ok(())
    }

    /// Get a boundary by id.
    pub fn get_boundary(&self, id: &Uuid) -> DbResult<Option<PhaseBoundary>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM character_phase_boundaries WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_boundary(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List every boundary in a file, in the order the materializer walks them.
    pub fn list_boundaries_for_file(&self, file_id: &Uuid) -> DbResult<Vec<PhaseBoundary>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT * FROM character_phase_boundaries
            WHERE file_id = ?
            ORDER BY character_id, from_idx
            "#,
        )?;
        let boundaries = stmt
            .query_map([file_id.to_string()], |row| Self::row_to_boundary(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(boundaries)
    }

    /// List one character's boundaries in a file, ascending by `from_idx`.
    ///
    /// Each boundary applies from its `from_idx` until the next one in this
    /// list, which is why the ordering matters.
    pub fn list_boundaries_for_character(
        &self,
        file_id: &Uuid,
        character_id: &Uuid,
    ) -> DbResult<Vec<PhaseBoundary>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT * FROM character_phase_boundaries
            WHERE file_id = ? AND character_id = ?
            ORDER BY from_idx
            "#,
        )?;
        let boundaries = stmt
            .query_map(params![file_id.to_string(), character_id.to_string()], |row| {
                Self::row_to_boundary(row)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(boundaries)
    }

    /// List every boundary in a project.
    pub fn list_boundaries_for_project(&self, project_id: &Uuid) -> DbResult<Vec<PhaseBoundary>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT * FROM character_phase_boundaries
            WHERE project_id = ?
            ORDER BY file_id, character_id, from_idx
            "#,
        )?;
        let boundaries = stmt
            .query_map([project_id.to_string()], |row| Self::row_to_boundary(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(boundaries)
    }

    /// Delete a boundary. Segments keep whatever phase was last materialized
    /// until the materializer runs again — un-stamping is a separate, explicit
    /// step.
    pub fn delete_boundary(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "DELETE FROM character_phase_boundaries WHERE id = ?",
            [id.to_string()],
        )?;
        Ok(())
    }

    // =========================================================
    // Phase materialization (bulk segment writes)
    // =========================================================

    /// Stamp a phase onto every segment of one character within an index range
    /// of a file.
    ///
    /// `from_idx` is inclusive, `until_idx` exclusive; `None` means "to the end
    /// of the file". Only segments already attributed to `character_id` are
    /// touched — a phase without a speaker would be meaningless.
    ///
    /// This is a raw primitive: it overwrites whatever phase those segments
    /// carried, including a manually set one. Deciding what to preserve is the
    /// materializer's job, not this layer's.
    ///
    /// `modified_at` is deliberately *not* bumped: attribution is metadata about
    /// the source, not an edit to the translation, and restamping a whole file
    /// must not make every segment look freshly touched.
    pub fn set_phase_for_range(
        &self,
        file_id: &Uuid,
        character_id: &Uuid,
        from_idx: u32,
        until_idx: Option<u32>,
        phase_id: &Uuid,
        source: PhaseSource,
    ) -> DbResult<usize> {
        let conn = self.db.get()?;
        let count = conn.execute(
            r#"
            UPDATE segments
            SET phase_id = ?1, phase_source = ?2
            WHERE file_id = ?3 AND speaker_id = ?4 AND idx >= ?5
              AND (?6 IS NULL OR idx < ?6)
            "#,
            params![
                phase_id.to_string(),
                source.as_str(),
                file_id.to_string(),
                character_id.to_string(),
                from_idx,
                until_idx,
            ],
        )?;
        Ok(count)
    }

    /// Clear the materialized phase from every segment of one character in a
    /// file, so the materializer can restamp from scratch.
    ///
    /// Like [`Self::set_phase_for_range`] this is unconditional; preserving
    /// manual assignments is a policy decision for `services::voice`.
    pub fn clear_phases_for_character(&self, file_id: &Uuid, character_id: &Uuid) -> DbResult<usize> {
        let conn = self.db.get()?;
        let count = conn.execute(
            r#"
            UPDATE segments
            SET phase_id = NULL, phase_source = NULL
            WHERE file_id = ? AND speaker_id = ?
            "#,
            params![file_id.to_string(), character_id.to_string()],
        )?;
        Ok(count)
    }

    // =========================================================
    // Attribution work queue
    // =========================================================

    /// The "12 unattributed speaker tags" work queue: tags a parser found but
    /// that no alias has resolved to a character, with how often each occurs.
    ///
    /// Ordered most frequent first, because that is the order a translator wants
    /// to clear them in. Segments carrying no tag at all are invisible here and
    /// stay that way — absent attribution is silent.
    pub fn list_unattributed_speakers(&self, project_id: &Uuid) -> DbResult<Vec<UnattributedSpeaker>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT speaker_raw, COUNT(*) AS occurrences
            FROM segments
            WHERE project_id = ? AND speaker_raw IS NOT NULL AND speaker_id IS NULL
            GROUP BY speaker_raw
            ORDER BY occurrences DESC, speaker_raw
            "#,
        )?;

        let speakers = stmt
            .query_map([project_id.to_string()], |row| {
                Ok(UnattributedSpeaker {
                    speaker_raw: row.get("speaker_raw")?,
                    count: row.get::<_, i64>("occurrences")? as u32,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(speakers)
    }

    /// Same queue, narrowed to one file.
    pub fn list_unattributed_speakers_in_file(&self, file_id: &Uuid) -> DbResult<Vec<UnattributedSpeaker>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT speaker_raw, COUNT(*) AS occurrences
            FROM segments
            WHERE file_id = ? AND speaker_raw IS NOT NULL AND speaker_id IS NULL
            GROUP BY speaker_raw
            ORDER BY occurrences DESC, speaker_raw
            "#,
        )?;

        let speakers = stmt
            .query_map([file_id.to_string()], |row| {
                Ok(UnattributedSpeaker {
                    speaker_raw: row.get("speaker_raw")?,
                    count: row.get::<_, i64>("occurrences")? as u32,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(speakers)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_boundary(row: &Row) -> rusqlite::Result<PhaseBoundary> {
        Ok(PhaseBoundary {
            id: parse_db_uuid(&row.get::<_, String>("id")?)?,
            project_id: parse_db_uuid(&row.get::<_, String>("project_id")?)?,
            file_id: parse_db_uuid(&row.get::<_, String>("file_id")?)?,
            character_id: parse_db_uuid(&row.get::<_, String>("character_id")?)?,
            phase_id: parse_db_uuid(&row.get::<_, String>("phase_id")?)?,
            from_idx: row.get::<_, i64>("from_idx")? as u32,
            from_segment_id: row
                .get::<_, Option<String>>("from_segment_id")?
                .and_then(|s| Uuid::parse_str(&s).ok()),
            note: row.get("note")?,
            // The column has a CHECK constraint, so an unknown value cannot be
            // stored; falling back to Human keeps reads infallible.
            decided_by: DecidedBy::from_db_str(&row.get::<_, String>("decided_by")?)
                .unwrap_or(DecidedBy::Human),
            created_at: parse_db_timestamp(&row.get::<_, String>("created_at")?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{insert_test_file, insert_test_project};
    use crate::db::{CharacterRepository, SegmentRepository};
    use crate::models::{Character, CharacterPhase, Segment};

    /// Build a project + file + character + two phases, and a run of segments
    /// all attributed to that character.
    fn fixture(db: &Database, segment_count: u32) -> (Uuid, Uuid, Character, CharacterPhase, CharacterPhase) {
        let project_id = insert_test_project(db);
        let file_id = insert_test_file(db, &project_id);

        let char_repo = CharacterRepository::new(db);
        let character = Character::new("miyako".to_string(), "Miyako".to_string());
        char_repo.create_character(&character).unwrap();

        let p1 = CharacterPhase::new(character.id, "p1-shy".to_string(), "Act 1".to_string(), 0);
        let p3 = CharacterPhase::new(character.id, "p3-yandere".to_string(), "Act 3".to_string(), 2);
        char_repo.create_phase(&p1).unwrap();
        char_repo.create_phase(&p3).unwrap();

        let segments: Vec<Segment> = (0..segment_count)
            .map(|i| {
                let mut s = Segment::new(file_id, project_id, i, format!("line {}", i));
                s.speaker_raw = Some("Miyako".to_string());
                s.speaker_id = Some(character.id);
                s
            })
            .collect();
        SegmentRepository::new(db).bulk_insert_segments(&segments).unwrap();

        (project_id, file_id, character, p1, p3)
    }

    #[test]
    fn test_boundary_crud() {
        let db = Database::in_memory().unwrap();
        let (project_id, file_id, character, p1, p3) = fixture(&db, 10);
        let repo = VoiceRepository::new(&db);

        let mut boundary = PhaseBoundary::new(project_id, file_id, character.id, p3.id, 4, DecidedBy::Agent);
        boundary.note = Some("she snaps here".to_string());
        repo.create_boundary(&boundary).unwrap();

        let loaded = repo.get_boundary(&boundary.id).unwrap().unwrap();
        assert_eq!(loaded.phase_id, p3.id);
        assert_eq!(loaded.from_idx, 4);
        assert_eq!(loaded.decided_by, DecidedBy::Agent);
        assert_eq!(loaded.note.as_deref(), Some("she snaps here"));

        // (file, character, from_idx) is unique: a second mark at the same point
        // must be an explicit correction, not a silent duplicate.
        let dup = PhaseBoundary::new(project_id, file_id, character.id, p1.id, 4, DecidedBy::Human);
        assert!(repo.create_boundary(&dup).is_err());

        repo.upsert_boundary(&dup).unwrap();
        let corrected = repo.list_boundaries_for_character(&file_id, &character.id).unwrap();
        assert_eq!(corrected.len(), 1);
        assert_eq!(corrected[0].phase_id, p1.id);
        assert_eq!(corrected[0].decided_by, DecidedBy::Human);

        assert_eq!(repo.list_boundaries_for_file(&file_id).unwrap().len(), 1);
        assert_eq!(repo.list_boundaries_for_project(&project_id).unwrap().len(), 1);

        repo.delete_boundary(&boundary.id).unwrap();
        assert!(repo.list_boundaries_for_file(&file_id).unwrap().is_empty());
    }

    #[test]
    fn test_boundaries_list_in_ascending_index_order() {
        let db = Database::in_memory().unwrap();
        let (project_id, file_id, character, p1, p3) = fixture(&db, 10);
        let repo = VoiceRepository::new(&db);

        // Inserted out of order on purpose.
        repo.create_boundary(&PhaseBoundary::new(project_id, file_id, character.id, p3.id, 6, DecidedBy::Human))
            .unwrap();
        repo.create_boundary(&PhaseBoundary::new(project_id, file_id, character.id, p1.id, 2, DecidedBy::Human))
            .unwrap();

        let boundaries = repo.list_boundaries_for_character(&file_id, &character.id).unwrap();
        assert_eq!(boundaries.iter().map(|b| b.from_idx).collect::<Vec<_>>(), vec![2, 6]);
    }

    #[test]
    fn test_set_phase_for_range_stamps_only_the_range() {
        let db = Database::in_memory().unwrap();
        let (_project_id, file_id, character, p1, p3) = fixture(&db, 10);
        let repo = VoiceRepository::new(&db);
        let seg_repo = SegmentRepository::new(&db);

        // [0, 4) -> p1, [4, end] -> p3
        assert_eq!(
            repo.set_phase_for_range(&file_id, &character.id, 0, Some(4), &p1.id, PhaseSource::Boundary)
                .unwrap(),
            4
        );
        assert_eq!(
            repo.set_phase_for_range(&file_id, &character.id, 4, None, &p3.id, PhaseSource::Boundary)
                .unwrap(),
            6
        );

        let segments = seg_repo.list_segments_by_file(&file_id).unwrap();
        for segment in &segments {
            let expected = if segment.index < 4 { p1.id } else { p3.id };
            assert_eq!(segment.phase_id, Some(expected), "segment {}", segment.index);
            assert_eq!(segment.phase_source, Some(PhaseSource::Boundary));
        }

        // Clearing removes both the id and the provenance.
        assert_eq!(repo.clear_phases_for_character(&file_id, &character.id).unwrap(), 10);
        let segments = seg_repo.list_segments_by_file(&file_id).unwrap();
        assert!(segments.iter().all(|s| s.phase_id.is_none() && s.phase_source.is_none()));
    }

    #[test]
    fn test_set_phase_for_range_ignores_other_speakers() {
        let db = Database::in_memory().unwrap();
        let (project_id, file_id, character, p1, _p3) = fixture(&db, 4);
        let repo = VoiceRepository::new(&db);
        let seg_repo = SegmentRepository::new(&db);

        // A second character's lines interleaved in the same range.
        let char_repo = CharacterRepository::new(&db);
        let other = Character::new("kaoru".to_string(), "Kaoru".to_string());
        char_repo.create_character(&other).unwrap();

        let mut foreign = Segment::new(file_id, project_id, 100, "kaoru line".to_string());
        foreign.speaker_id = Some(other.id);
        // And one line nobody is attributed to at all.
        let orphan = Segment::new(file_id, project_id, 101, "narration".to_string());
        seg_repo.bulk_insert_segments(&[foreign.clone(), orphan.clone()]).unwrap();

        let stamped = repo
            .set_phase_for_range(&file_id, &character.id, 0, None, &p1.id, PhaseSource::Boundary)
            .unwrap();
        assert_eq!(stamped, 4, "only Miyako's four lines");

        assert!(seg_repo.get_segment(&foreign.id).unwrap().unwrap().phase_id.is_none());
        assert!(seg_repo.get_segment(&orphan.id).unwrap().unwrap().phase_id.is_none());
    }

    #[test]
    fn test_unattributed_speaker_queue() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let file_id = insert_test_file(&db, &project_id);
        let other_file_id = insert_test_file(&db, &project_id);

        let char_repo = CharacterRepository::new(&db);
        let character = Character::new("miyako".to_string(), "Miyako".to_string());
        char_repo.create_character(&character).unwrap();

        let mut segments = Vec::new();
        // Three unresolved "???" plus one unresolved "Voice" in the first file.
        for (i, tag) in ["???", "???", "???", "Voice"].iter().enumerate() {
            let mut s = Segment::new(file_id, project_id, i as u32, format!("line {}", i));
            s.speaker_raw = Some(tag.to_string());
            segments.push(s);
        }
        // A resolved tag must not appear in the queue.
        let mut resolved = Segment::new(file_id, project_id, 10, "resolved".to_string());
        resolved.speaker_raw = Some("Miyako".to_string());
        resolved.speaker_id = Some(character.id);
        segments.push(resolved);
        // Neither must a segment with no tag at all.
        segments.push(Segment::new(file_id, project_id, 11, "narration".to_string()));
        // One more "???" in a different file of the same project.
        let mut elsewhere = Segment::new(other_file_id, project_id, 0, "other file".to_string());
        elsewhere.speaker_raw = Some("???".to_string());
        segments.push(elsewhere);

        SegmentRepository::new(&db).bulk_insert_segments(&segments).unwrap();

        let repo = VoiceRepository::new(&db);
        let queue = repo.list_unattributed_speakers(&project_id).unwrap();
        assert_eq!(queue.len(), 2);
        assert_eq!(queue[0].speaker_raw, "???");
        assert_eq!(queue[0].count, 4);
        assert_eq!(queue[1].speaker_raw, "Voice");
        assert_eq!(queue[1].count, 1);

        let file_queue = repo.list_unattributed_speakers_in_file(&file_id).unwrap();
        assert_eq!(file_queue[0].count, 3, "file scope excludes the other file");
    }
}
