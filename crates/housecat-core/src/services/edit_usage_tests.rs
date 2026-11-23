//! L04-06 item 5: an edit that applies a TM match records the use.
//!
//! `usage_count` is in the `ORDER BY` of both retrieval queries
//! (`tm_repo.rs`) and nothing had ever incremented it, so the ordering term
//! was dead. `services::pretranslate` covers the batch path; this covers the
//! ordinary editor insert, which is the one a translator does all day.

use rusqlite::params;
use uuid::Uuid;

use super::{apply_edit, apply_edit_v2};
use crate::db::{Database, TmRepository};
use crate::models::{
    ActorId, ApplyOutcome, EditSegmentRequest, EditSegmentRequestV2, FieldChange, LanguageCode,
    MatchInfo, MatchType, OperationId, RevisionToken, SegmentPatch, SegmentPatchV2, SegmentStatus,
    TargetChangeV2, TmType, TranslationMemory, TranslationUnit,
};

struct Fixture {
    db: Database,
    segment: Uuid,
    tm: Uuid,
    tu: Uuid,
}

fn seed() -> Fixture {
    let db = Database::in_memory().unwrap();
    let project = Uuid::new_v4();
    let file = Uuid::new_v4();
    let segment = Uuid::new_v4();
    {
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Usage','ja-JP','en-US','.','{}')",
            [project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'f.xlf','xliff','f.xlf')",
            params![file.to_string(), project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,0,'きらい','',0,'draft','[]','{}',0)",
            params![segment.to_string(), file.to_string(), project.to_string()],
        )
        .unwrap();
    }

    let mut tm = TranslationMemory::new_master(
        "Project".to_string(),
        LanguageCode::new_unchecked("ja-JP"),
        LanguageCode::new_unchecked("en-US"),
    );
    tm.tm_type = TmType::Project;
    let repo = TmRepository::new(&db);
    repo.create_tm(&tm).unwrap();
    let tu = TranslationUnit::new(
        tm.id,
        LanguageCode::new_unchecked("ja-JP"),
        LanguageCode::new_unchecked("en-US"),
        "きらい".to_string(),
        "I hate you.".to_string(),
    );
    repo.add_tu(&tu).unwrap();

    Fixture {
        db,
        segment,
        tm: tm.id,
        tu: tu.id,
    }
}

fn usage_count(fx: &Fixture) -> i64 {
    fx.db
        .get()
        .unwrap()
        .query_row(
            "SELECT usage_count FROM translation_units WHERE id = ?",
            [fx.tu.to_string()],
            |row| row.get(0),
        )
        .unwrap()
}

fn match_info(fx: &Fixture) -> MatchInfo {
    MatchInfo {
        match_type: MatchType::Exact,
        score: 100,
        tu_id: fx.tu,
        tm_id: fx.tm,
        from_client_tm: false,
        original_source: None,
    }
}

fn v2_request(fx: &Fixture, revision: i64, with_match: bool) -> EditSegmentRequestV2 {
    EditSegmentRequestV2 {
        operation_id: OperationId(Uuid::new_v4()),
        actor_id: ActorId("desktop:local".to_string()),
        segment_id: fx.segment,
        expected_revision: RevisionToken(revision),
        patch: SegmentPatchV2 {
            target: TargetChangeV2::Set("I hate you.".to_string()),
            status: FieldChange::Set(SegmentStatus::Translated),
            match_info: if with_match {
                FieldChange::Set(Some(match_info(fx)))
            } else {
                FieldChange::Keep
            },
            ..SegmentPatchV2::default()
        },
        draft_key: None,
    }
}

/// The editor inserts a match into a segment: exactly one use recorded.
#[test]
fn an_editor_insert_of_a_match_records_the_use_exactly_once() {
    let fx = seed();
    assert_eq!(usage_count(&fx), 0);

    let outcome = apply_edit_v2(&fx.db, &v2_request(&fx, 0, true)).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied { .. }), "{outcome:?}");

    assert_eq!(usage_count(&fx), 1);
}

/// Replaying the same operation id returns the stored outcome without
/// re-running the edit, so it must not count a second use.
#[test]
fn replaying_the_same_edit_does_not_count_a_second_use() {
    let fx = seed();
    let request = v2_request(&fx, 0, true);

    apply_edit_v2(&fx.db, &request).unwrap();
    apply_edit_v2(&fx.db, &request).unwrap();

    assert_eq!(usage_count(&fx), 1);
}

/// An edit that changes nothing returns before the write path, so re-sending
/// the same match against the already-matched segment is not a second use.
#[test]
fn an_edit_that_changes_nothing_is_not_a_use() {
    let fx = seed();
    apply_edit_v2(&fx.db, &v2_request(&fx, 0, true)).unwrap();
    assert_eq!(usage_count(&fx), 1);

    let repeat = apply_edit_v2(&fx.db, &v2_request(&fx, 1, true)).unwrap();
    assert!(matches!(repeat, ApplyOutcome::Applied { .. }), "{repeat:?}");

    assert_eq!(usage_count(&fx), 1, "nothing changed, so nothing was used");
}

/// A plain typed translation names no match, so nothing is counted.
#[test]
fn an_edit_that_names_no_match_records_no_use() {
    let fx = seed();

    apply_edit_v2(&fx.db, &v2_request(&fx, 0, false)).unwrap();

    assert_eq!(usage_count(&fx), 0);
}

/// A rejected edit writes a journal row and nothing else; it is not a use.
#[test]
fn a_conflicting_edit_records_no_use() {
    let fx = seed();

    let outcome = apply_edit_v2(&fx.db, &v2_request(&fx, 9, true)).unwrap();

    assert!(matches!(outcome, ApplyOutcome::Conflict { .. }), "{outcome:?}");
    assert_eq!(usage_count(&fx), 0);
}

/// The schema-1 path counts too: it is the same act.
#[test]
fn a_schema_one_edit_of_a_match_records_the_use() {
    let fx = seed();

    let outcome = apply_edit(
        &fx.db,
        &EditSegmentRequest {
            operation_id: OperationId(Uuid::new_v4()),
            actor_id: ActorId("desktop:local".to_string()),
            segment_id: fx.segment,
            expected_revision: RevisionToken(0),
            patch: SegmentPatch {
                target: FieldChange::Set("I hate you.".to_string()),
                match_info: FieldChange::Set(Some(match_info(&fx))),
                ..SegmentPatch::default()
            },
            draft_key: None,
        },
    )
    .unwrap();

    assert!(matches!(outcome, ApplyOutcome::Applied { .. }), "{outcome:?}");
    assert_eq!(usage_count(&fx), 1);
}
