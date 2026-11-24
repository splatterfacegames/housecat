//! Packet L02-11: the invariants of source reconciliation.
//!
//! The fixture is the plan's acceptance case (`crowdin-scenario-1-1`): a
//! keyed PO file whose units are translated across all three presence
//! populations, approved, annotated, locked and attributed, reimported from a
//! source that has been reordered, has one changed source, one removal and
//! one addition.

use std::collections::HashMap;
use std::path::PathBuf;

use uuid::Uuid;

use super::*;
use crate::db::{ProjectRepository, SegmentRepository};
use crate::models::{
    ActorId, FileStats, LanguageCode, OperationId, Project, ProjectFile, SegmentStatus, TargetState,
};

const PO_V1: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo\"\nmsgstr \"\"\n\n\
msgctxt \"key.c\"\nmsgid \"Charlie\"\nmsgstr \"\"\n\n\
msgctxt \"key.d\"\nmsgid \"Delta\"\nmsgstr \"\"\n";

/// Reordered (c, b, a), `key.b`'s source changed, `key.d` gone, `key.e` new.
const PO_V2: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
msgctxt \"key.c\"\nmsgid \"Charlie\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo, revised\"\nmsgstr \"\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n\n\
msgctxt \"key.e\"\nmsgid \"Echo\"\nmsgstr \"\"\n";

/// A pure reorder: the same four units, nothing else changed.
const PO_REORDERED: &str =
    "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
msgctxt \"key.d\"\nmsgid \"Delta\"\nmsgstr \"\"\n\n\
msgctxt \"key.c\"\nmsgid \"Charlie\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo\"\nmsgstr \"\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n";

struct Fixture {
    _dir: tempfile::TempDir,
    db: Database,
    project_id: Uuid,
    file_id: Uuid,
    source_path: PathBuf,
    character_id: Uuid,
    phase_id: Uuid,
    before: HashMap<String, Segment>,
}

impl Fixture {
    fn segments(&self) -> Vec<Segment> {
        SegmentRepository::new(&self.db)
            .list_segments_by_file(&self.file_id)
            .unwrap()
    }

    fn by_key(&self, key: &str) -> Option<Segment> {
        self.segments()
            .into_iter()
            .find(|segment| segment.metadata.original_id.as_deref() == Some(key))
    }

    fn count(&self, sql: &str, param: &str) -> i64 {
        self.db
            .get()
            .unwrap()
            .query_row(sql, [param], |row| row.get(0))
            .unwrap()
    }

    fn publish(&self, source: &str) {
        std::fs::write(&self.source_path, source).unwrap();
    }

    fn request(&self) -> ReconcileRequest {
        ReconcileRequest {
            file_id: self.file_id,
            actor_id: ActorId("test:reconcile".into()),
            operation_id: OperationId(Uuid::new_v4()),
        }
    }

    /// Every row of the tables a reconciliation may touch, as text.
    fn dump(&self) -> Vec<String> {
        let conn = self.db.get().unwrap();
        let mut out = Vec::new();
        for (table, order) in [
            ("segments", "idx, id"),
            ("segment_revisions", "id"),
            ("operations", "id"),
            ("operation_changes", "operation_id, ordinal"),
            ("project_files", "id"),
        ] {
            let mut stmt = conn
                .prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))
                .unwrap();
            let columns = stmt.column_count();
            let rows = stmt
                .query_map([], |row| {
                    let mut cells = Vec::new();
                    for index in 0..columns {
                        cells.push(format!("{:?}", row.get::<_, rusqlite::types::Value>(index)?));
                    }
                    Ok(format!("{table}: {}", cells.join("|")))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            out.extend(rows);
        }
        out
    }
}

/// Import `PO_V1` and do to it everything a translator does.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::new(dir.path().join("housecat.db")).unwrap();
    let project = Project::new(
        "reconciliation".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        dir.path().to_path_buf(),
    );
    let projects = ProjectRepository::new(&db);
    projects.create_project(&project).unwrap();

    let source_path = dir.path().join("strings.po");
    std::fs::write(&source_path, PO_V1).unwrap();
    let parsed = parse_file_by_format(&source_path, FileFormat::Po).unwrap();

    let file = ProjectFile {
        id: Uuid::new_v4(),
        project_id: project.id,
        filename: "strings.po".into(),
        format: FileFormat::Po,
        relative_path: "strings.po".into(),
        imported_at: chrono::Utc::now(),
        modified_at: chrono::Utc::now(),
        stats: FileStats::default(),
        metadata: parsed.metadata.properties.clone(),
    };
    projects.add_file(&file).unwrap();
    let rows: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            crate::parser::parsed_segment_to_model(file.id, project.id, index as u32, segment)
        })
        .collect();
    let segments = SegmentRepository::new(&db);
    segments.bulk_insert_segments(&rows).unwrap();

    let character_id = Uuid::new_v4();
    let phase_id = Uuid::new_v4();
    {
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO characters(id, key, name) VALUES (?1, 'series/miyako', 'Miyako')",
            [character_id.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO character_phases(id, character_id, key, phase_index, name)
             VALUES (?1, ?2, 'p1', 0, 'Phase one')",
            [phase_id.to_string(), character_id.to_string()],
        )
        .unwrap();
    }

    let find = |key: &str| -> Segment {
        segments
            .list_segments_by_file(&file.id)
            .unwrap()
            .into_iter()
            .find(|segment| segment.metadata.original_id.as_deref() == Some(key))
            .unwrap()
    };

    // key.a — present-nonempty, approved, annotated, attributed, with history.
    let a = find("key.a");
    segments
        .update_segment_target_state(
            &a.id,
            &TargetState::present("アルファ".into()),
            SegmentStatus::Approved,
        )
        .unwrap();
    segments
        .add_segment_note(
            &a.id,
            &SegmentNote::new("client prefers katakana".into(), NoteType::Instruction),
        )
        .unwrap();
    segments
        .set_speaker(&a.id, Some(&character_id), Some(AttributionSource::Manual))
        .unwrap();
    segments
        .set_phase(&a.id, Some(&phase_id), Some(PhaseSource::Manual))
        .unwrap();
    {
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO segment_revisions
             (id, segment_id, version, target_text, target_present, source_type, created_by)
             VALUES (?1, ?2, 1, 'アルファ', 1, 'human', 'test:fixture')",
            [Uuid::new_v4().to_string(), a.id.to_string()],
        )
        .unwrap();
        conn.execute(
            "UPDATE segments SET edit_revision = 3 WHERE id = ?1",
            [a.id.to_string()],
        )
        .unwrap();
    }

    // key.b — a deliberate empty translation, locked. Its source changes.
    let b = find("key.b");
    segments
        .update_segment_target_state(
            &b.id,
            &TargetState::present(String::new()),
            SegmentStatus::Translated,
        )
        .unwrap();
    segments.set_segment_locked(&b.id, true).unwrap();

    // key.d — translated, and removed from version 2.
    let d = find("key.d");
    segments
        .update_segment_target_state(
            &d.id,
            &TargetState::present("デルタ".into()),
            SegmentStatus::Reviewed,
        )
        .unwrap();
    {
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO segment_revisions
             (id, segment_id, version, target_text, target_present, source_type, created_by)
             VALUES (?1, ?2, 1, 'デルタ', 1, 'human', 'test:fixture')",
            [Uuid::new_v4().to_string(), d.id.to_string()],
        )
        .unwrap();
    }

    let mut before = HashMap::new();
    for key in ["key.a", "key.b", "key.c", "key.d"] {
        before.insert(key.to_string(), find(key));
    }

    Fixture {
        _dir: dir,
        db,
        project_id: project.id,
        file_id: file.id,
        source_path,
        character_id,
        phase_id,
        before,
    }
}

/// The inverted witness. Everything the defect destroyed now survives.
#[test]
fn an_unchanged_unit_keeps_its_identity_presence_status_notes_lock_and_voice() {
    let fixture = fixture();
    fixture.publish(PO_V2);
    let receipt = reconcile_file(&fixture.db, &fixture.request()).unwrap();

    assert_eq!(receipt.segment_count, 4);
    assert_eq!(receipt.preserved, 2, "key.a and key.c came through unchanged");
    assert_eq!(receipt.changed_source, 1, "key.b's source moved");
    assert_eq!(receipt.added, 1, "key.e is new");
    assert_eq!(receipt.removed_retained, 1, "key.d carried work");
    assert_eq!(receipt.removed_empty, 0);

    // key.a: the same row, everything intact, moved to its new position.
    let before = &fixture.before["key.a"];
    let after = fixture.by_key("key.a").unwrap();
    assert_eq!(after.id, before.id, "the segment id survives");
    assert_eq!(after.target, "アルファ");
    assert!(after.target_present, "the presence pair survives exactly");
    assert_eq!(after.status, SegmentStatus::Approved);
    assert_eq!(after.notes.len(), 1);
    assert_eq!(after.notes[0].content, "client prefers katakana");
    assert_eq!(after.speaker_id, Some(fixture.character_id));
    assert_eq!(after.speaker_source, Some(AttributionSource::Manual));
    assert_eq!(after.phase_id, Some(fixture.phase_id));
    assert_eq!(after.phase_source, Some(PhaseSource::Manual));
    assert_eq!(after.revision, before.revision, "an unchanged unit is not a new revision");
    assert_eq!(after.index, 2, "the reordered file put key.a third");

    // Its version history is untouched: the row was updated, not replaced.
    assert_eq!(
        fixture.count(
            "SELECT COUNT(*) FROM segment_revisions WHERE segment_id = ?",
            &before.id.to_string()
        ),
        1,
        "no segment_revisions row is destroyed for a segment that survives"
    );

    // key.c: never translated, and still absent and still itself.
    let c_before = &fixture.before["key.c"];
    let c = fixture.by_key("key.c").unwrap();
    assert_eq!(c.id, c_before.id);
    assert_eq!((c.target.as_str(), c.target_present), ("", false));
    assert_eq!(c.index, 0);
}

/// A pure reorder preserves every translation — matched by identity, not by
/// position.
#[test]
fn a_reordered_source_preserves_every_translation() {
    let fixture = fixture();
    let before: HashMap<Uuid, (String, bool, SegmentStatus)> = fixture
        .segments()
        .into_iter()
        .map(|segment| {
            (
                segment.id,
                (segment.target.clone(), segment.target_present, segment.status),
            )
        })
        .collect();

    fixture.publish(PO_REORDERED);
    let receipt = reconcile_file(&fixture.db, &fixture.request()).unwrap();
    assert_eq!(receipt.preserved, 4);
    assert_eq!(receipt.changed_source, 0);
    assert_eq!(receipt.added, 0);
    assert_eq!(receipt.removed_retained + receipt.removed_empty, 0);
    assert!(
        receipt
            .matches
            .iter()
            .all(|(_, how)| *how == MatchedBy::ExternalId),
        "a keyed PO matches by its msgctxt, not by where the unit sits"
    );

    for segment in fixture.segments() {
        let (target, present, status) = &before[&segment.id];
        assert_eq!(&segment.target, target);
        assert_eq!(segment.target_present, *present);
        assert_eq!(&segment.status, status);
    }
    // The new order is the file's order.
    let order: Vec<String> = fixture
        .segments()
        .into_iter()
        .map(|segment| segment.metadata.original_id.unwrap_or_default())
        .collect();
    assert_eq!(order, ["key.d", "key.c", "key.b", "key.a"]);
}

/// A unit whose source changed keeps its target and is flagged for review.
#[test]
fn a_changed_source_keeps_its_translation_and_is_flagged() {
    let fixture = fixture();
    fixture.publish(PO_V2);
    reconcile_file(&fixture.db, &fixture.request()).unwrap();

    let before = &fixture.before["key.b"];
    let after = fixture.by_key("key.b").unwrap();
    assert_eq!(after.id, before.id, "identity survives a changed source");
    assert_eq!(after.source, "Bravo, revised", "the new source is stored");
    assert_eq!(after.target, "", "the target is kept, byte for byte");
    assert!(
        after.target_present,
        "a present-empty target is a translation; it is not silently dropped"
    );
    assert_eq!(
        after.status,
        CHANGED_SOURCE_STATUS,
        "and it is never silently treated as still-current"
    );
    assert!(after.locked, "the lock is not the source's to remove");
    assert!(
        after
            .notes
            .iter()
            .any(|note| note.content.contains("previously: Bravo")),
        "the note records the source the target was written against: {:?}",
        after.notes
    );
    assert_eq!(
        after.revision,
        before.revision + 1,
        "a client's stale read of this row must not win"
    );
}

/// A removed unit that carried work is recoverable; a removed empty unit may
/// go.
#[test]
fn a_removed_unit_that_carried_work_is_retained_in_the_ledger() {
    let fixture = fixture();
    let d = fixture.before["key.d"].clone();
    fixture.publish(PO_V2);
    let receipt = reconcile_file(&fixture.db, &fixture.request()).unwrap();

    assert!(fixture.by_key("key.d").is_none(), "the unit left the source");
    let retained = retained_removals(&fixture.db, receipt.operation_id).unwrap();
    assert_eq!(retained.len(), 1);
    let record = &retained[0];
    assert_eq!(record.segment_id, d.id);
    assert_eq!(record.source, "Delta");
    assert_eq!(record.target, "デルタ");
    assert!(record.target_present);
    assert_eq!(record.status, SegmentStatus::Reviewed);
    assert_eq!(record.metadata.original_id.as_deref(), Some("key.d"));
    assert_eq!(
        record.revisions.len(),
        1,
        "the version history the cascade would have destroyed is retained with it"
    );
    assert_eq!(record.revisions[0].target_text, "デルタ");

    // The retained record outlives the segment row precisely because
    // operation_changes has no foreign key to segments.
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM segments WHERE id = ?", &d.id.to_string()),
        0
    );
}

/// An empty unit that leaves the source is simply removed, and is not counted
/// as retained work.
#[test]
fn a_removed_unit_that_carried_nothing_is_removed_outright() {
    let fixture = fixture();
    // key.c is the never-translated one; drop it and nothing else.
    fixture.publish(
        "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo\"\nmsgstr \"\"\n\n\
msgctxt \"key.d\"\nmsgid \"Delta\"\nmsgstr \"\"\n",
    );
    let receipt = reconcile_file(&fixture.db, &fixture.request()).unwrap();
    assert_eq!(receipt.removed_empty, 1);
    assert_eq!(receipt.removed_retained, 0);
    assert!(fixture.by_key("key.c").is_none());
}

/// An added unit appears with an absent target.
#[test]
fn an_added_unit_appears_with_an_absent_target() {
    let fixture = fixture();
    fixture.publish(PO_V2);
    reconcile_file(&fixture.db, &fixture.request()).unwrap();

    let e = fixture.by_key("key.e").unwrap();
    assert_eq!(e.source, "Echo");
    assert_eq!((e.target.as_str(), e.target_present), ("", false));
    assert_eq!(e.status, SegmentStatus::Draft);
    assert_eq!(e.index, 3);
    assert_eq!(e.file_id, fixture.file_id);
    assert_eq!(e.project_id, fixture.project_id);
}

/// Exactly one ledger operation, with one change row per affected segment.
#[test]
fn reimport_writes_exactly_one_ledger_operation_with_one_row_per_affected_segment() {
    let fixture = fixture();
    fixture.publish(PO_V2);
    let receipt = reconcile_file(&fixture.db, &fixture.request()).unwrap();

    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM operations WHERE kind = ?", RECONCILE_OPERATION_KIND),
        1
    );
    let operation = receipt.operation_id.0.to_string();
    let changes = fixture.count(
        "SELECT COUNT(*) FROM operation_changes WHERE operation_id = ?",
        &operation,
    );
    // key.a moved index, key.b changed source, key.d was removed, key.e added.
    // key.c also moved index, so five segments were affected in all.
    assert_eq!(changes, 5, "one row per affected segment");
    // Ordinals are contiguous from zero: the archive gate requires it.
    let ordinals: i64 = fixture.count(
        "SELECT COUNT(DISTINCT ordinal) FROM operation_changes WHERE operation_id = ?",
        &operation,
    );
    assert_eq!(ordinals, changes);
    let max: i64 = fixture.count(
        "SELECT MAX(ordinal) FROM operation_changes WHERE operation_id = ?",
        &operation,
    );
    assert_eq!(max, changes - 1);
    // And the operation carries its provenance decision, as every operation
    // must.
    assert_eq!(
        fixture.count(
            "SELECT COUNT(*) FROM operation_project_provenance WHERE operation_id = ?",
            &operation
        ),
        1
    );
}

/// A failure injected mid-reconciliation leaves the project byte-identical.
#[test]
fn a_failure_mid_reconciliation_leaves_the_project_exactly_as_it_was() {
    let fixture = fixture();
    fixture.publish(PO_V2);
    let before = fixture.dump();

    let error = reconcile_file_with_failpoint(
        &fixture.db,
        &fixture.request(),
        Some(&|| Err(ReconcileError::SourceUnavailable(PathBuf::from("injected")))),
        crate::db::Commit::Write,
    )
    .unwrap_err();
    assert_eq!(error.code(), "source_unavailable");

    assert_eq!(fixture.dump(), before, "not one row moved");
}

/// Replaying an operation id returns the stored receipt instead of
/// reconciling a second time.
#[test]
fn replaying_an_operation_id_does_not_reconcile_twice() {
    let fixture = fixture();
    fixture.publish(PO_V2);
    let request = fixture.request();
    let first = reconcile_file(&fixture.db, &request).unwrap();
    let after_first = fixture.dump();
    let second = reconcile_file(&fixture.db, &request).unwrap();
    assert_eq!(first, second);
    assert_eq!(fixture.dump(), after_first);

    // The same id against a different source is a reuse, not a silent second
    // reconciliation.
    fixture.publish(PO_REORDERED);
    let error = reconcile_file(&fixture.db, &request).unwrap_err();
    assert_eq!(error.code(), "operation_id_reused");
}

/// A source that is not on disk is refused, and the stored segments — which
/// are then the only copy — are left alone.
#[test]
fn a_missing_source_is_refused_without_touching_a_row() {
    let fixture = fixture();
    let before = fixture.dump();
    std::fs::remove_file(&fixture.source_path).unwrap();
    let error = reconcile_file(&fixture.db, &fixture.request()).unwrap_err();
    assert_eq!(error.code(), "source_unavailable");
    assert_eq!(fixture.dump(), before);
}

/// A format whose id is a position, not a name, falls through to source text
/// and then to position — and a reordered subtitle track still keeps its
/// translations, because the source text is the identity.
#[test]
fn a_format_without_a_stable_id_matches_on_source_text() {
    assert!(external_id_is_stable(FileFormat::Po));
    assert!(external_id_is_stable(FileFormat::Xliff));
    assert!(external_id_is_stable(FileFormat::Json));
    assert!(!external_id_is_stable(FileFormat::Srt));
    assert!(!external_id_is_stable(FileFormat::Vtt));
    assert!(!external_id_is_stable(FileFormat::Yaml));
    assert!(!external_id_is_stable(FileFormat::Markdown));
    assert!(!external_id_is_stable(FileFormat::Xlsx));
    assert!(!external_id_is_stable(FileFormat::Docx));

    let dir = tempfile::tempdir().unwrap();
    let db = Database::new(dir.path().join("housecat.db")).unwrap();
    let project = Project::new(
        "captions".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        dir.path().to_path_buf(),
    );
    let projects = ProjectRepository::new(&db);
    projects.create_project(&project).unwrap();
    let path = dir.path().join("captions.srt");
    std::fs::write(
        &path,
        "1\n00:00:01,000 --> 00:00:02,000\nHello\n\n2\n00:00:03,000 --> 00:00:04,000\nGoodbye\n\n",
    )
    .unwrap();
    let parsed = parse_file_by_format(&path, FileFormat::Srt).unwrap();
    let file = ProjectFile {
        id: Uuid::new_v4(),
        project_id: project.id,
        filename: "captions.srt".into(),
        format: FileFormat::Srt,
        relative_path: "captions.srt".into(),
        imported_at: chrono::Utc::now(),
        modified_at: chrono::Utc::now(),
        stats: FileStats::default(),
        metadata: parsed.metadata.properties.clone(),
    };
    projects.add_file(&file).unwrap();
    let rows: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            crate::parser::parsed_segment_to_model(file.id, project.id, index as u32, segment)
        })
        .collect();
    let segments = SegmentRepository::new(&db);
    segments.bulk_insert_segments(&rows).unwrap();
    let hello = rows[0].id;
    segments
        .update_segment_target_state(
            &hello,
            &TargetState::present("こんにちは".into()),
            SegmentStatus::Translated,
        )
        .unwrap();

    // Swap the two cues. The cue numbers renumber, so the id is useless; the
    // source text is what carries the translation across.
    std::fs::write(
        &path,
        "1\n00:00:01,000 --> 00:00:02,000\nGoodbye\n\n2\n00:00:03,000 --> 00:00:04,000\nHello\n\n",
    )
    .unwrap();
    let receipt = reconcile_file(
        &db,
        &ReconcileRequest {
            file_id: file.id,
            actor_id: ActorId("test:reconcile".into()),
            operation_id: OperationId(Uuid::new_v4()),
        },
    )
    .unwrap();
    assert_eq!(receipt.preserved, 2);
    assert!(receipt
        .matches
        .iter()
        .all(|(_, how)| *how == MatchedBy::SourceText));
    let moved = segments.get_segment(&hello).unwrap().unwrap();
    assert_eq!(moved.source, "Hello");
    assert_eq!(moved.target, "こんにちは");
    assert_eq!(moved.index, 1, "the translation followed its source text");
}

// ---------------------------------------------------------------------------
// Restoring what a reconciliation set aside
// ---------------------------------------------------------------------------

/// A segment as the translator knows it: everything except where it sits in
/// the file and the row's own timestamps.
fn translator_view(segment: &Segment) -> serde_json::Value {
    let mut value = serde_json::to_value(segment).unwrap();
    let object = value.as_object_mut().unwrap();
    for key in ["index", "segment_number", "created_at", "modified_at"] {
        object.remove(key);
    }
    value
}

fn revision_rows(fixture: &Fixture, segment_id: Uuid) -> Vec<String> {
    let conn = fixture.db.get().unwrap();
    let mut stmt = conn
        .prepare("SELECT * FROM segment_revisions WHERE segment_id = ? ORDER BY version, id")
        .unwrap();
    let columns = stmt.column_count();
    stmt.query_map([segment_id.to_string()], |row| {
        let mut cells = Vec::new();
        for index in 0..columns {
            cells.push(format!("{:?}", row.get::<_, rusqlite::types::Value>(index)?));
        }
        Ok(cells.join("|"))
    })
    .unwrap()
    .collect::<Result<Vec<_>, _>>()
    .unwrap()
}

fn restorer() -> ActorId {
    ActorId("test:restore".into())
}

#[test]
fn a_worked_segment_removed_by_reimport_is_restored_byte_for_byte() {
    let fixture = fixture();
    let d = fixture.before["key.d"].clone();
    let revisions_before = revision_rows(&fixture, d.id);
    assert!(!revisions_before.is_empty());

    fixture.publish(PO_V2);
    let receipt = reconcile_file(&fixture.db, &fixture.request()).unwrap();
    assert_eq!(receipt.removed_retained, 1);
    assert!(fixture.by_key("key.d").is_none());
    assert!(revision_rows(&fixture, d.id).is_empty(), "the cascade took the history");

    // The translator can see what was set aside, and by which reimport.
    let set_aside = set_aside_segments(&fixture.db, fixture.file_id).unwrap();
    assert_eq!(set_aside.len(), 1);
    assert_eq!(set_aside[0].segment.segment_id, d.id);
    assert_eq!(set_aside[0].removed_by, receipt.operation_id);

    let count_before = fixture.segments().len();
    let restored =
        restore_removed_segments(&fixture.db, fixture.file_id, None, &restorer()).unwrap();
    assert!(restored.changed);
    assert_eq!(restored.restored, vec![d.id]);

    let back = fixture.by_key("key.d").expect("the segment is in the file again");
    assert_eq!(back.id, d.id, "the same segment, not a copy");
    assert_eq!(back.target.as_bytes(), d.target.as_bytes());
    assert_eq!(translator_view(&back), translator_view(&d));
    assert_eq!(revision_rows(&fixture, d.id), revisions_before);
    // Appended: its place in the source no longer exists.
    let segments = fixture.segments();
    assert_eq!(segments.len(), count_before + 1);
    assert_eq!(segments.last().unwrap().id, d.id);
    // Nothing is left to restore, and the file's counts follow.
    assert!(set_aside_segments(&fixture.db, fixture.file_id).unwrap().is_empty());
    let file = ProjectRepository::new(&fixture.db).get_file(&fixture.file_id).unwrap().unwrap();
    assert_eq!(file.stats.total_segments as usize, segments.len());
    // One ledger operation records the restore.
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM operations WHERE kind = ?", RESTORE_OPERATION_KIND),
        1
    );
}

#[test]
fn restoring_twice_changes_nothing_the_second_time() {
    let fixture = fixture();
    let d = fixture.before["key.d"].clone();
    fixture.publish(PO_V2);
    reconcile_file(&fixture.db, &fixture.request()).unwrap();
    restore_removed_segments(&fixture.db, fixture.file_id, Some(&[d.id]), &restorer()).unwrap();

    let before = fixture.dump();
    let again =
        restore_removed_segments(&fixture.db, fixture.file_id, Some(&[d.id]), &restorer()).unwrap();
    assert!(!again.changed);
    assert!(again.restored.is_empty());
    assert_eq!(again.already_present, vec![d.id]);
    assert_eq!(fixture.dump(), before, "a repeated restore writes nothing");

    let everything =
        restore_removed_segments(&fixture.db, fixture.file_id, None, &restorer()).unwrap();
    assert!(!everything.changed);
    assert_eq!(fixture.dump(), before);
}

#[test]
fn restoring_a_segment_that_was_never_set_aside_is_refused_and_writes_nothing() {
    let fixture = fixture();
    fixture.publish(PO_V2);
    reconcile_file(&fixture.db, &fixture.request()).unwrap();
    let before = fixture.dump();

    let stranger = Uuid::new_v4();
    let error = restore_removed_segments(
        &fixture.db,
        fixture.file_id,
        Some(&[fixture.before["key.d"].id, stranger]),
        &restorer(),
    )
    .unwrap_err();
    assert_eq!(error.code(), "not_set_aside");
    assert!(error.to_string().contains("file set-aside"), "{error}");
    assert_eq!(fixture.dump(), before, "a refused restore is all or nothing");
}

#[test]
fn a_restored_segment_set_aside_again_can_be_restored_again() {
    let fixture = fixture();
    let d = fixture.before["key.d"].clone();
    fixture.publish(PO_V2);
    reconcile_file(&fixture.db, &fixture.request()).unwrap();
    restore_removed_segments(&fixture.db, fixture.file_id, None, &restorer()).unwrap();

    // The source still lacks it, so the next reimport sets it aside again.
    let second = reconcile_file(&fixture.db, &fixture.request()).unwrap();
    assert_eq!(second.removed_retained, 1);
    let set_aside = set_aside_segments(&fixture.db, fixture.file_id).unwrap();
    assert_eq!(set_aside.len(), 1, "one entry, the newest record");
    assert_eq!(set_aside[0].removed_by, second.operation_id);

    restore_removed_segments(&fixture.db, fixture.file_id, None, &restorer()).unwrap();
    let back = fixture.by_key("key.d").unwrap();
    assert_eq!(translator_view(&back), translator_view(&d));
}
