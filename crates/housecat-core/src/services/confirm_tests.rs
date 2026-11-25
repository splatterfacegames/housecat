//! Tests for `services::confirm`.
//!
//! Every assertion about what was learned reads a `SELECT *` dump of
//! `translation_units` and the segment row back through the same connection
//! after the service returns — never the receipt alone. The receipt is what a
//! UI is told; the rows are what happened.

use std::collections::HashMap;

use rusqlite::Connection;
use uuid::Uuid;

use super::*;
use crate::db::test_support::{insert_test_file, insert_test_project};
use crate::db::{CharacterRepository, ProjectRepository, TmRepository};
use crate::models::{
    Character, CharacterPhase, LanguageCode, Segment, SegmentStatus, TmType, TranslationMemory,
};

type Row = HashMap<String, String>;

struct Fixture {
    db: Database,
    project_id: Uuid,
    file_id: Uuid,
}

fn fixture() -> Fixture {
    let db = Database::in_memory().unwrap();
    let project_id = insert_test_project(&db);
    let file_id = insert_test_file(&db, &project_id);
    Fixture {
        db,
        project_id,
        file_id,
    }
}

/// A memory of the given type, optionally linked at the given priority and
/// read-only flag.
fn memory(
    fx: &Fixture,
    name: &str,
    tm_type: TmType,
    link: Option<(i32, bool)>,
) -> TranslationMemory {
    let mut tm = TranslationMemory::new_master(
        name.to_string(),
        LanguageCode::new_unchecked("ja-JP"),
        LanguageCode::new_unchecked("en-US"),
    );
    tm.tm_type = tm_type;
    TmRepository::new(&fx.db).create_tm(&tm).unwrap();
    if let Some((priority, read_only)) = link {
        ProjectRepository::new(&fx.db)
            .link_tm(&fx.project_id, &tm.id, priority, read_only)
            .unwrap();
    }
    tm
}

/// Insert a segment carrying an explicit presence pair.
fn segment(fx: &Fixture, idx: u32, source: &str, target: &str, present: bool) -> Segment {
    let mut segment = Segment::new(fx.file_id, fx.project_id, idx, source.to_string());
    segment.target = target.to_string();
    segment.target_present = present;
    segment.status = if present {
        SegmentStatus::Translated
    } else {
        SegmentStatus::Draft
    };
    crate::db::SegmentRepository::new(&fx.db)
        .bulk_insert_segments(std::slice::from_ref(&segment))
        .unwrap();
    segment
}

fn request(segment_id: Uuid) -> ConfirmRequest {
    ConfirmRequest {
        target: None,
        segment_id,
        actor_id: ActorId("test:reviewer".to_string()),
        operation_id: OperationId(Uuid::new_v4()),
        expected_revision: None,
        policy: None,
    }
}

fn dump_units(conn: &Connection) -> Vec<Row> {
    let mut stmt = conn
        .prepare("SELECT * FROM translation_units ORDER BY created_at, id")
        .unwrap();
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    stmt.query_map([], |row| {
        let mut out = Row::new();
        for (i, name) in names.iter().enumerate() {
            let value = match row.get_ref(i)? {
                rusqlite::types::ValueRef::Null => "NULL".to_string(),
                rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                rusqlite::types::ValueRef::Real(v) => v.to_string(),
                rusqlite::types::ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
                rusqlite::types::ValueRef::Blob(b) => format!("<blob {}>", b.len()),
            };
            out.insert(name.clone(), value);
        }
        Ok(out)
    })
    .unwrap()
    .collect::<Result<Vec<_>, _>>()
    .unwrap()
}

fn units(fx: &Fixture) -> Vec<Row> {
    let conn = fx.db.get().unwrap();
    dump_units(&conn)
}

/// `(status, edit_revision)` straight off the row.
fn segment_state(fx: &Fixture, segment_id: &Uuid) -> (String, i64) {
    let conn = fx.db.get().unwrap();
    conn.query_row(
        "SELECT status, edit_revision FROM segments WHERE id = ?",
        [segment_id.to_string()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .unwrap()
}

fn provenance(row: &Row) -> HashMap<String, String> {
    let metadata: crate::models::TuMetadata = serde_json::from_str(&row["metadata"]).unwrap();
    metadata.properties
}

// =========================================================
// Item 2: the write policy is resolved, not assumed
// =========================================================

fn link(tm_id: Uuid, priority: i32, read_only: bool, tm_type: TmType) -> ProjectTmLink {
    ProjectTmLink {
        tm_id,
        priority,
        read_only,
        tm_type,
    }
}

#[test]
fn no_links_at_all_is_no_destination_and_says_so() {
    let (policy, reason) = resolve_policy(&[]);
    assert_eq!(policy, ConfirmTmPolicy::None);
    assert_eq!(reason, Some(NotLearned::NoEligibleProjectTm));
}

#[test]
fn a_master_or_reference_link_is_not_a_destination() {
    let master = link(Uuid::new_v4(), 0, false, TmType::Master);
    let reference = link(Uuid::new_v4(), 1, false, TmType::Reference);
    let (policy, reason) = resolve_policy(&[master, reference]);
    assert_eq!(policy, ConfirmTmPolicy::None);
    assert_eq!(reason, Some(NotLearned::NoEligibleProjectTm));
}

#[test]
fn a_read_only_project_link_is_not_a_destination() {
    let read_only = link(Uuid::new_v4(), 0, true, TmType::Project);
    let (policy, reason) = resolve_policy(&[read_only]);
    assert_eq!(policy, ConfirmTmPolicy::None);
    assert_eq!(reason, Some(NotLearned::NoEligibleProjectTm));
}

#[test]
fn the_lowest_priority_writable_project_memory_wins() {
    let master = link(Uuid::new_v4(), 0, false, TmType::Master);
    let read_only = link(Uuid::new_v4(), 1, true, TmType::Project);
    let chosen = link(Uuid::new_v4(), 2, false, TmType::Project);
    let later = link(Uuid::new_v4(), 3, false, TmType::Project);
    let (policy, reason) = resolve_policy(&[master, read_only, chosen.clone(), later]);
    assert_eq!(
        policy,
        ConfirmTmPolicy::ProjectResource {
            tm_id: chosen.tm_id
        }
    );
    assert_eq!(reason, None);
}

/// The repository read is what feeds the rule, so it must carry the two
/// columns `get_linked_tm_ids` throws away.
#[test]
fn the_link_read_carries_type_and_read_only_in_priority_order() {
    let fx = fixture();
    let master = memory(&fx, "master", TmType::Master, Some((0, false)));
    let locked = memory(&fx, "locked", TmType::Project, Some((1, true)));
    let writable = memory(&fx, "writable", TmType::Project, Some((2, false)));
    memory(&fx, "unlinked", TmType::Project, None);

    let links = ProjectRepository::new(&fx.db)
        .get_project_tm_links(&fx.project_id)
        .unwrap();

    assert_eq!(
        links,
        vec![
            link(master.id, 0, false, TmType::Master),
            link(locked.id, 1, true, TmType::Project),
            link(writable.id, 2, false, TmType::Project),
        ]
    );

    let (policy, reason) = resolve_policy(&links);
    assert_eq!(
        policy,
        ConfirmTmPolicy::ProjectResource {
            tm_id: writable.id
        }
    );
    assert_eq!(reason, None);
}

// =========================================================
// Item 1: the confirm service
// =========================================================

#[test]
fn a_confirm_moves_the_status_and_writes_one_provenanced_unit() {
    let fx = fixture();
    let tm = memory(&fx, "project", TmType::Project, Some((0, false)));
    segment(&fx, 0, "before", "before!", true);
    let seg = segment(&fx, 1, "きらい", "I hate you.", true);
    segment(&fx, 2, "after", "after!", true);

    let req = request(seg.id);
    let receipt = confirm_segment(&fx.db, &req).unwrap();

    assert!(receipt.status_changed);
    assert!(receipt.learned);
    assert_eq!(receipt.status, SegmentStatus::Reviewed);
    assert_eq!(receipt.not_learned, None);
    assert_eq!(receipt.revision, RevisionToken(1));

    assert_eq!(segment_state(&fx, &seg.id), ("reviewed".to_string(), 1));

    let rows = units(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let unit = &rows[0];
    assert_eq!(unit["tm_id"], tm.id.to_string());
    assert_eq!(unit["source"], "きらい");
    assert_eq!(unit["target"], "I hate you.");
    assert_eq!(unit["origin"], "confirm");
    assert_eq!(unit["created_by"], "test:reviewer");
    assert_eq!(unit["source_lang"], "ja-JP");
    assert_eq!(unit["target_lang"], "en-US");
    // Neighbour context, which is what makes a later 101%/102% match possible.
    assert_eq!(unit["context_prev"], "before");
    assert_eq!(unit["context_next"], "after");

    let props = provenance(unit);
    assert_eq!(props["confirm.segment_id"], seg.id.to_string());
    assert_eq!(props["confirm.revision"], "1");
    assert_eq!(props["confirm.operation_id"], req.operation_id.0.to_string());
    assert_eq!(props["confirm.file_id"], fx.file_id.to_string());
}

/// The segment's voice scope reaches the unit, resolved through the one
/// resolver the match path uses.
#[test]
fn the_confirmed_unit_carries_the_segments_voice() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));

    let char_repo = CharacterRepository::new(&fx.db);
    let miyako = Character::new("miyako".into(), "Miyako".into());
    char_repo.create_character(&miyako).unwrap();
    let p3 = CharacterPhase::new(miyako.id, "p3-yandere".into(), "Act 3".into(), 2);
    char_repo.create_phase(&p3).unwrap();

    let mut seg = Segment::new(fx.file_id, fx.project_id, 0, "きらい".to_string());
    seg.target = "I hate you.".to_string();
    seg.target_present = true;
    seg.status = SegmentStatus::Translated;
    seg.speaker_raw = Some("Miyako".to_string());
    seg.speaker_id = Some(miyako.id);
    seg.phase_id = Some(p3.id);
    crate::db::SegmentRepository::new(&fx.db)
        .bulk_insert_segments(std::slice::from_ref(&seg))
        .unwrap();

    confirm_segment(&fx.db, &request(seg.id)).unwrap();

    let rows = units(&fx);
    assert_eq!(rows[0]["voice_character_key"], "miyako");
    assert_eq!(rows[0]["voice_phase_key"], "p3-yandere");
}

#[test]
fn confirming_twice_learns_once() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);

    let first = confirm_segment(&fx.db, &request(seg.id)).unwrap();
    let before = units(&fx);
    let second = confirm_segment(&fx.db, &request(seg.id)).unwrap();

    assert!(first.learned);
    assert!(first.status_changed);
    // The second confirm moved nothing, so it is the same revision and lands
    // on the same unit.
    assert!(!second.status_changed);
    assert!(!second.learned);
    assert_eq!(second.revision, first.revision);
    assert_eq!(second.tm.as_ref().unwrap().tu_id, first.tm.unwrap().tu_id);
    assert!(!second.tm.unwrap().created);
    assert_eq!(units(&fx), before, "the retry changed the table");
}

/// A present-empty target is a deliberate empty translation. The confirm is a
/// legitimate act and succeeds; there is simply nothing to reuse.
#[test]
fn a_present_empty_target_confirms_and_learns_nothing() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "……", "", true);

    let receipt = confirm_segment(&fx.db, &request(seg.id)).unwrap();

    assert!(receipt.status_changed);
    assert!(!receipt.learned);
    assert_eq!(receipt.tm, None);
    assert_eq!(receipt.not_learned, Some(NotLearned::EmptyTarget));
    assert_eq!(segment_state(&fx, &seg.id), ("reviewed".to_string(), 1));
    assert!(units(&fx).is_empty());
}

/// ...and an *absent* target reaches the same place by the other half of the
/// pair. Presence is never inferred from the text.
#[test]
fn an_absent_target_confirms_and_learns_nothing() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "……", "", false);

    let receipt = confirm_segment(&fx.db, &request(seg.id)).unwrap();

    assert!(receipt.status_changed);
    assert_eq!(receipt.not_learned, Some(NotLearned::EmptyTarget));
    assert!(units(&fx).is_empty());
}

#[test]
fn a_project_with_no_eligible_memory_confirms_and_says_why() {
    let fx = fixture();
    memory(&fx, "master", TmType::Master, Some((0, false)));
    memory(&fx, "reference", TmType::Reference, Some((1, false)));
    memory(&fx, "read-only", TmType::Project, Some((2, true)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);

    let receipt = confirm_segment(&fx.db, &request(seg.id)).unwrap();

    assert!(receipt.status_changed);
    assert!(!receipt.learned);
    assert_eq!(receipt.tm, None);
    assert_eq!(receipt.not_learned, Some(NotLearned::NoEligibleProjectTm));
    assert_eq!(segment_state(&fx, &seg.id), ("reviewed".to_string(), 1));
    assert!(
        units(&fx).is_empty(),
        "no silent fallback to the master memory"
    );
}

/// A caller that names a destination gets it checked, not chosen. Naming a
/// read-only link fails the whole confirm — including the status change.
#[test]
fn an_explicit_read_only_destination_rolls_the_confirm_back() {
    let fx = fixture();
    let locked = memory(&fx, "read-only", TmType::Project, Some((0, true)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);

    let result = confirm_segment(
        &fx.db,
        &ConfirmRequest {
            target: None,
            policy: Some(ConfirmTmPolicy::ProjectResource { tm_id: locked.id }),
            ..request(seg.id)
        },
    );

    assert!(
        matches!(
            result,
            Err(ConfirmError::TmWrite(TmWriteError::ResourceReadOnly { .. }))
        ),
        "{result:?}"
    );
    assert_eq!(
        segment_state(&fx, &seg.id),
        ("translated".to_string(), 0),
        "the status change went back with the refused unit"
    );
    assert!(units(&fx).is_empty());
}

#[test]
fn an_explicit_master_destination_rolls_the_confirm_back() {
    let fx = fixture();
    let master = memory(&fx, "master", TmType::Master, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);

    let result = confirm_segment(
        &fx.db,
        &ConfirmRequest {
            target: None,
            policy: Some(ConfirmTmPolicy::ProjectResource { tm_id: master.id }),
            ..request(seg.id)
        },
    );

    assert!(
        matches!(
            result,
            Err(ConfirmError::TmWrite(TmWriteError::ProtectedResource {
                tm_type: TmType::Master,
                ..
            }))
        ),
        "{result:?}"
    );
    assert_eq!(segment_state(&fx, &seg.id), ("translated".to_string(), 0));
    assert!(units(&fx).is_empty());
}

/// The lane's rule, asserted on rows: a failure anywhere in the transaction
/// takes the status change with it.
#[test]
fn a_failed_tm_write_rolls_back_the_status() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);

    let result = confirm_segment_with_failpoint(
        &fx.db,
        &request(seg.id),
        Some(&|| Err(ConfirmError::SegmentNotFound(Uuid::nil()))),
        crate::db::Commit::Write,
    );

    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        segment_state(&fx, &seg.id),
        ("translated".to_string(), 0),
        "the status must not survive a failed TM write"
    );
    assert!(units(&fx).is_empty());
}

#[test]
fn a_stale_revision_is_a_conflict_and_writes_nothing() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);

    let result = confirm_segment(
        &fx.db,
        &ConfirmRequest {
            target: None,
            expected_revision: Some(RevisionToken(7)),
            ..request(seg.id)
        },
    );

    assert!(
        matches!(
            result,
            Err(ConfirmError::RevisionConflict {
                expected: 7,
                actual: 0,
                ..
            })
        ),
        "{result:?}"
    );
    assert_eq!(segment_state(&fx, &seg.id), ("translated".to_string(), 0));
    assert!(units(&fx).is_empty());
}

#[test]
fn a_locked_segment_is_refused() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let mut seg = Segment::new(fx.file_id, fx.project_id, 0, "きらい".to_string());
    seg.target = "I hate you.".to_string();
    seg.target_present = true;
    seg.status = SegmentStatus::Translated;
    seg.locked = true;
    crate::db::SegmentRepository::new(&fx.db)
        .bulk_insert_segments(std::slice::from_ref(&seg))
        .unwrap();

    let result = confirm_segment(&fx.db, &request(seg.id));
    assert!(
        matches!(result, Err(ConfirmError::SegmentLocked(_))),
        "{result:?}"
    );
    assert!(units(&fx).is_empty());
}

#[test]
fn an_unknown_segment_is_an_error() {
    let fx = fixture();
    let result = confirm_segment(&fx.db, &request(Uuid::new_v4()));
    assert!(
        matches!(result, Err(ConfirmError::SegmentNotFound(_))),
        "{result:?}"
    );
}

/// A second confirm after the target was revised is a new fact, and produces
/// a second unit rather than colliding with the first.
#[test]
fn a_revised_target_confirmed_again_is_a_second_unit() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);
    confirm_segment(&fx.db, &request(seg.id)).unwrap();

    // A later edit moves the target and the revision, as the edit service
    // would; confirming again files the new words.
    {
        let conn = fx.db.get().unwrap();
        conn.execute(
            "UPDATE segments SET target = ?, status = 'translated', edit_revision = 5 WHERE id = ?",
            rusqlite::params!["I can't stand you.", seg.id.to_string()],
        )
        .unwrap();
    }

    let second = confirm_segment(&fx.db, &request(seg.id)).unwrap();
    assert!(second.learned);
    assert_eq!(second.revision, RevisionToken(6));

    let rows = units(&fx);
    assert_eq!(rows.len(), 2);
    let targets: Vec<&str> = rows.iter().map(|r| r["target"].as_str()).collect();
    assert!(targets.contains(&"I hate you."));
    assert!(targets.contains(&"I can't stand you."));
}

// =========================================================
// L04-06: the end-to-end assertion L04-05 could not make
// =========================================================

/// A project exactly as it exists in the wild before this slice: its memories
/// named only in `settings.tm_ids`, no `project_tm_links` row anywhere.
/// Returns `(memory id, segment)` after adoption has run.
pub(crate) fn adopted_legacy_project(fx: &Fixture) -> (Uuid, Segment) {
    let mut tm = TranslationMemory::new_master(
        "Legacy project memory".to_string(),
        LanguageCode::new_unchecked("ja-JP"),
        LanguageCode::new_unchecked("en-US"),
    );
    tm.tm_type = TmType::Project;
    TmRepository::new(&fx.db).create_tm(&tm).unwrap();
    {
        let conn = fx.db.get().unwrap();
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                fx.project_id.to_string(),
                serde_json::json!({ "tm_ids": [tm.id.to_string()] }).to_string()
            ],
        )
        .unwrap();
        let links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM project_tm_links WHERE project_id = ?",
                [fx.project_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(links, 0, "before: the table nothing ever wrote");
    }

    // Opening the database is what adopts it.
    crate::db::run_migrations(&fx.db).unwrap();

    let seg = segment(fx, 0, "きらい", "I hate you.", true);
    (tm.id, seg)
}

/// The whole point of the slice. A project that has only ever recorded its
/// memories in the settings blob — which is every project in the wild —
/// adopts them on open, and a confirm in it then actually learns. Before this,
/// `resolve_policy` honestly answered `NoEligibleProjectTm` in every real
/// project, because nothing outside tests had ever written a link row.
#[test]
fn a_confirm_in_an_adopted_pre_existing_project_learns_a_unit() {
    let fx = fixture();
    let (tm_id, seg) = adopted_legacy_project(&fx);

    let links = ProjectRepository::new(&fx.db)
        .get_project_tm_links(&fx.project_id)
        .unwrap();
    assert_eq!(links.len(), 1, "after: adopted");
    assert_eq!(links[0].tm_id, tm_id);
    assert_eq!(links[0].priority, 0);
    assert!(!links[0].read_only);

    let receipt = confirm_segment(&fx.db, &request(seg.id)).unwrap();

    assert!(receipt.learned, "{receipt:?}");
    assert_eq!(receipt.not_learned, None);
    let rows = units(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["tm_id"], tm_id.to_string());
    assert_eq!(rows[0]["source"], "きらい");
    assert_eq!(rows[0]["target"], "I hate you.");
    assert_eq!(rows[0]["origin"], "confirm");
}

/// And the same project, matched afterwards, gives the words back: the loop
/// closes. `tm_ids: []` resolves the project's own memories.
#[test]
fn what_a_confirm_learned_comes_back_as_a_match_in_the_same_project() {
    let fx = fixture();
    let (tm_id, seg) = adopted_legacy_project(&fx);
    confirm_segment(&fx.db, &request(seg.id)).unwrap();

    let matches = crate::services::tm_match::find_matches(
        &std::sync::Arc::new(fx.db),
        &crate::services::tm_match::TmMatchQuery {
            source_text: "きらい".to_string(),
            source_lang: "ja-JP".to_string(),
            target_lang: "en-US".to_string(),
            tm_ids: Vec::new(),
            project_id: fx.project_id.to_string(),
            preceding_source: None,
            following_source: None,
            fuzzy_threshold: None,
            segment_id: None,
            voice_scope: None,
        },
    )
    .unwrap();

    assert_eq!(matches.len(), 1, "{matches:?}");
    assert_eq!(matches[0].tu.tm_id, tm_id);
    assert_eq!(matches[0].tu.target, "I hate you.");
    assert_eq!(matches[0].score, 100);
}

// =========================================================
// L04-06 item 6: a confirm is a journalled operation
// =========================================================

/// `(operations, operation_changes, segment_revisions)` row counts.
fn journal_counts(fx: &Fixture) -> (i64, i64, i64) {
    let conn = fx.db.get().unwrap();
    let count = |table: &str| -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .unwrap()
    };
    (
        count("operations"),
        count("operation_changes"),
        count("segment_revisions"),
    )
}

/// The confirm the editor performs runs through the edit service, so it
/// leaves an operation-journal row **and** a learned unit. Neither path could
/// do both before: the editor took `apply_segment_edit_v2` and learned
/// nothing, and this service wrote the status itself and journalled nothing.
#[test]
fn a_confirm_writes_both_an_operation_row_and_a_learned_unit() {
    let fx = fixture();
    let tm = memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);
    assert_eq!(journal_counts(&fx), (0, 0, 0));

    let req = request(seg.id);
    let receipt = confirm_segment(&fx.db, &req).unwrap();

    assert!(receipt.learned);
    let rows = units(&fx);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["tm_id"], tm.id.to_string());

    let (operations, changes, _) = journal_counts(&fx);
    assert_eq!(operations, 1, "the confirm was not journalled");
    assert_eq!(changes, 1);

    let conn = fx.db.get().unwrap();
    let (id, kind, schema): (String, String, i64) = conn
        .query_row(
            "SELECT id, kind, request_schema FROM operations",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(id, req.operation_id.0.to_string(), "same identity as the unit");
    assert_eq!(kind, "edit_segment");
    assert_eq!(schema, 2);
    assert_eq!(
        provenance(&rows[0])["confirm.operation_id"],
        req.operation_id.0.to_string(),
        "the journal row and the unit name the same operation"
    );
}

/// A forced failure in the TM write leaves neither the journal row nor the
/// unit nor the status change. One transaction, in both directions.
#[test]
fn a_failed_confirm_leaves_neither_a_journal_row_nor_a_unit() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);

    let result = confirm_segment_with_failpoint(
        &fx.db,
        &request(seg.id),
        Some(&|| Err(ConfirmError::SegmentNotFound(Uuid::nil()))),
        crate::db::Commit::Write,
    );

    assert!(result.is_err(), "{result:?}");
    assert_eq!(journal_counts(&fx), (0, 0, 0), "the journal row went back too");
    assert!(units(&fx).is_empty());
    assert_eq!(segment_state(&fx, &seg.id), ("translated".to_string(), 0));
}

/// Replaying the *same* confirm — same operation id, same revision — returns
/// the stored outcome and writes nothing new: neither a second journal row
/// nor a second unit.
///
/// "Same" means the same canonical request. A retry that reuses an operation
/// id but presents a different revision is a different request under a bound
/// id, and the edit service refuses it by name rather than guessing which one
/// the caller meant; `a_retry_under_a_bound_id_at_a_new_revision_is_refused`
/// pins that.
#[test]
fn replaying_a_confirm_writes_nothing_new() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);
    let req = ConfirmRequest {
        target: None,
        expected_revision: Some(RevisionToken(0)),
        ..request(seg.id)
    };

    let first = confirm_segment(&fx.db, &req).unwrap();
    let after_first = (journal_counts(&fx), units(&fx));

    let replayed = confirm_segment(&fx.db, &req).unwrap();

    assert_eq!((journal_counts(&fx), units(&fx)), after_first);
    // The replay hands back the receipt of the confirm that committed: the
    // same unit, still reported as learned by this operation.
    assert!(first.learned);
    assert_eq!(
        serde_json::to_value(&replayed).unwrap(),
        serde_json::to_value(&first).unwrap(),
        "a replayed confirm must return the receipt it returned the first time",
    );
}

#[test]
fn a_retry_under_a_bound_id_at_a_new_revision_is_refused() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "きらい", "I hate you.", true);
    let req = request(seg.id);

    confirm_segment(&fx.db, &req).unwrap();
    let after_first = (journal_counts(&fx), units(&fx));

    // `expected_revision: None` reads the row again, which has moved.
    let result = confirm_segment(&fx.db, &req);

    assert!(
        matches!(&result, Err(ConfirmError::Rejected { code, .. }) if code == "operation_id_reused"),
        "{result:?}"
    );
    assert_eq!((journal_counts(&fx), units(&fx)), after_first);
}

/// Confirming with a new text sets it and learns it in one journalled
/// operation: one revision, one operation row, and the unit holds the new
/// text, not what the row held before.
#[test]
fn a_confirm_with_a_new_text_saves_and_learns_it_in_one_operation() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "おはよう", "", false);

    let receipt = confirm_segment(
        &fx.db,
        &ConfirmRequest { target: Some("Good morning.".to_string()), ..request(seg.id) },
    )
    .unwrap();

    assert!(receipt.status_changed && receipt.learned, "{receipt:?}");
    assert_eq!(receipt.revision, RevisionToken(1));
    let stored = crate::db::SegmentRepository::new(&fx.db).get_segment(&seg.id).unwrap().unwrap();
    assert_eq!(stored.target, "Good morning.");
    assert!(stored.target_present);
    assert_eq!(stored.status, SegmentStatus::Reviewed);
    let rows = units(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["target"], "Good morning.");
    let conn = fx.db.get().unwrap();
    let operations: i64 = conn.query_row("SELECT COUNT(*) FROM operations", [], |row| row.get(0)).unwrap();
    assert_eq!(operations, 1);
    drop(conn);

    // The same text again changes nothing and learns nothing new.
    let again = confirm_segment(
        &fx.db,
        &ConfirmRequest { target: Some("Good morning.".to_string()), ..request(seg.id) },
    )
    .unwrap();
    assert!(!again.status_changed && !again.learned, "{again:?}");
    assert_eq!(units(&fx).len(), 1);
}

/// A stale confirm with a new text writes neither the text nor the status.
#[test]
fn a_stale_confirm_with_a_new_text_writes_nothing() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let seg = segment(&fx, 0, "おはよう", "Morning.", true);

    let result = confirm_segment(
        &fx.db,
        &ConfirmRequest {
            target: Some("Good morning.".to_string()),
            expected_revision: Some(RevisionToken(3)),
            ..request(seg.id)
        },
    );

    assert!(matches!(result, Err(ConfirmError::RevisionConflict { .. })), "{result:?}");
    let stored = crate::db::SegmentRepository::new(&fx.db).get_segment(&seg.id).unwrap().unwrap();
    assert_eq!(stored.target, "Morning.");
    assert_eq!(segment_state(&fx, &seg.id), ("translated".to_string(), 0));
    assert!(units(&fx).is_empty());
}

/// A repeated line confirmed with the same text is not learned twice: the
/// memory keeps one unit for the pair, and the second receipt says so.
#[test]
fn a_repeat_confirmed_with_the_same_text_is_learned_once() {
    let fx = fixture();
    memory(&fx, "project", TmType::Project, Some((0, false)));
    let first = segment(&fx, 0, "また明日。", "See you tomorrow.", true);
    let repeat = segment(&fx, 1, "また明日。", "See you tomorrow.", true);

    let one = confirm_segment(&fx.db, &request(first.id)).unwrap();
    let two = confirm_segment(&fx.db, &request(repeat.id)).unwrap();

    assert!(one.learned, "{one:?}");
    assert!(two.status_changed && !two.learned, "{two:?}");
    assert_eq!(units(&fx).len(), 1);
    // A different translation of the same line is a new unit.
    let other = segment(&fx, 2, "また明日。", "Until tomorrow.", true);
    assert!(confirm_segment(&fx.db, &request(other.id)).unwrap().learned);
    assert_eq!(units(&fx).len(), 2);
}
