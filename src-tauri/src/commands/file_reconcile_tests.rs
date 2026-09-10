//! Packet L02-11, item 1: **the defect witness** — now item 3's proof.
//!
//! These tests were committed asserting *the defect*: that reimporting a
//! source file destroyed every translation in it. Item 3 inverted them. The
//! fixture below has not changed by a byte since the witness commit; only the
//! assertions have, which is the whole proof of the fix.
//!
//! The fixture is the plan's own acceptance case (`C3-requirements.md`,
//! `crowdin-scenario-1-1`): a keyed PO file whose units are translated and
//! approved, annotated, locked and attributed, then reimported from a source
//! that has been **reordered**, has one **changed** unit, one **removed**
//! unit and one **added** unit.
//!
//! Do not "fix" a failing assertion here by relaxing it. A failure means the
//! behaviour moved; the witness is the record of what it moved from.

use std::path::PathBuf;

use crate::db::{ProjectRepository, SegmentRepository};
use crate::models::{
    AttributionSource, LanguageCode, NoteType, PhaseSource, Project, Segment, SegmentNote,
    SegmentStatus, TargetState,
};
use uuid::Uuid;

use super::{import_file_inner, reimport_file_inner};

/// Version 1 of the source: four keyed units, in order a, b, c, d.
const PO_V1: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo\"\nmsgstr \"\"\n\n\
msgctxt \"key.c\"\nmsgid \"Charlie\"\nmsgstr \"\"\n\n\
msgctxt \"key.d\"\nmsgid \"Delta\"\nmsgstr \"\"\n";

/// Version 2: **reordered** (c, b, a), `key.b`'s source **changed**,
/// `key.d` **removed**, `key.e` **added**.
const PO_V2: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
msgctxt \"key.c\"\nmsgid \"Charlie\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo, revised\"\nmsgstr \"\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n\n\
msgctxt \"key.e\"\nmsgid \"Echo\"\nmsgstr \"\"\n";

/// Everything the translator did to the imported file, keyed by msgctxt so
/// the assertions can name a unit rather than an index.
#[allow(dead_code)] // fields are claimed by the inverted tests in item 3
pub(crate) struct Worked {
    pub(crate) dir: tempfile::TempDir,
    pub(crate) db: housecat_core::Database,
    pub(crate) project_id: Uuid,
    pub(crate) file_id: Uuid,
    pub(crate) source_path: PathBuf,
    pub(crate) character_id: Uuid,
    pub(crate) phase_id: Uuid,
    /// Segment ids as they stood before the reimport, by key.
    pub(crate) before: std::collections::HashMap<String, Segment>,
}

/// The segment carrying `key`, read fresh from the database.
pub(crate) fn segment_by_key(db: &housecat_core::Database, file_id: &Uuid, key: &str) -> Option<Segment> {
    SegmentRepository::new(db)
        .list_segments_by_file(file_id)
        .unwrap()
        .into_iter()
        .find(|segment| segment.metadata.original_id.as_deref() == Some(key))
}

/// Count rows matching a single-parameter query.
pub(crate) fn count(db: &housecat_core::Database, sql: &str, param: &str) -> i64 {
    db.get()
        .unwrap()
        .query_row(sql, [param], |row| row.get(0))
        .unwrap()
}

/// Import `PO_V1`, then do to it everything a translator does: translate
/// across all three presence populations, approve, annotate, lock, attribute
/// a speaker and a phase, and accumulate a revision history.
pub(crate) fn worked_project() -> Worked {
    let dir = tempfile::tempdir().unwrap();
    // A file-backed database, not `in_memory()`: the in-memory pool is
    // `max_size(1)`, which the import path cannot survive.
    let db = housecat_core::Database::new(dir.path().join("housecat.db")).unwrap();
    let project = Project::new(
        "reconciliation".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        dir.path().to_path_buf(),
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();

    // The file lives inside the project directory, so its relative path is
    // stable and reimport reads the very bytes we rewrite below.
    let source_path = dir.path().join("strings.po");
    std::fs::write(&source_path, PO_V1).unwrap();
    let imported = import_file_inner(
        &db,
        &project.id.to_string(),
        &source_path.to_string_lossy(),
    )
    .unwrap();
    let file_id = Uuid::parse_str(&imported.file_id).unwrap();
    assert_eq!(imported.segment_count, 4);

    // A character and a narrative phase to attribute a segment to.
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

    let segments = SegmentRepository::new(&db);
    let key = |k: &str| segment_by_key(&db, &file_id, k).unwrap();

    // key.a — present, nonempty, approved, annotated, attributed, with a
    // revision history behind it.
    let a = key("key.a");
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
             VALUES (?1, ?2, 1, 'アルファ', 1, 'human', 'test:witness')",
            [Uuid::new_v4().to_string(), a.id.to_string()],
        )
        .unwrap();
    }

    // key.b — a deliberate empty translation: present, empty, and locked.
    // Its source is what changes in version 2.
    let b = key("key.b");
    segments
        .update_segment_target_state(
            &b.id,
            &TargetState::present(String::new()),
            SegmentStatus::Translated,
        )
        .unwrap();
    segments.set_segment_locked(&b.id, true).unwrap();

    // key.c — absent target, never touched. It must stay absent, and stay.
    let c = key("key.c");

    // key.d — translated, and removed from version 2 of the source. This is
    // the unit whose recoverability item 5 is about.
    let d = key("key.d");
    segments
        .update_segment_target_state(
            &d.id,
            &TargetState::present("デルタ".into()),
            SegmentStatus::Reviewed,
        )
        .unwrap();

    let mut before = std::collections::HashMap::new();
    for k in ["key.a", "key.b", "key.c", "key.d"] {
        before.insert(k.to_string(), key(k));
    }
    let _ = (a, b, c, d);

    Worked {
        dir,
        db,
        project_id: project.id,
        file_id,
        source_path,
        character_id,
        phase_id,
        before,
    }
}

/// Replace the source on disk with version 2 — reordered, one changed
/// source, one removal, one addition.
pub(crate) fn publish_updated_source(worked: &Worked) {
    std::fs::write(&worked.source_path, PO_V2).unwrap();
}

/// **THE WITNESS, INVERTED** (packet L02-11, item 3).
///
/// This test was committed asserting that reimport destroyed all of this. The
/// fixture has not changed by a byte; only the assertions have. That is the
/// whole proof of the fix.
#[test]
fn reimport_preserves_every_translation_in_the_file() {
    let worked = worked_project();
    publish_updated_source(&worked);

    let result = reimport_file_inner(&worked.db, &worked.file_id.to_string()).unwrap();
    assert_eq!(result.segment_count, 4, "version 2 has four units");

    // 1. Every unit the new source still carries is the *same row*.
    let after_ids: std::collections::HashSet<Uuid> = SegmentRepository::new(&worked.db)
        .list_segments_by_file(&worked.file_id)
        .unwrap()
        .into_iter()
        .map(|segment| segment.id)
        .collect();
    for key in ["key.a", "key.b", "key.c"] {
        assert!(
            after_ids.contains(&worked.before[key].id),
            "{key}: the segment id survives reimport"
        );
    }

    // 2. An unchanged, reordered unit keeps its target and presence pair, its
    //    approved status, its note, its speaker and its phase.
    let a = segment_by_key(&worked.db, &worked.file_id, "key.a").unwrap();
    assert_eq!(a.id, worked.before["key.a"].id);
    assert_eq!(a.target, "アルファ");
    assert!(a.target_present, "the presence pair survives exactly");
    assert_eq!(a.status, SegmentStatus::Approved);
    assert_eq!(a.notes.len(), 1);
    assert_eq!(a.notes[0].content, "client prefers katakana");
    assert_eq!(a.speaker_id, Some(worked.character_id));
    assert_eq!(a.phase_id, Some(worked.phase_id));
    assert_eq!(a.index, 2, "and it followed its key to the new position");

    // 3. A present-empty target — a deliberate empty translation — survives a
    //    changed source, keeps its lock, and is flagged rather than trusted.
    let b = segment_by_key(&worked.db, &worked.file_id, "key.b").unwrap();
    assert_eq!(b.id, worked.before["key.b"].id);
    assert_eq!(b.source, "Bravo, revised");
    assert_eq!(b.target, "");
    assert!(b.target_present, "the deliberate empty target survives");
    assert!(b.locked, "the lock survives");
    assert_eq!(
        b.status,
        housecat_core::services::reconcile::CHANGED_SOURCE_STATUS,
        "a changed source is never treated as still-current"
    );

    // 4. The removed unit's row is gone, and its translation is retained in
    //    the ledger, which has no foreign key to segments.
    assert!(
        segment_by_key(&worked.db, &worked.file_id, "key.d").is_none(),
        "key.d left the source"
    );
    let d_before = &worked.before["key.d"];
    assert_eq!(
        count(
            &worked.db,
            "SELECT COUNT(*) FROM operation_changes WHERE after_json IS NULL AND entity_id = ?",
            &d_before.id.to_string(),
        ),
        1,
        "key.d is retained in the ledger: there is a copy"
    );

    // 5. A surviving segment keeps its version history: the row was updated
    //    in place, so the ON DELETE CASCADE never fired.
    assert_eq!(
        count(
            &worked.db,
            "SELECT COUNT(*) FROM segment_revisions WHERE segment_id = ?",
            &worked.before["key.a"].id.to_string(),
        ),
        1,
        "no segment_revisions row is destroyed for a segment that survives"
    );

    // 6. Exactly one ledger operation, so the reconciliation is visible to
    //    recovery and a later slice can reverse it.
    assert_eq!(
        count(
            &worked.db,
            "SELECT COUNT(*) FROM operations WHERE kind = ?",
            "reconcile_file",
        ),
        1,
        "reimport writes exactly one ledger operation"
    );
}

/// **THE SECOND WITNESS, INVERTED** (item 6). A reimport that cannot proceed
/// leaves the project exactly as it was, rather than a file with zero
/// segments. The mid-transaction failpoint case lives in the service's own
/// tests, where the seam is; this is the adapter's half of it.
#[test]
fn a_refused_reimport_leaves_the_project_exactly_as_it_was() {
    let worked = worked_project();
    std::fs::remove_file(&worked.source_path).unwrap();

    let error = reimport_file_inner(&worked.db, &worked.file_id.to_string()).unwrap_err();
    assert!(error.starts_with("source_unavailable: "), "{error}");

    assert_eq!(
        count(
            &worked.db,
            "SELECT COUNT(*) FROM segments WHERE file_id = ?",
            &worked.file_id.to_string(),
        ),
        4,
        "the file still has every segment it had"
    );
    let a = segment_by_key(&worked.db, &worked.file_id, "key.a").unwrap();
    assert_eq!(a.id, worked.before["key.a"].id);
    assert!(a.target_present);
    assert_eq!(
        count(
            &worked.db,
            "SELECT COUNT(*) FROM operations WHERE kind = ?",
            "reconcile_file",
        ),
        0,
        "and nothing was journalled"
    );
}
