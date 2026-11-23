//! Acceptance tests for the schema-2 single-edit service (packet L02-06).
//!
//! Every behavioural test captures `SELECT *` dumps of the durable tables
//! before and after the call and asserts the surviving state against those
//! dumps, not merely against the service's return value.

use std::collections::BTreeMap;

use rusqlite::params;
use uuid::Uuid;

use super::{
    apply_edit, apply_edit_v2, apply_edit_v2_with_failpoint, canonical_edit_request_json_v2,
    sha256, EditServiceError, EDIT_REQUEST_SCHEMA_V2,
};
use crate::db::{Database, OperationRepoError};
use crate::models::{
    ActorId, ApplyOutcome, DraftKey, EditReceiptV2, EditSegmentRequest, EditSegmentRequestV2,
    FieldChange, OperationId, RevisionToken, SegmentPatch, SegmentPatchV2, SegmentSnapshotV2,
    SegmentStatus, TargetChangeV2, VoiceAssignment,
};

const ACTOR: &str = "desktop:local";

type Row = BTreeMap<String, String>;
type Dump = BTreeMap<&'static str, Vec<Row>>;

struct Fixture {
    project: Uuid,
    file: Uuid,
    segment: Uuid,
}

/// Seed one project with one segment whose target is `(text, present)` at
/// `edit_revision`. Presence is written explicitly; nothing derives it.
fn seed(db: &Database, target: &str, present: bool, revision: i64) -> Fixture {
    let fixture = Fixture {
        project: Uuid::new_v4(),
        file: Uuid::new_v4(),
        segment: Uuid::new_v4(),
    };
    let conn = db.get().unwrap();
    conn.execute(
        "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
         VALUES (?,'Edit V2','en','fr','.','{}')",
        [fixture.project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_files (id,project_id,filename,format,relative_path)
         VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
        params![fixture.file.to_string(), fixture.project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO segments
         (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
         VALUES (?,?,?,0,'Silent line',?,?,'draft','[]','{}',?)",
        params![
            fixture.segment.to_string(),
            fixture.file.to_string(),
            fixture.project.to_string(),
            target,
            present,
            revision,
        ],
    )
    .unwrap();
    fixture
}

fn actor() -> ActorId {
    ActorId(ACTOR.to_string())
}

fn request(
    fixture: &Fixture,
    operation_id: OperationId,
    expected_revision: i64,
    target: TargetChangeV2,
) -> EditSegmentRequestV2 {
    EditSegmentRequestV2 {
        operation_id,
        actor_id: actor(),
        segment_id: fixture.segment,
        expected_revision: RevisionToken(expected_revision),
        patch: SegmentPatchV2 {
            target,
            ..SegmentPatchV2::default()
        },
        draft_key: None,
    }
}

fn table_rows(db: &Database, query: &str) -> Vec<Row> {
    let conn = db.get().unwrap();
    let mut statement = conn.prepare(query).unwrap();
    let columns: Vec<String> = statement
        .column_names()
        .into_iter()
        .map(str::to_owned)
        .collect();
    statement
        .query_map([], |row| {
            columns
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    use rusqlite::types::ValueRef;
                    let rendered = match row.get_ref(index)? {
                        ValueRef::Null => "null".to_string(),
                        ValueRef::Integer(value) => format!("integer:{value}"),
                        ValueRef::Real(value) => format!("real:{:016x}", value.to_bits()),
                        ValueRef::Text(value) => {
                            format!("text:{}", String::from_utf8_lossy(value))
                        }
                        ValueRef::Blob(value) => format!("blob:{value:?}"),
                    };
                    Ok((name.clone(), rendered))
                })
                .collect::<rusqlite::Result<Row>>()
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

fn dump(db: &Database) -> Dump {
    [
        ("segments", "SELECT * FROM segments ORDER BY id"),
        (
            "segment_revisions",
            "SELECT * FROM segment_revisions ORDER BY segment_id, version",
        ),
        (
            "operation_changes",
            "SELECT * FROM operation_changes ORDER BY operation_id, ordinal",
        ),
        ("operations", "SELECT * FROM operations ORDER BY id"),
        (
            "edit_drafts",
            "SELECT * FROM edit_drafts ORDER BY client_id, segment_id",
        ),
    ]
    .into_iter()
    .map(|(name, query)| (name, table_rows(db, query)))
    .collect()
}

fn text(value: &str) -> String {
    format!("text:{value}")
}

fn integer(value: i64) -> String {
    format!("integer:{value}")
}

fn only<'a>(dump: &'a Dump, table: &str) -> &'a Row {
    let rows = &dump[table];
    assert_eq!(rows.len(), 1, "{table} should hold exactly one row: {rows:#?}");
    &rows[0]
}

/// The segment row after a write must equal the row before it except for the
/// columns the service is allowed to touch.
fn assert_segment_row_changed_only(before: &Row, after: &Row, expected: &[(&str, String)]) {
    let allowed: Vec<&str> = expected
        .iter()
        .map(|(column, _)| *column)
        .chain(["modified_at"])
        .collect();
    for (column, value) in expected {
        assert_eq!(after[*column], *value, "segments.{column}");
    }
    for (column, value) in before {
        if allowed.contains(&column.as_str()) {
            continue;
        }
        assert_eq!(&after[column], value, "segments.{column} must not change");
    }
    assert_ne!(after["modified_at"], "null");
}

fn snapshot(
    fixture: &Fixture,
    revision: i64,
    target: &str,
    present: bool,
    status: SegmentStatus,
    modified_by: Option<&str>,
) -> SegmentSnapshotV2 {
    SegmentSnapshotV2::try_new(
        fixture.segment,
        RevisionToken(revision),
        target.to_string(),
        present,
        status,
        Vec::new(),
        false,
        false,
        None,
        VoiceAssignment::default(),
        modified_by.map(str::to_owned),
    )
    .unwrap()
}

fn applied_json(operation_id: OperationId, changed: bool, segment: &SegmentSnapshotV2) -> String {
    serde_json::to_string(&ApplyOutcome::Applied {
        operation_id,
        value: EditReceiptV2 {
            changed,
            segment: segment.clone(),
        },
    })
    .unwrap()
}

fn assert_operation_row(
    row: &Row,
    request: &EditSegmentRequestV2,
    request_schema: i64,
    outcome_json: &str,
) {
    let canonical = canonical_edit_request_json_v2(request).unwrap();
    assert_eq!(row["id"], text(&request.operation_id.0.to_string()));
    assert_eq!(row["kind"], text("edit_segment"));
    assert_eq!(row["actor_id"], text(ACTOR));
    assert_eq!(row["request_schema"], integer(request_schema));
    assert_eq!(row["request_sha256"], text(&sha256(&canonical)));
    assert_eq!(row["request_json"], text(&canonical));
    assert_eq!(row["outcome_json"], text(outcome_json));
    assert_ne!(row["created_at"], "null");
    assert_ne!(row["committed_at"], "null");
}

fn assert_change_row(
    row: &Row,
    operation_id: OperationId,
    before: &SegmentSnapshotV2,
    after: &SegmentSnapshotV2,
) {
    assert_eq!(row["operation_id"], text(&operation_id.0.to_string()));
    assert_eq!(row["ordinal"], integer(0));
    assert_eq!(row["entity_kind"], text("segment"));
    assert_eq!(row["entity_id"], text(&before.segment_id.to_string()));
    assert_eq!(row["before_revision"], integer(before.revision.0));
    assert_eq!(row["after_revision"], integer(after.revision.0));
    assert_eq!(
        row["before_json"],
        text(&serde_json::to_string(before).unwrap())
    );
    assert_eq!(
        row["after_json"],
        text(&serde_json::to_string(after).unwrap())
    );
}

fn assert_revision_row(
    row: &Row,
    fixture: &Fixture,
    version: i64,
    target: &str,
    present: bool,
    operation_id: OperationId,
    edit_revision: i64,
) {
    assert_eq!(row["segment_id"], text(&fixture.segment.to_string()));
    assert_eq!(row["version"], integer(version));
    assert_eq!(row["target_text"], text(target));
    assert_eq!(row["target_present"], integer(i64::from(present)));
    assert_eq!(row["source_type"], text("human"));
    assert_eq!(row["created_by"], text(ACTOR));
    assert_eq!(row["operation_id"], text(&operation_id.0.to_string()));
    assert_eq!(row["edit_revision"], integer(edit_revision));
}

fn applied(outcome: &ApplyOutcome<EditReceiptV2>) -> &EditReceiptV2 {
    match outcome {
        ApplyOutcome::Applied { value, .. } => value,
        other => panic!("expected applied outcome, got {other:?}"),
    }
}

fn rejection_code(outcome: &ApplyOutcome<EditReceiptV2>) -> &str {
    match outcome {
        ApplyOutcome::Rejected { code, .. } => code,
        other => panic!("expected rejection, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Acceptance row 1: absent ("",0) rev 0, V2 Set("") => ("",1) rev 1.
// ---------------------------------------------------------------------------
#[test]
fn set_empty_from_absent_records_present_empty_with_revision_and_history() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let operation_id = OperationId(Uuid::new_v4());
    let request = request(&fixture, operation_id, 0, TargetChangeV2::Set(String::new()));
    let before = dump(&db);
    assert!(before["segment_revisions"].is_empty());
    assert!(before["operation_changes"].is_empty());
    assert!(before["operations"].is_empty());

    let outcome = apply_edit_v2(&db, &request).unwrap();

    let expected_before = snapshot(&fixture, 0, "", false, SegmentStatus::Draft, None);
    let expected_after = snapshot(&fixture, 1, "", true, SegmentStatus::Draft, Some(ACTOR));
    let receipt = applied(&outcome);
    assert!(receipt.changed);
    assert_eq!(
        serde_json::to_string(&receipt.segment).unwrap(),
        serde_json::to_string(&expected_after).unwrap()
    );

    let after = dump(&db);
    assert_segment_row_changed_only(
        only(&before, "segments"),
        only(&after, "segments"),
        &[
            ("target", text("")),
            ("target_present", integer(1)),
            ("edit_revision", integer(1)),
            ("modified_by", text(ACTOR)),
        ],
    );
    assert_revision_row(
        only(&after, "segment_revisions"),
        &fixture,
        1,
        "",
        true,
        operation_id,
        1,
    );
    assert_change_row(
        only(&after, "operation_changes"),
        operation_id,
        &expected_before,
        &expected_after,
    );
    assert_operation_row(
        only(&after, "operations"),
        &request,
        EDIT_REQUEST_SCHEMA_V2,
        &applied_json(operation_id, true, &expected_after),
    );
    assert!(after["edit_drafts"].is_empty());
}

// ---------------------------------------------------------------------------
// Acceptance row 2: retry same ID + bytes => identical stored outcome, no rows.
// Also the invariant: exact retry after the live row changed is still exact.
// ---------------------------------------------------------------------------
#[test]
fn exact_retry_returns_stored_outcome_without_new_rows() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let operation_id = OperationId(Uuid::new_v4());
    let request = request(&fixture, operation_id, 0, TargetChangeV2::Set(String::new()));
    let first = apply_edit_v2(&db, &request).unwrap();
    let after_first = dump(&db);
    assert_eq!(only(&after_first, "segments")["edit_revision"], integer(1));

    let retry = apply_edit_v2(&db, &request).unwrap();
    assert_eq!(
        serde_json::to_string(&retry).unwrap(),
        serde_json::to_string(&first).unwrap()
    );
    assert_eq!(dump(&db), after_first);

    // Advance the live row through another V2 operation, then retry again.
    let second_id = OperationId(Uuid::new_v4());
    let second = super::apply_edit_v2(
        &db,
        &self::request(&fixture, second_id, 1, TargetChangeV2::Set("later".into())),
    )
    .unwrap();
    assert!(applied(&second).changed);
    let after_second = dump(&db);
    assert_eq!(only(&after_second, "segments")["edit_revision"], integer(2));

    let retry_after_change = apply_edit_v2(&db, &request).unwrap();
    assert_eq!(
        serde_json::to_string(&retry_after_change).unwrap(),
        serde_json::to_string(&first).unwrap()
    );
    assert_eq!(dump(&db), after_second);
}

// ---------------------------------------------------------------------------
// Acceptance row 3: present-empty ("",1) rev 1, V2 Unset => ("",0) rev 2.
// ---------------------------------------------------------------------------
#[test]
fn unset_from_present_empty_returns_to_absent_with_history() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", true, 1);
    let operation_id = OperationId(Uuid::new_v4());
    let request = request(&fixture, operation_id, 1, TargetChangeV2::Unset);
    let before = dump(&db);

    let outcome = apply_edit_v2(&db, &request).unwrap();

    let expected_before = snapshot(&fixture, 1, "", true, SegmentStatus::Draft, None);
    let expected_after = snapshot(&fixture, 2, "", false, SegmentStatus::Draft, Some(ACTOR));
    assert!(applied(&outcome).changed);

    let after = dump(&db);
    assert_segment_row_changed_only(
        only(&before, "segments"),
        only(&after, "segments"),
        &[
            ("target", text("")),
            ("target_present", integer(0)),
            ("edit_revision", integer(2)),
            ("modified_by", text(ACTOR)),
        ],
    );
    assert_revision_row(
        only(&after, "segment_revisions"),
        &fixture,
        1,
        "",
        false,
        operation_id,
        2,
    );
    assert_change_row(
        only(&after, "operation_changes"),
        operation_id,
        &expected_before,
        &expected_after,
    );
    assert_operation_row(
        only(&after, "operations"),
        &request,
        EDIT_REQUEST_SCHEMA_V2,
        &applied_json(operation_id, true, &expected_after),
    );
}

// ---------------------------------------------------------------------------
// Acceptance row 4: present-empty ("",1) rev 1, V2 Set("") => durable no-op.
// ---------------------------------------------------------------------------
#[test]
fn set_empty_from_present_empty_is_durable_noop() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", true, 1);
    let operation_id = OperationId(Uuid::new_v4());
    let request = request(&fixture, operation_id, 1, TargetChangeV2::Set(String::new()));
    let before = dump(&db);

    let outcome = apply_edit_v2(&db, &request).unwrap();

    let unchanged = snapshot(&fixture, 1, "", true, SegmentStatus::Draft, None);
    let receipt = applied(&outcome);
    assert!(!receipt.changed);
    assert_eq!(
        serde_json::to_string(&receipt.segment).unwrap(),
        serde_json::to_string(&unchanged).unwrap()
    );

    let after = dump(&db);
    assert_eq!(after["segments"], before["segments"]);
    assert_eq!(after["segment_revisions"], before["segment_revisions"]);
    assert_eq!(after["operation_changes"], before["operation_changes"]);
    assert!(after["segment_revisions"].is_empty());
    assert!(after["operation_changes"].is_empty());
    assert_operation_row(
        only(&after, "operations"),
        &request,
        EDIT_REQUEST_SCHEMA_V2,
        &applied_json(operation_id, false, &unchanged),
    );

    // A retry of the no-op returns identical bytes and adds nothing.
    let retry = apply_edit_v2(&db, &request).unwrap();
    assert_eq!(
        serde_json::to_string(&retry).unwrap(),
        serde_json::to_string(&outcome).unwrap()
    );
    assert_eq!(dump(&db), after);
}

// ---------------------------------------------------------------------------
// Acceptance row 5: absent ("",0) rev 0, V2 Unset => durable no-op.
// ---------------------------------------------------------------------------
#[test]
fn unset_from_absent_is_durable_noop() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let operation_id = OperationId(Uuid::new_v4());
    let request = request(&fixture, operation_id, 0, TargetChangeV2::Unset);
    let before = dump(&db);

    let outcome = apply_edit_v2(&db, &request).unwrap();

    let unchanged = snapshot(&fixture, 0, "", false, SegmentStatus::Draft, None);
    assert!(!applied(&outcome).changed);
    let after = dump(&db);
    assert_eq!(after["segments"], before["segments"]);
    assert!(after["segment_revisions"].is_empty());
    assert!(after["operation_changes"].is_empty());
    assert_operation_row(
        only(&after, "operations"),
        &request,
        EDIT_REQUEST_SCHEMA_V2,
        &applied_json(operation_id, false, &unchanged),
    );
}

// ---------------------------------------------------------------------------
// Packet step 6: Set("x") on present "x" with a status change is a change.
// ---------------------------------------------------------------------------
#[test]
fn same_text_with_status_change_is_changed_without_revision_row() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "x", true, 5);
    let operation_id = OperationId(Uuid::new_v4());
    let request = EditSegmentRequestV2 {
        patch: SegmentPatchV2 {
            target: TargetChangeV2::Set("x".into()),
            status: FieldChange::Set(SegmentStatus::Translated),
            ..SegmentPatchV2::default()
        },
        ..self::request(&fixture, operation_id, 5, TargetChangeV2::Keep)
    };
    let before = dump(&db);

    let outcome = apply_edit_v2(&db, &request).unwrap();

    let expected_before = snapshot(&fixture, 5, "x", true, SegmentStatus::Draft, None);
    let expected_after = snapshot(&fixture, 6, "x", true, SegmentStatus::Translated, Some(ACTOR));
    assert!(applied(&outcome).changed);
    let after = dump(&db);
    assert_segment_row_changed_only(
        only(&before, "segments"),
        only(&after, "segments"),
        &[
            ("target", text("x")),
            ("target_present", integer(1)),
            ("status", text("translated")),
            ("edit_revision", integer(6)),
            ("modified_by", text(ACTOR)),
        ],
    );
    // Target state did not change, so no target-history row (as V1).
    assert!(after["segment_revisions"].is_empty());
    assert_change_row(
        only(&after, "operation_changes"),
        operation_id,
        &expected_before,
        &expected_after,
    );
    assert_operation_row(
        only(&after, "operations"),
        &request,
        EDIT_REQUEST_SCHEMA_V2,
        &applied_json(operation_id, true, &expected_after),
    );
}

// ---------------------------------------------------------------------------
// Acceptance row 6: ("x",1) rev 3, expected rev 2 => durable Conflict.
// ---------------------------------------------------------------------------
#[test]
fn stale_expected_revision_is_durable_conflict_without_mutation() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "x", true, 3);
    let operation_id = OperationId(Uuid::new_v4());
    let request = request(&fixture, operation_id, 2, TargetChangeV2::Set("y".into()));
    let before = dump(&db);

    let outcome = apply_edit_v2(&db, &request).unwrap();

    assert!(matches!(
        &outcome,
        ApplyOutcome::Conflict { entity_ids } if *entity_ids == vec![fixture.segment]
    ));
    let after = dump(&db);
    assert_eq!(after["segments"], before["segments"]);
    assert!(after["segment_revisions"].is_empty());
    assert!(after["operation_changes"].is_empty());
    let expected_outcome = serde_json::to_string(&ApplyOutcome::<EditReceiptV2>::Conflict {
        entity_ids: vec![fixture.segment],
    })
    .unwrap();
    assert_operation_row(
        only(&after, "operations"),
        &request,
        EDIT_REQUEST_SCHEMA_V2,
        &expected_outcome,
    );

    let retry = apply_edit_v2(&db, &request).unwrap();
    assert_eq!(
        serde_json::to_string(&retry).unwrap(),
        serde_json::to_string(&outcome).unwrap()
    );
    assert_eq!(dump(&db), after);
}

// ---------------------------------------------------------------------------
// Acceptance row 7: an ID bound to a V1 operation => operation_id_reused.
// ---------------------------------------------------------------------------
#[test]
fn operation_id_bound_to_v1_operation_is_reused_without_mutation() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let operation_id = OperationId(Uuid::new_v4());
    let v1 = EditSegmentRequest {
        operation_id,
        actor_id: actor(),
        segment_id: fixture.segment,
        expected_revision: RevisionToken(0),
        patch: SegmentPatch {
            target: FieldChange::Set("v1 text".into()),
            ..SegmentPatch::default()
        },
        draft_key: None,
    };
    assert!(matches!(
        apply_edit(&db, &v1).unwrap(),
        ApplyOutcome::Applied { .. }
    ));
    let before = dump(&db);
    assert_eq!(only(&before, "operations")["request_schema"], integer(1));
    assert_eq!(only(&before, "segments")["edit_revision"], integer(1));

    // Same ID, same segment, same words as the V1 patch, but schema 2.
    let same_words = request(&fixture, operation_id, 1, TargetChangeV2::Set("v1 text".into()));
    let outcome = apply_edit_v2(&db, &same_words).unwrap();
    assert_eq!(rejection_code(&outcome), "operation_id_reused");
    assert_eq!(dump(&db), before);

    // Same ID with an unrelated V2 request is equally reused.
    let unrelated = request(&fixture, operation_id, 1, TargetChangeV2::Unset);
    let outcome = apply_edit_v2(&db, &unrelated).unwrap();
    assert_eq!(rejection_code(&outcome), "operation_id_reused");
    assert_eq!(dump(&db), before);
}

#[test]
fn same_id_with_different_v2_request_is_reused_without_mutation() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let operation_id = OperationId(Uuid::new_v4());
    let first = request(&fixture, operation_id, 0, TargetChangeV2::Set(String::new()));
    assert!(applied(&apply_edit_v2(&db, &first).unwrap()).changed);
    let before = dump(&db);

    let different = request(&fixture, operation_id, 1, TargetChangeV2::Unset);
    let outcome = apply_edit_v2(&db, &different).unwrap();
    assert_eq!(rejection_code(&outcome), "operation_id_reused");
    assert_eq!(dump(&db), before);
}

// ---------------------------------------------------------------------------
// Acceptance row 8: V1 apply_edit on a present-empty row after a V2 Set("").
// ---------------------------------------------------------------------------
#[test]
fn v1_apply_edit_on_present_empty_row_fails_closed_with_zero_writes() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let v2_id = OperationId(Uuid::new_v4());
    assert!(applied(
        &apply_edit_v2(
            &db,
            &request(&fixture, v2_id, 0, TargetChangeV2::Set(String::new()))
        )
        .unwrap()
    )
    .changed);
    let before = dump(&db);
    assert_eq!(only(&before, "segments")["target_present"], integer(1));
    assert_eq!(only(&before, "segments")["target"], text(""));

    let v1_id = OperationId(Uuid::new_v4());
    let v1 = EditSegmentRequest {
        operation_id: v1_id,
        actor_id: actor(),
        segment_id: fixture.segment,
        expected_revision: RevisionToken(1),
        patch: SegmentPatch {
            target: FieldChange::Set("z".into()),
            ..SegmentPatch::default()
        },
        draft_key: None,
    };
    let error = apply_edit(&db, &v1).unwrap_err();
    assert!(
        format!("{error:?}").contains("legacy_state_unrepresentable"),
        "{error:?}"
    );
    assert_eq!(dump(&db), before);
    assert_eq!(before["operations"].len(), 1);
    assert_eq!(only(&before, "operations")["id"], text(&v2_id.0.to_string()));
}

// ---------------------------------------------------------------------------
// Acceptance row 9: failure injected after CAS => nothing committed.
// ---------------------------------------------------------------------------
#[test]
fn failure_after_cas_commits_nothing() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let operation_id = OperationId(Uuid::new_v4());
    let request = request(&fixture, operation_id, 0, TargetChangeV2::Set("q".into()));
    let before = dump(&db);

    let failpoint = || -> Result<(), EditServiceError> {
        Err(EditServiceError::Repository(
            OperationRepoError::InvalidStoredData("injected failure after CAS".into()),
        ))
    };
    let error = apply_edit_v2_with_failpoint(&db, &request, Some(&failpoint)).unwrap_err();
    assert!(format!("{error:?}").contains("injected failure after CAS"));

    assert_eq!(dump(&db), before);
    assert_eq!(only(&before, "segments")["edit_revision"], integer(0));
    assert_eq!(only(&before, "segments")["target_present"], integer(0));

    // The row is untouched, so the same request now succeeds normally.
    let outcome = apply_edit_v2(&db, &request).unwrap();
    assert!(applied(&outcome).changed);
    let after = dump(&db);
    assert_eq!(only(&after, "segments")["edit_revision"], integer(1));
    assert_eq!(only(&after, "segments")["target"], text("q"));
    assert_eq!(only(&after, "segments")["target_present"], integer(1));
    assert_eq!(after["operations"].len(), 1);
    assert_eq!(after["operation_changes"].len(), 1);
    assert_eq!(after["segment_revisions"].len(), 1);
}

// ---------------------------------------------------------------------------
// Durable rejections that mirror V1: empty patch and unknown segment.
// ---------------------------------------------------------------------------
#[test]
fn empty_patch_and_missing_segment_are_durable_rejections() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let before = dump(&db);

    let empty_id = OperationId(Uuid::new_v4());
    let empty = request(&fixture, empty_id, 0, TargetChangeV2::Keep);
    assert!(empty.patch.is_empty());
    let outcome = apply_edit_v2(&db, &empty).unwrap();
    assert_eq!(rejection_code(&outcome), "empty_patch");

    let missing_id = OperationId(Uuid::new_v4());
    let missing = EditSegmentRequestV2 {
        segment_id: Uuid::new_v4(),
        ..request(&fixture, missing_id, 0, TargetChangeV2::Set(String::new()))
    };
    let outcome = apply_edit_v2(&db, &missing).unwrap();
    assert_eq!(rejection_code(&outcome), "not_found");

    let after = dump(&db);
    assert_eq!(after["segments"], before["segments"]);
    assert!(after["segment_revisions"].is_empty());
    assert!(after["operation_changes"].is_empty());
    assert_eq!(after["operations"].len(), 2);
    for (request, code) in [(&empty, "empty_patch"), (&missing, "not_found")] {
        let row = after["operations"]
            .iter()
            .find(|row| row["id"] == text(&request.operation_id.0.to_string()))
            .unwrap();
        assert_eq!(row["request_schema"], integer(EDIT_REQUEST_SCHEMA_V2));
        assert_eq!(
            row["request_json"],
            text(&canonical_edit_request_json_v2(request).unwrap())
        );
        let stored: ApplyOutcome<EditReceiptV2> =
            serde_json::from_str(row["outcome_json"].trim_start_matches("text:")).unwrap();
        assert_eq!(rejection_code(&stored), code);
    }
}

// ---------------------------------------------------------------------------
// Draft acknowledgement uses the V2 draft primitive with a present-empty
// target, which the V1 primitive would refuse.
// ---------------------------------------------------------------------------
#[test]
fn present_empty_edit_acknowledges_its_own_draft_generation() {
    let db = Database::in_memory().unwrap();
    let fixture = seed(&db, "", false, 0);
    let operation_id = OperationId(Uuid::new_v4());
    let mut request = request(&fixture, operation_id, 0, TargetChangeV2::Set(String::new()));
    request.draft_key = Some(DraftKey {
        client_id: "desktop-a".into(),
        generation: 3,
    });
    let canonical = canonical_edit_request_json_v2(&request).unwrap();
    db.get()
        .unwrap()
        .execute(
            "INSERT INTO edit_drafts
             (client_id, project_id, segment_id, base_revision, generation, latest_target,
              latest_target_present, pending_operation_id, pending_generation,
              pending_request_json, state, error_code, updated_at)
             VALUES ('desktop-a', ?, ?, 0, 3, '', 1, ?, 3, ?, 'pending', NULL, 'now')",
            params![
                fixture.project.to_string(),
                fixture.segment.to_string(),
                operation_id.0.to_string(),
                canonical,
            ],
        )
        .unwrap();
    let before = dump(&db);
    assert_eq!(before["edit_drafts"].len(), 1);

    let outcome = apply_edit_v2(&db, &request).unwrap();
    assert!(applied(&outcome).changed);
    let after = dump(&db);
    assert!(
        after["edit_drafts"].is_empty(),
        "acknowledged draft must be removed: {:#?}",
        after["edit_drafts"]
    );
    assert_eq!(only(&after, "segments")["target_present"], integer(1));
}

// ---------------------------------------------------------------------------
// Canonical bytes: determinism, schema tag, and the frozen field order.
// ---------------------------------------------------------------------------
#[test]
fn canonical_v2_request_is_deterministic_and_tagged_schema_two() {
    let fixture = Fixture {
        project: Uuid::nil(),
        file: Uuid::nil(),
        segment: Uuid::parse_str("10000000-0000-4000-8000-000000000001").unwrap(),
    };
    let request = request(
        &fixture,
        OperationId(Uuid::new_v4()),
        7,
        TargetChangeV2::Set(String::new()),
    );
    let canonical = canonical_edit_request_json_v2(&request).unwrap();
    assert_eq!(
        canonical,
        "{\"request_schema\":2,\"kind\":\"edit_segment\",\"actor_id\":\"desktop:local\",\
         \"segment_id\":\"10000000-0000-4000-8000-000000000001\",\"expected_revision\":7,\
         \"patch\":{\"target\":{\"set\":\"\"},\"status\":\"keep\",\"notes\":\"keep\",\
         \"locked\":\"keep\",\"match_info\":\"keep\",\"voice\":\"keep\"},\"draft_key\":null}"
    );
    // The operation ID is not part of the canonical bytes.
    let other_id = EditSegmentRequestV2 {
        operation_id: OperationId(Uuid::new_v4()),
        ..request.clone()
    };
    assert_eq!(canonical_edit_request_json_v2(&other_id).unwrap(), canonical);
    assert_eq!(sha256(&canonical).len(), 64);
}

// ---------------------------------------------------------------------------
// Acceptance row 10: static fixtures decode → canonical → hash byte-identical.
// ---------------------------------------------------------------------------
const FIXTURE_SET_EMPTY: &str =
    include_str!("../../../../tests/fixtures/target-state/edit-v2-set-empty-request.json");
const FIXTURE_UNSET: &str =
    include_str!("../../../../tests/fixtures/target-state/edit-v2-unset-request.json");
const FIXTURE_RECEIPT: &str =
    include_str!("../../../../tests/fixtures/target-state/edit-v2-set-empty-receipt.json");

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestFixture {
    request: EditSegmentRequestV2,
    canonical: String,
    sha256: String,
}

#[test]
fn static_request_fixtures_hash_to_their_recorded_canonical_bytes() {
    for (name, raw) in [("set-empty", FIXTURE_SET_EMPTY), ("unset", FIXTURE_UNSET)] {
        let fixture: RequestFixture = serde_json::from_str(raw).unwrap();
        let canonical = canonical_edit_request_json_v2(&fixture.request).unwrap();
        assert_eq!(canonical, fixture.canonical, "{name}: canonical bytes");
        assert_eq!(sha256(&canonical), fixture.sha256, "{name}: sha256");
        let tagged: serde_json::Value = serde_json::from_str(&canonical).unwrap();
        assert_eq!(tagged["request_schema"], serde_json::json!(2), "{name}");
        assert_eq!(tagged["kind"], serde_json::json!("edit_segment"), "{name}");
    }
    let set_empty: RequestFixture = serde_json::from_str(FIXTURE_SET_EMPTY).unwrap();
    assert!(matches!(
        set_empty.request.patch.target,
        TargetChangeV2::Set(ref text) if text.is_empty()
    ));
    let unset: RequestFixture = serde_json::from_str(FIXTURE_UNSET).unwrap();
    assert!(matches!(unset.request.patch.target, TargetChangeV2::Unset));
}

#[test]
fn static_receipt_fixture_round_trips_strictly() {
    let outcome: ApplyOutcome<EditReceiptV2> = serde_json::from_str(FIXTURE_RECEIPT).unwrap();
    let receipt = applied(&outcome);
    assert!(receipt.changed);
    assert!(receipt.segment.target_present);
    assert_eq!(receipt.segment.target, "");
    assert_eq!(
        serde_json::to_value(&outcome).unwrap(),
        serde_json::from_str::<serde_json::Value>(FIXTURE_RECEIPT).unwrap()
    );
}
