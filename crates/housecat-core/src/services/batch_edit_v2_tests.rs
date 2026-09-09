//! Acceptance tests for the schema-2 batch, grid, undo and recovery services
//! (packet L02-07).
//!
//! Every behavioural test captures `SELECT *` dumps of the durable tables
//! before and after the call and asserts the surviving state against those
//! dumps, not only against the service's return value.

use std::cell::Cell;
use std::collections::BTreeMap;

use rusqlite::params;
use uuid::Uuid;

use super::{
    acknowledge_batch_operation, apply_grid_propagation_v2, apply_grid_propagation_v2_with_failpoints,
    apply_segment_batch, apply_segment_batch_v2, apply_segment_batch_v2_with_failpoints,
    canonical_batch_request_json_v2, canonical_grid_request_json_v2,
    canonical_undo_request_json_v2, discover_batch_recovery, grid_v2_envelope,
    resume_batch_operation, resume_batch_operation_v2, stage_operation, undo_segment_batch,
    undo_segment_batch_v2,
    BatchFailPoints, StageResult, BATCH_OPERATION_KIND, BATCH_REQUEST_SCHEMA_V2,
    GRID_OPERATION_KIND, UNDO_OPERATION_KIND,
};
use crate::db::{Database, OperationRepoError, OperationRepository};
use crate::models::{
    AcknowledgeBatchOperationRequest, ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceiptV2,
    BatchSegmentEditRequest, BatchSegmentEditRequestV2, BatchSegmentPatch, BatchSegmentPatchV2,
    DiscoverBatchRecoveryRequest, EditSegmentRequestV2, FieldChange, GridPropagationGroupV2,
    GridPropagationRequestV2, GridPropagationTargetV2, NoteType, OperationId,
    RecoverableBatchOperation, RecoverableBatchOperationV2, RecoverableBatchRequest,
    RecoverableBatchRequestV2, RecoveredUndoState,
    ResumeBatchOperationRequest, ResumedBatchOutcome, RevisionToken, SegmentNote, SegmentPatch,
    SegmentPatchV2,
    SegmentSnapshotV2, SegmentStatus, TargetChangeV2, UndoSegmentBatchRequest,
    UndoSegmentBatchRequestV2,
};
use crate::services::edit::{apply_edit_v2, sha256, EditServiceError};

const ACTOR: &str = "desktop:local";
const SOURCE: &str = "Same source";

type Row = BTreeMap<String, String>;
type Dump = BTreeMap<&'static str, Vec<Row>>;

/// Deterministic identities so two databases seeded the same way produce
/// comparable dumps.
#[derive(Clone, Copy)]
struct Ids {
    project: Uuid,
    file: Uuid,
    donor: Uuid,
    a: Uuid,
    b: Uuid,
    c: Uuid,
}

impl Ids {
    fn random() -> Self {
        Self {
            project: Uuid::new_v4(),
            file: Uuid::new_v4(),
            donor: Uuid::new_v4(),
            a: Uuid::new_v4(),
            b: Uuid::new_v4(),
            c: Uuid::new_v4(),
        }
    }
}

/// Donor `("x",1)` rev 1; A absent `("",0)` rev 0; B present-empty `("",1)`
/// rev 3; C present text `("y",1)` rev 2. All share one normalized source.
fn seed_with(db: &Database, ids: Ids) -> Ids {
    let conn = db.get().unwrap();
    conn.execute(
        "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
         VALUES (?,'Batch V2','en','fr','.','{}')",
        [ids.project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_files (id,project_id,filename,format,relative_path)
         VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
        params![ids.file.to_string(), ids.project.to_string()],
    )
    .unwrap();
    let rows: [(Uuid, i64, &str, bool, &str, i64); 4] = [
        (ids.donor, 0, "x", true, "reviewed", 1),
        (ids.a, 1, "", false, "draft", 0),
        (ids.b, 2, "", true, "draft", 3),
        (ids.c, 3, "y", true, "translated", 2),
    ];
    for (id, idx, target, present, status, revision) in rows {
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,?,?,?,?,?,'[]','{}',?)",
            params![
                id.to_string(),
                ids.file.to_string(),
                ids.project.to_string(),
                idx,
                SOURCE,
                target,
                present,
                status,
                revision,
            ],
        )
        .unwrap();
    }
    ids
}

fn seed(db: &Database) -> Ids {
    seed_with(db, Ids::random())
}

fn actor() -> ActorId {
    ActorId(ACTOR.to_string())
}

fn target(ids: &Ids, segment_id: Uuid, expected_revision: i64) -> GridPropagationTargetV2 {
    GridPropagationTargetV2 {
        file_id: ids.file,
        segment_id,
        expected_revision: RevisionToken(expected_revision),
    }
}

/// One donor group filling A, B and C.
fn grid_request(ids: &Ids, operation_id: OperationId) -> GridPropagationRequestV2 {
    GridPropagationRequestV2 {
        operation_id,
        actor_id: actor(),
        project_id: ids.project,
        scope_file_id: None,
        groups: vec![GridPropagationGroupV2 {
            donor_file_id: ids.file,
            donor_segment_id: ids.donor,
            donor_expected_revision: RevisionToken(1),
            donor_expected_source: SOURCE.to_string(),
            targets: vec![
                target(ids, ids.a, 0),
                target(ids, ids.b, 3),
                target(ids, ids.c, 2),
            ],
        }],
    }
}

fn v2_patch(text: &str) -> SegmentPatchV2 {
    SegmentPatchV2 {
        target: TargetChangeV2::Set(text.to_string()),
        status: FieldChange::Set(SegmentStatus::Draft),
        ..SegmentPatchV2::default()
    }
}

/// Direct V2 propagation of the donor text onto A (absent) and B
/// (present-empty). A direct batch is an explicit per-target edit, so unlike
/// the grid it overwrites a present-empty target.
fn direct_request(ids: &Ids, operation_id: OperationId) -> BatchSegmentEditRequestV2 {
    BatchSegmentEditRequestV2 {
        operation_id,
        actor_id: actor(),
        intent: BatchEditIntent::Propagation {
            source_segment_id: ids.donor,
            source_expected_revision: RevisionToken(1),
            scope_file_id: Some(ids.file),
        },
        project_id: ids.project,
        changes: vec![
            BatchSegmentPatchV2 {
                segment_id: ids.a,
                expected_revision: RevisionToken(0),
                patch: v2_patch("x"),
            },
            BatchSegmentPatchV2 {
                segment_id: ids.b,
                expected_revision: RevisionToken(3),
                patch: v2_patch("x"),
            },
        ],
    }
}

/// Schema-1 direct propagation of the donor text onto C only (the only
/// target the schema-1 planner can represent in this fixture).
fn v1_direct_request(ids: &Ids, operation_id: OperationId) -> BatchSegmentEditRequest {
    BatchSegmentEditRequest {
        operation_id,
        actor_id: actor(),
        intent: BatchEditIntent::Propagation {
            source_segment_id: ids.donor,
            source_expected_revision: RevisionToken(1),
            scope_file_id: Some(ids.file),
        },
        project_id: ids.project,
        changes: vec![BatchSegmentPatch {
            segment_id: ids.c,
            expected_revision: RevisionToken(2),
            patch: SegmentPatch {
                target: FieldChange::Set("x".to_string()),
                status: FieldChange::Set(SegmentStatus::Draft),
                ..SegmentPatch::default()
            },
        }],
    }
}

fn undo_request(ids: &Ids, operation_id: OperationId, original: OperationId) -> UndoSegmentBatchRequestV2 {
    UndoSegmentBatchRequestV2 {
        operation_id,
        actor_id: actor(),
        project_id: ids.project,
        original_operation_id: original,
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
            "operation_dispatches",
            "SELECT * FROM operation_dispatches ORDER BY operation_id",
        ),
        (
            "edit_drafts",
            "SELECT * FROM edit_drafts ORDER BY client_id, segment_id",
        ),
    ]
    .into_iter()
    .map(|(name, query)| (name, table_rows(db, query)))
    .collect()
}

/// A dump with the volatile columns removed so two databases that took
/// different paths to the same durable outcome compare equal.
fn normalized(dump: &Dump) -> Dump {
    const VOLATILE: [&str; 6] = [
        "modified_at",
        "created_at",
        "committed_at",
        "completed_at",
        "acknowledged_at",
        "updated_at",
    ];
    dump.iter()
        .map(|(table, rows)| {
            let rows = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .filter(|(column, _)| {
                            !VOLATILE.contains(&column.as_str())
                                && !(*table == "segment_revisions" && column.as_str() == "id")
                        })
                        .map(|(column, value)| (column.clone(), value.clone()))
                        .collect()
                })
                .collect();
            (*table, rows)
        })
        .collect()
}

fn text(value: &str) -> String {
    format!("text:{value}")
}

fn integer(value: i64) -> String {
    format!("integer:{value}")
}

fn row_by<'a>(rows: &'a [Row], column: &str, value: &str) -> &'a Row {
    rows.iter()
        .find(|row| row[column] == text(value))
        .unwrap_or_else(|| panic!("no row with {column} = {value}: {rows:#?}"))
}

fn segment_row<'a>(dump: &'a Dump, id: Uuid) -> &'a Row {
    row_by(&dump["segments"], "id", &id.to_string())
}

fn operation_row<'a>(dump: &'a Dump, id: OperationId) -> &'a Row {
    row_by(&dump["operations"], "id", &id.0.to_string())
}

fn dispatch_row<'a>(dump: &'a Dump, id: OperationId) -> &'a Row {
    row_by(&dump["operation_dispatches"], "operation_id", &id.0.to_string())
}

fn rows_for<'a>(dump: &'a Dump, table: &str, id: OperationId) -> Vec<&'a Row> {
    dump[table]
        .iter()
        .filter(|row| row["operation_id"] == text(&id.0.to_string()))
        .collect()
}

fn snapshot_v2(db: &Database, id: Uuid) -> SegmentSnapshotV2 {
    OperationRepository::new(&db.get().unwrap())
        .load_segment_snapshot_v2(id)
        .unwrap()
        .unwrap()
}

fn applied(outcome: &ApplyOutcome<BatchEditReceiptV2>) -> &BatchEditReceiptV2 {
    match outcome {
        ApplyOutcome::Applied { value, .. } => value,
        other => panic!("expected applied outcome, got {other:?}"),
    }
}

fn rejection_code<T: std::fmt::Debug>(outcome: &ApplyOutcome<T>) -> &str {
    match outcome {
        ApplyOutcome::Rejected { code, .. } => code,
        other => panic!("expected rejection, got {other:?}"),
    }
}

fn conflict_ids<T: std::fmt::Debug>(outcome: &ApplyOutcome<T>) -> &[Uuid] {
    match outcome {
        ApplyOutcome::Conflict { entity_ids } => entity_ids,
        other => panic!("expected conflict, got {other:?}"),
    }
}

fn json<T: serde::Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

/// Stage a schema-1 direct batch exactly as `apply_segment_batch` does.
fn stage_direct_v1(db: &Database, request: &BatchSegmentEditRequest) -> StageResult {
    let canonical = super::CanonicalBatchRequest {
        request_schema: super::BATCH_REQUEST_SCHEMA,
        kind: BATCH_OPERATION_KIND.to_string(),
        actor_id: request.actor_id.clone(),
        intent: request.intent.clone(),
        project_id: request.project_id,
        changes: request.changes.clone(),
    };
    let operation = super::operation_envelope(
        request.operation_id,
        request.actor_id.clone(),
        BATCH_OPERATION_KIND,
        super::BATCH_REQUEST_SCHEMA,
        serde_json::to_string(&canonical).unwrap(),
    );
    stage_operation(
        db,
        request.project_id,
        &operation,
        &super::CanonicalKnownRequest::Direct(canonical),
    )
    .unwrap()
}

fn stage_grid(db: &Database, request: &GridPropagationRequestV2) -> StageResult {
    let (operation, known) = grid_v2_envelope(request).unwrap();
    stage_operation(db, request.project_id, &operation, &known).unwrap()
}

fn discover(db: &Database, ids: &Ids) -> crate::models::BatchRecoveryState {
    discover_batch_recovery(
        db,
        &DiscoverBatchRecoveryRequest {
            project_id: ids.project,
            actor_id: actor(),
        },
    )
    .unwrap()
}

fn resume(db: &Database, ids: &Ids, operation_id: OperationId) -> ApplyOutcome<BatchEditReceiptV2> {
    let request = ResumeBatchOperationRequest {
        operation_id,
        project_id: ids.project,
        actor_id: actor(),
    };
    // The schema-1 resume surface cannot carry presence and refuses the
    // schema-2 dispatch before planning anything.
    let before = dump(db);
    assert!(resume_batch_operation(db, &request).is_err());
    assert_eq!(dump(db), before);
    let outcome = resume_batch_operation_v2(db, &request).unwrap();
    // The tagged wire says which schema came back; re-decoding the public
    // value proves the presence field is on it.
    let tagged = json(&outcome);
    assert_eq!(tagged["schema"], serde_json::json!("v2"));
    match outcome {
        ResumedBatchOutcome::V2(outcome) => serde_json::from_value(json(&outcome)).unwrap(),
        ResumedBatchOutcome::V1(other) => panic!("schema-1 outcome for a schema-2 dispatch: {other:?}"),
    }
}

fn ack(db: &Database, ids: &Ids, operation_id: OperationId) -> Result<String, EditServiceError> {
    acknowledge_batch_operation(
        db,
        &AcknowledgeBatchOperationRequest {
            operation_id,
            project_id: ids.project,
            actor_id: actor(),
        },
    )
    .map(|acknowledged| acknowledged.acknowledged_at)
}

fn injected_failure() -> Result<(), EditServiceError> {
    Err(EditServiceError::Repository(
        OperationRepoError::InvalidStoredData("injected failure".into()),
    ))
}

// ---------------------------------------------------------------------------
// Acceptance row 1: donor ("x",1); A ("",0) filled; B ("",1) protected;
// C ("y",1) untouched; one operation row at schema 2.
// ---------------------------------------------------------------------------
#[test]
fn grid_v2_fills_only_absent_recipients_and_protects_present_empty() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let before = dump(&db);
    let operation_id = OperationId(Uuid::new_v4());
    let request = grid_request(&ids, operation_id);
    let a_before = snapshot_v2(&db, ids.a);
    let b_before = snapshot_v2(&db, ids.b);
    let c_before = snapshot_v2(&db, ids.c);

    let outcome = apply_grid_propagation_v2(&db, &request).unwrap();

    let receipt = applied(&outcome);
    assert_eq!(receipt.changes.len(), 3);
    let [a, b, c] = receipt.changes.as_slice() else {
        panic!()
    };
    assert_eq!((a.segment_id, a.changed), (ids.a, true));
    assert_eq!((b.segment_id, b.changed), (ids.b, false));
    assert_eq!((c.segment_id, c.changed), (ids.c, false));
    assert_eq!(json(&a.before), json(&a_before));
    assert_eq!(a.after.target, "x");
    assert!(a.after.target_present);
    assert_eq!(a.after.revision, RevisionToken(1));
    assert_eq!(a.after.status, SegmentStatus::Draft);
    assert_eq!(a.after.modified_by.as_deref(), Some(ACTOR));
    assert_eq!(json(&b.before), json(&b_before));
    assert_eq!(json(&b.after), json(&b_before));
    assert_eq!(json(&c.before), json(&c_before));
    assert_eq!(json(&c.after), json(&c_before));

    let after = dump(&db);
    // Segments: only A changed, and only in the columns the fill may touch.
    let a_row = segment_row(&after, ids.a);
    assert_eq!(a_row["target"], text("x"));
    assert_eq!(a_row["target_present"], integer(1));
    assert_eq!(a_row["edit_revision"], integer(1));
    assert_eq!(a_row["status"], text("draft"));
    assert_eq!(a_row["modified_by"], text(ACTOR));
    assert_eq!(segment_row(&after, ids.b), segment_row(&before, ids.b));
    assert_eq!(segment_row(&after, ids.c), segment_row(&before, ids.c));
    assert_eq!(segment_row(&after, ids.donor), segment_row(&before, ids.donor));
    // Exactly one operation row, tagged schema 2 with the canonical bytes.
    assert_eq!(after["operations"].len(), 1);
    let operation = operation_row(&after, operation_id);
    let canonical = canonical_grid_request_json_v2(&request).unwrap();
    assert_eq!(operation["kind"], text(GRID_OPERATION_KIND));
    assert_eq!(operation["request_schema"], integer(BATCH_REQUEST_SCHEMA_V2));
    assert_eq!(operation["request_json"], text(&canonical));
    assert_eq!(operation["request_sha256"], text(&sha256(&canonical)));
    assert_eq!(
        operation["outcome_json"],
        text(&serde_json::to_string(&outcome).unwrap())
    );
    // One change row for A carrying schema-2 snapshots with presence.
    let changes = rows_for(&after, "operation_changes", operation_id);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["entity_id"], text(&ids.a.to_string()));
    assert_eq!(changes[0]["before_revision"], integer(0));
    assert_eq!(changes[0]["after_revision"], integer(1));
    assert_eq!(
        changes[0]["before_json"],
        text(&serde_json::to_string(&a.before).unwrap())
    );
    assert_eq!(
        changes[0]["after_json"],
        text(&serde_json::to_string(&a.after).unwrap())
    );
    assert!(changes[0]["after_json"].contains("\"target_present\":true"));
    // One revision row for A with explicit presence; none for B or C.
    let revisions = rows_for(&after, "segment_revisions", operation_id);
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0]["segment_id"], text(&ids.a.to_string()));
    assert_eq!(revisions[0]["target_text"], text("x"));
    assert_eq!(revisions[0]["target_present"], integer(1));
    assert_eq!(revisions[0]["edit_revision"], integer(1));
    // The dispatch is completed at schema 2.
    let dispatch = dispatch_row(&after, operation_id);
    assert_eq!(dispatch["state"], text("completed"));
    assert_eq!(dispatch["request_schema"], integer(2));
    assert_eq!(dispatch["acknowledged_at"], "null");

    // An exact retry replays the stored outcome without new rows.
    let retry = apply_grid_propagation_v2(&db, &request).unwrap();
    assert_eq!(
        serde_json::to_string(&retry).unwrap(),
        serde_json::to_string(&outcome).unwrap()
    );
    assert_eq!(dump(&db), after);
}

// ---------------------------------------------------------------------------
// Acceptance row 2: donor ("",1) or ("",0) => durable donor_not_present.
// ---------------------------------------------------------------------------
#[test]
fn grid_v2_rejects_a_donor_that_is_not_present_and_nonempty() {
    for (donor_target, donor_present) in [("", true), ("", false)] {
        let db = Database::in_memory().unwrap();
        let ids = seed(&db);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target=?, target_present=? WHERE id=?",
                params![donor_target, donor_present, ids.donor.to_string()],
            )
            .unwrap();
        let before = dump(&db);
        let operation_id = OperationId(Uuid::new_v4());

        let outcome = apply_grid_propagation_v2(&db, &grid_request(&ids, operation_id)).unwrap();

        assert_eq!(rejection_code(&outcome), "donor_not_present", "{donor_present}");
        let after = dump(&db);
        assert_eq!(after["segments"], before["segments"]);
        assert_eq!(after["segment_revisions"], before["segment_revisions"]);
        assert!(rows_for(&after, "operation_changes", operation_id).is_empty());
        // The rejection is durable: an operation row and a completed dispatch.
        let operation = operation_row(&after, operation_id);
        assert_eq!(operation["request_schema"], integer(2));
        assert_eq!(
            operation["outcome_json"],
            text(&serde_json::to_string(&outcome).unwrap())
        );
        assert_eq!(dispatch_row(&after, operation_id)["state"], text("completed"));
        let retry = apply_grid_propagation_v2(&db, &grid_request(&ids, operation_id)).unwrap();
        assert_eq!(json(&retry), json(&outcome));
    }
}

// ---------------------------------------------------------------------------
// Acceptance row 3: a stale recipient revision is a durable Conflict naming
// that id, with no mutation and no projection of any other row. The
// projection failpoint sits after the revision preflight and before the
// first schema-2 snapshot load; in the stale case it is never reached.
// ---------------------------------------------------------------------------
#[test]
fn grid_v2_stale_recipient_revision_conflicts_before_any_projection() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    db.get()
        .unwrap()
        .execute(
            "UPDATE segments SET edit_revision=5 WHERE id=?",
            [ids.c.to_string()],
        )
        .unwrap();
    let before = dump(&db);
    let operation_id = OperationId(Uuid::new_v4());
    let projections = Cell::new(0u32);
    let count_projection = || -> Result<(), EditServiceError> {
        projections.set(projections.get() + 1);
        Ok(())
    };

    let outcome = apply_grid_propagation_v2_with_failpoints(
        &db,
        &grid_request(&ids, operation_id),
        BatchFailPoints {
            before_projection: Some(&count_projection),
            after_cas: None,
        },
    )
    .unwrap();

    assert_eq!(conflict_ids(&outcome), [ids.c]);
    assert_eq!(projections.get(), 0, "conflict must precede projection");
    let after = dump(&db);
    assert_eq!(after["segments"], before["segments"]);
    assert_eq!(after["segment_revisions"], before["segment_revisions"]);
    assert!(rows_for(&after, "operation_changes", operation_id).is_empty());
    assert_eq!(
        operation_row(&after, operation_id)["outcome_json"],
        text(&serde_json::to_string(&outcome).unwrap())
    );
    assert_eq!(dispatch_row(&after, operation_id)["state"], text("completed"));

    // The healthy path does project, exactly once, after every revision was
    // compared.
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    projections.set(0);
    let outcome = apply_grid_propagation_v2_with_failpoints(
        &db,
        &grid_request(&ids, OperationId(Uuid::new_v4())),
        BatchFailPoints {
            before_projection: Some(&count_projection),
            after_cas: None,
        },
    )
    .unwrap();
    applied(&outcome);
    assert_eq!(projections.get(), 1);
}

// ---------------------------------------------------------------------------
// Acceptance row 4: schema-1 original O1, schema-2 undo restores O1's lifted
// before-state and records a schema-2 receipt and history.
// ---------------------------------------------------------------------------
#[test]
fn undo_v2_of_a_v1_original_restores_its_lifted_before_state_with_a_v2_receipt() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    // Make C's schema-1 before-state an empty target: lifted, that is absent.
    db.get()
        .unwrap()
        .execute(
            "UPDATE segments SET target='', target_present=0, notes=? WHERE id=?",
            params![
                serde_json::to_string(&vec![SegmentNote::new(
                    "keep me".to_string(),
                    NoteType::Instruction
                )])
                .unwrap(),
                ids.c.to_string()
            ],
        )
        .unwrap();
    let c_original = snapshot_v2(&db, ids.c);
    let before_propagation = dump(&db);
    let original_id = OperationId(Uuid::new_v4());
    let v1_outcome = apply_segment_batch(&db, &v1_direct_request(&ids, original_id)).unwrap();
    assert!(matches!(v1_outcome, ApplyOutcome::Applied { .. }));
    let c_propagated = snapshot_v2(&db, ids.c);
    assert_eq!((c_propagated.target.as_str(), c_propagated.target_present), ("x", true));
    let after_propagation = dump(&db);

    let undo_id = OperationId(Uuid::new_v4());
    let request = undo_request(&ids, undo_id, original_id);
    let outcome = undo_segment_batch_v2(&db, &request).unwrap();

    let receipt = applied(&outcome);
    assert_eq!(receipt.changes.len(), 1);
    let change = &receipt.changes[0];
    assert!(change.changed);
    assert_eq!(change.segment_id, ids.c);
    // The undo's before is the lifted schema-1 after; its after is the lifted
    // schema-1 before at the next revision.
    assert_eq!(json(&change.before), json(&c_propagated));
    assert_eq!(change.after.target, "");
    assert!(!change.after.target_present);
    assert_eq!(change.after.revision, RevisionToken(4));
    assert_eq!(change.after.status, c_original.status);
    assert_eq!(json(&change.after.notes), json(&c_original.notes));
    assert_eq!(change.after.modified_by.as_deref(), Some(ACTOR));

    let after = dump(&db);
    let c_row = segment_row(&after, ids.c);
    let c_before_row = segment_row(&before_propagation, ids.c);
    for (column, value) in c_before_row {
        match column.as_str() {
            "edit_revision" => assert_eq!(c_row[column], integer(4)),
            "modified_by" => assert_eq!(c_row[column], text(ACTOR)),
            "modified_at" => {}
            _ => assert_eq!(&c_row[column], value, "segments.{column} restored"),
        }
    }
    assert_eq!(segment_row(&after, ids.a), segment_row(&before_propagation, ids.a));
    assert_eq!(segment_row(&after, ids.b), segment_row(&before_propagation, ids.b));
    let operation = operation_row(&after, undo_id);
    let canonical = canonical_undo_request_json_v2(&request).unwrap();
    assert_eq!(operation["kind"], text(UNDO_OPERATION_KIND));
    assert_eq!(operation["request_schema"], integer(2));
    assert_eq!(operation["request_json"], text(&canonical));
    assert_eq!(operation["request_sha256"], text(&sha256(&canonical)));
    let changes = rows_for(&after, "operation_changes", undo_id);
    assert_eq!(changes.len(), 1);
    assert!(changes[0]["before_json"].contains("\"target_present\":true"));
    assert!(changes[0]["after_json"].contains("\"target_present\":false"));
    assert_eq!(
        changes[0]["after_json"],
        text(&serde_json::to_string(&change.after).unwrap())
    );
    let revisions = rows_for(&after, "segment_revisions", undo_id);
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0]["target_text"], text(""));
    assert_eq!(revisions[0]["target_present"], integer(0));
    assert_eq!(revisions[0]["edit_revision"], integer(4));
    assert_eq!(dispatch_row(&after, undo_id)["request_schema"], integer(2));
    // The original's rows are untouched by the undo.
    assert_eq!(
        rows_for(&after, "operation_changes", original_id),
        rows_for(&after_propagation, "operation_changes", original_id)
    );
    assert_eq!(operation_row(&after, original_id), operation_row(&after_propagation, original_id));

    // Discovery reports the schema-1 propagation as undone by the schema-2 undo.
    let recovery = discover(&db, &ids);
    let latest = recovery.latest_propagation.expect("schema-1 latest propagation");
    assert_eq!(latest.operation_id, original_id);
    assert!(matches!(
        latest.undo_state,
        RecoveredUndoState::Undone { undo_operation_id } if undo_operation_id == undo_id
    ));
    assert!(recovery.latest_propagation_v2.is_none());

    // A second undo of the same original is a conflict with zero writes.
    let second = undo_segment_batch_v2(&db, &undo_request(&ids, OperationId(Uuid::new_v4()), original_id)).unwrap();
    assert_eq!(conflict_ids(&second), [ids.c]);
    assert_eq!(dump(&db)["segments"], after["segments"]);
}

// ---------------------------------------------------------------------------
// Acceptance row 5: schema-2 original O2 that made targets present, then a
// schema-2 undo returns them to their exact prior pairs: A back to ("",0),
// B back to ("",1). Schema 1 could restore neither exactly.
// ---------------------------------------------------------------------------
#[test]
fn undo_v2_of_a_v2_original_restores_exact_presence_pairs() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let before_propagation = dump(&db);
    let original_id = OperationId(Uuid::new_v4());
    let original_request = direct_request(&ids, original_id);
    let original = apply_segment_batch_v2(&db, &original_request).unwrap();
    let original_receipt = applied(&original);
    assert!(original_receipt.changes.iter().all(|change| change.changed));
    for id in [ids.a, ids.b] {
        let snapshot = snapshot_v2(&db, id);
        assert_eq!((snapshot.target.as_str(), snapshot.target_present), ("x", true));
    }
    assert_eq!(snapshot_v2(&db, ids.a).revision, RevisionToken(1));
    assert_eq!(snapshot_v2(&db, ids.b).revision, RevisionToken(4));
    let after_propagation = dump(&db);
    assert_eq!(operation_row(&after_propagation, original_id)["request_schema"], integer(2));
    assert_eq!(
        operation_row(&after_propagation, original_id)["request_json"],
        text(&canonical_batch_request_json_v2(&original_request).unwrap())
    );

    let undo_id = OperationId(Uuid::new_v4());
    let outcome = undo_segment_batch_v2(&db, &undo_request(&ids, undo_id, original_id)).unwrap();

    let receipt = applied(&outcome);
    assert_eq!(receipt.changes.len(), 2);
    let [a, b] = receipt.changes.as_slice() else {
        panic!()
    };
    assert_eq!((a.after.target.as_str(), a.after.target_present, a.after.revision), ("", false, RevisionToken(2)));
    assert_eq!((b.after.target.as_str(), b.after.target_present, b.after.revision), ("", true, RevisionToken(5)));
    assert_eq!(json(&a.before), json(&original_receipt.changes[0].after));
    assert_eq!(json(&b.before), json(&original_receipt.changes[1].after));

    let after = dump(&db);
    for (id, revision) in [(ids.a, 2), (ids.b, 5)] {
        let row = segment_row(&after, id);
        let original_row = segment_row(&before_propagation, id);
        for (column, value) in original_row {
            match column.as_str() {
                "edit_revision" => assert_eq!(row[column], integer(revision)),
                "modified_by" => assert_eq!(row[column], text(ACTOR)),
                "modified_at" => {}
                _ => assert_eq!(&row[column], value, "segments.{column} restored for {id}"),
            }
        }
    }
    assert_eq!(segment_row(&after, ids.a)["target_present"], integer(0));
    assert_eq!(segment_row(&after, ids.b)["target_present"], integer(1));
    let revisions = rows_for(&after, "segment_revisions", undo_id);
    assert_eq!(revisions.len(), 2);
    assert_eq!(row_by(&after["segment_revisions"], "operation_id", &undo_id.0.to_string())["operation_id"], text(&undo_id.0.to_string()));
    let a_revision = revisions.iter().find(|row| row["segment_id"] == text(&ids.a.to_string())).unwrap();
    let b_revision = revisions.iter().find(|row| row["segment_id"] == text(&ids.b.to_string())).unwrap();
    assert_eq!((a_revision["target_text"].as_str(), a_revision["target_present"].as_str()), ("text:", "integer:0"));
    assert_eq!((b_revision["target_text"].as_str(), b_revision["target_present"].as_str()), ("text:", "integer:1"));
    let changes = rows_for(&after, "operation_changes", undo_id);
    assert_eq!(changes.len(), 2);
    assert!(changes[0]["after_json"].contains("\"target_present\":false"));
    assert!(changes[1]["after_json"].contains("\"target_present\":true"));
    assert_eq!(operation_row(&after, undo_id)["request_schema"], integer(2));

    let recovery = discover(&db, &ids);
    assert!(recovery.latest_propagation.is_none());
    let latest = recovery.latest_propagation_v2.expect("schema-2 latest propagation");
    assert_eq!(latest.operation_id, original_id);
    assert_eq!(json(&latest.receipt), json(original_receipt));
    assert!(matches!(
        latest.undo_state,
        RecoveredUndoState::Undone { undo_operation_id } if undo_operation_id == undo_id
    ));
}

// ---------------------------------------------------------------------------
// Acceptance row 6: a schema-1 undo naming a schema-2 original is rejected
// before staging with zero writes. The L02-05C preflight names this
// `original_schema_unsupported`; the packet's `legacy_state_unrepresentable`
// is the code for a live present-empty row, which is a different guard.
// ---------------------------------------------------------------------------
#[test]
fn v1_undo_naming_a_v2_original_is_an_unstaged_rejection_with_zero_writes() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let original_id = OperationId(Uuid::new_v4());
    applied(&apply_grid_propagation_v2(&db, &grid_request(&ids, original_id)).unwrap());
    let before = dump(&db);
    let undo_id = OperationId(Uuid::new_v4());

    let outcome = undo_segment_batch(
        &db,
        &UndoSegmentBatchRequest {
            operation_id: undo_id,
            actor_id: actor(),
            project_id: ids.project,
            original_operation_id: original_id,
        },
    )
    .unwrap();

    assert_eq!(rejection_code(&outcome), "original_schema_unsupported");
    assert_eq!(dump(&db), before);
    assert!(before["operations"].iter().all(|row| row["id"] != text(&undo_id.0.to_string())));
    assert!(before["operation_dispatches"]
        .iter()
        .all(|row| row["operation_id"] != text(&undo_id.0.to_string())));
}

// ---------------------------------------------------------------------------
// Acceptance row 7: a pending schema-2 grid dispatch resumes to the same
// durable outcome as an uninterrupted call; a second resume is idempotent.
// ---------------------------------------------------------------------------
#[test]
fn pending_v2_grid_dispatch_resumes_to_the_uninterrupted_outcome_idempotently() {
    let ids = Ids::random();
    let operation_id = OperationId(Uuid::new_v4());

    let uninterrupted = Database::in_memory().unwrap();
    seed_with(&uninterrupted, ids);
    let expected = apply_grid_propagation_v2(&uninterrupted, &grid_request(&ids, operation_id)).unwrap();
    let expected_dump = normalized(&dump(&uninterrupted));

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("grid-v2-recovery.db");
    let db = Database::new(path.clone()).unwrap();
    seed_with(&db, ids);
    assert!(matches!(stage_grid(&db, &grid_request(&ids, operation_id)), StageResult::Pending));
    let staged = dump(&db);
    assert_eq!(dispatch_row(&staged, operation_id)["state"], text("pending"));
    assert_eq!(dispatch_row(&staged, operation_id)["request_schema"], integer(2));
    drop(db);

    let reopened = Database::new(path.clone()).unwrap();
    assert_eq!(dump(&reopened), staged, "reopen admits the pending schema-2 dispatch unchanged");
    let pending = discover(&reopened, &ids);
    assert!(pending.unacknowledged.is_empty());
    assert!(matches!(
        pending.unacknowledged_v2.as_slice(),
        [RecoverableBatchOperationV2::Pending { operation_id: id, request: RecoverableBatchRequestV2::Grid(request) }]
            if *id == operation_id && json(request) == json(&grid_request(&ids, operation_id))
    ));

    let first = resume(&reopened, &ids, operation_id);
    assert_eq!(json(&first), json(&expected));
    assert_eq!(normalized(&dump(&reopened)), expected_dump);

    let after_first = dump(&reopened);
    let second = resume(&reopened, &ids, operation_id);
    assert_eq!(serde_json::to_string(&second).unwrap(), serde_json::to_string(&first).unwrap());
    assert_eq!(dump(&reopened), after_first);

    let completed = discover(&reopened, &ids);
    assert!(completed.unacknowledged.is_empty());
    assert!(matches!(
        completed.unacknowledged_v2.as_slice(),
        [RecoverableBatchOperationV2::Completed { operation_id: id, outcome, request: RecoverableBatchRequestV2::Grid(_) }]
            if *id == operation_id && json(outcome) == json(&first)
    ));
    let latest = completed.latest_propagation_v2.expect("schema-2 propagation");
    assert_eq!(latest.operation_id, operation_id);
    assert!(matches!(latest.undo_state, RecoveredUndoState::Ready));
    assert_eq!(latest.targets.len(), 3);
    assert_eq!(latest.donors.len(), 1);
}

// ---------------------------------------------------------------------------
// Fault corpus: identity tampering of a schema-2 dispatch or operation row
// fails closed everywhere (retry, discovery, resume, acknowledgement) with no
// mutation.
// ---------------------------------------------------------------------------
#[test]
fn v2_dispatch_identity_tampering_fails_closed_without_mutation() {
    for tamper in [
        "dispatch_project",
        "dispatch_kind",
        "dispatch_schema_to_v1",
        "dispatch_hash",
        "dispatch_json",
        "operation_schema_to_v1",
        "operation_kind",
    ] {
        let db = Database::in_memory().unwrap();
        let ids = seed(&db);
        let other = seed(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let request = grid_request(&ids, operation_id);
        applied(&apply_grid_propagation_v2(&db, &request).unwrap());
        let conn = db.get().unwrap();
        let id = operation_id.0.to_string();
        match tamper {
            "dispatch_project" => conn.execute(
                "UPDATE operation_dispatches SET project_id=? WHERE operation_id=?",
                params![other.project.to_string(), id],
            ),
            "dispatch_kind" => conn.execute(
                "UPDATE operation_dispatches SET kind=? WHERE operation_id=?",
                params![BATCH_OPERATION_KIND, id],
            ),
            "dispatch_schema_to_v1" => conn.execute(
                "UPDATE operation_dispatches SET request_schema=1 WHERE operation_id=?",
                [id],
            ),
            "dispatch_hash" => conn.execute(
                "UPDATE operation_dispatches SET request_sha256='corrupt' WHERE operation_id=?",
                [id],
            ),
            "dispatch_json" => conn.execute(
                "UPDATE operation_dispatches SET request_json=replace(request_json,'\"request_schema\":2','\"request_schema\":1') WHERE operation_id=?",
                [id],
            ),
            "operation_schema_to_v1" => conn.execute(
                "UPDATE operations SET request_schema=1 WHERE id=?",
                [id],
            ),
            "operation_kind" => conn.execute(
                "UPDATE operations SET kind=? WHERE id=?",
                params![UNDO_OPERATION_KIND, id],
            ),
            _ => unreachable!(),
        }
        .unwrap();
        drop(conn);
        let tampered = dump(&db);

        assert!(apply_grid_propagation_v2(&db, &request).is_err(), "{tamper}: retry");
        assert!(
            discover_batch_recovery(
                &db,
                &DiscoverBatchRecoveryRequest {
                    project_id: ids.project,
                    actor_id: actor(),
                }
            )
            .is_err(),
            "{tamper}: discovery"
        );
        assert!(
            resume_batch_operation(
                &db,
                &ResumeBatchOperationRequest {
                    operation_id,
                    project_id: ids.project,
                    actor_id: actor(),
                }
            )
            .is_err(),
            "{tamper}: resume"
        );
        assert!(ack(&db, &ids, operation_id).is_err(), "{tamper}: acknowledge");
        assert!(
            undo_segment_batch_v2(&db, &undo_request(&ids, OperationId(Uuid::new_v4()), operation_id)).is_err(),
            "{tamper}: undo"
        );
        assert_eq!(dump(&db), tampered, "{tamper}: nothing mutated");
    }
}

// ---------------------------------------------------------------------------
// Fault corpus: a write interrupted after the CAS and before the operation
// row commits nothing; the pending dispatch survives and resumes to the same
// outcome. Covers both schema-2 planners.
// ---------------------------------------------------------------------------
#[test]
fn v2_write_interrupted_after_cas_leaves_only_the_pending_dispatch_and_resumes() {
    // Grid.
    {
        let ids = Ids::random();
        let operation_id = OperationId(Uuid::new_v4());
        let reference = Database::in_memory().unwrap();
        seed_with(&reference, ids);
        let expected = apply_grid_propagation_v2(&reference, &grid_request(&ids, operation_id)).unwrap();

        let db = Database::in_memory().unwrap();
        seed_with(&db, ids);
        let before = dump(&db);
        let error = apply_grid_propagation_v2_with_failpoints(
            &db,
            &grid_request(&ids, operation_id),
            BatchFailPoints {
                before_projection: None,
                after_cas: Some(&injected_failure),
            },
        )
        .unwrap_err();
        assert!(format!("{error:?}").contains("injected failure"));
        let interrupted = dump(&db);
        for table in ["segments", "segment_revisions", "operation_changes", "operations"] {
            assert_eq!(interrupted[table], before[table], "grid {table}");
        }
        assert_eq!(dispatch_row(&interrupted, operation_id)["state"], text("pending"));

        let resumed = resume(&db, &ids, operation_id);
        assert_eq!(json(&resumed), json(&expected));
        assert_eq!(normalized(&dump(&db)), normalized(&dump(&reference)));
    }
    // Direct.
    {
        let ids = Ids::random();
        let operation_id = OperationId(Uuid::new_v4());
        let reference = Database::in_memory().unwrap();
        seed_with(&reference, ids);
        let expected = apply_segment_batch_v2(&reference, &direct_request(&ids, operation_id)).unwrap();

        let db = Database::in_memory().unwrap();
        seed_with(&db, ids);
        let before = dump(&db);
        assert!(apply_segment_batch_v2_with_failpoints(
            &db,
            &direct_request(&ids, operation_id),
            BatchFailPoints {
                before_projection: None,
                after_cas: Some(&injected_failure),
            },
        )
        .is_err());
        let interrupted = dump(&db);
        for table in ["segments", "segment_revisions", "operation_changes", "operations"] {
            assert_eq!(interrupted[table], before[table], "direct {table}");
        }
        assert_eq!(dispatch_row(&interrupted, operation_id)["state"], text("pending"));
        let pending = discover(&db, &ids);
        assert!(matches!(
            pending.unacknowledged_v2.as_slice(),
            [RecoverableBatchOperationV2::Pending { request: RecoverableBatchRequestV2::Direct(_), .. }]
        ));

        let resumed = resume(&db, &ids, operation_id);
        assert_eq!(json(&resumed), json(&expected));
        assert_eq!(normalized(&dump(&db)), normalized(&dump(&reference)));
    }
}

// ---------------------------------------------------------------------------
// Fault corpus: committed response lost. The dispatch completed but the
// caller never acknowledged: discovery lists it after reopen, the first
// acknowledgement stamps it, and a repeat acknowledgement is a no-op that
// returns the original stamp (the L02-05C contract; it is not denied).
// ---------------------------------------------------------------------------
#[test]
fn completed_v2_dispatch_with_lost_response_is_discovered_and_acknowledged_once() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("lost-response-v2.db");
    let db = Database::new(path.clone()).unwrap();
    let ids = seed(&db);
    let operation_id = OperationId(Uuid::new_v4());
    let outcome = apply_grid_propagation_v2(&db, &grid_request(&ids, operation_id)).unwrap();
    applied(&outcome);
    let committed = dump(&db);
    drop(db);

    let reopened = Database::new(path).unwrap();
    assert_eq!(dump(&reopened), committed);
    let recovery = discover(&reopened, &ids);
    assert!(recovery.unacknowledged.is_empty());
    assert!(matches!(
        recovery.unacknowledged_v2.as_slice(),
        [RecoverableBatchOperationV2::Completed { operation_id: id, outcome: stored, .. }]
            if *id == operation_id && json(stored) == json(&outcome)
    ));

    let first = ack(&reopened, &ids, operation_id).unwrap();
    let after_first = dump(&reopened);
    assert_eq!(dispatch_row(&after_first, operation_id)["acknowledged_at"], text(&first));
    let second = ack(&reopened, &ids, operation_id).unwrap();
    assert_eq!(second, first);
    assert_eq!(dump(&reopened), after_first);
    let acknowledged = discover(&reopened, &ids);
    assert!(acknowledged.unacknowledged.is_empty() && acknowledged.unacknowledged_v2.is_empty());
    // Acknowledged dispatches stay inside ledger validation: deleting the
    // terminal operation behind one now fails discovery.
    reopened
        .get()
        .unwrap()
        .execute("DELETE FROM operations WHERE id=?", [operation_id.0.to_string()])
        .unwrap();
    assert!(discover_batch_recovery(
        &reopened,
        &DiscoverBatchRecoveryRequest {
            project_id: ids.project,
            actor_id: actor(),
        }
    )
    .is_err());
}

// ---------------------------------------------------------------------------
// Fault corpus: acknowledgement failure mid-transaction leaves the dispatch
// unacknowledged and still discoverable.
// ---------------------------------------------------------------------------
#[test]
fn v2_acknowledgement_failure_mid_transaction_leaves_the_dispatch_unacknowledged() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let operation_id = OperationId(Uuid::new_v4());
    applied(&apply_grid_propagation_v2(&db, &grid_request(&ids, operation_id)).unwrap());
    let before = dump(&db);
    db.get()
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER fail_ack BEFORE UPDATE OF acknowledged_at ON operation_dispatches
             BEGIN SELECT RAISE(ABORT, 'acknowledgement failure'); END;",
        )
        .unwrap();

    let error = ack(&db, &ids, operation_id).unwrap_err();
    assert!(format!("{error:?}").contains("acknowledgement failure"));
    assert_eq!(dump(&db), before);
    assert_eq!(dispatch_row(&before, operation_id)["acknowledged_at"], "null");
    assert!(matches!(
        discover(&db, &ids).unacknowledged_v2.as_slice(),
        [RecoverableBatchOperationV2::Completed { operation_id: id, .. }] if *id == operation_id
    ));
}

// ---------------------------------------------------------------------------
// Fault corpus: restart with a pending schema-1 and a pending schema-2
// dispatch in one project; each resumes under its own codec and reports its
// own receipt shape.
// ---------------------------------------------------------------------------
#[test]
fn mixed_pending_v1_and_v2_dispatches_resume_under_their_own_codecs() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("mixed-pending.db");
    let db = Database::new(path.clone()).unwrap();
    let ids = seed(&db);
    let v1_id = OperationId(Uuid::new_v4());
    let v1 = v1_direct_request(&ids, v1_id);
    assert!(matches!(stage_direct_v1(&db, &v1), StageResult::Pending));
    let v2_id = OperationId(Uuid::new_v4());
    let mut v2 = grid_request(&ids, v2_id);
    v2.groups[0].targets.truncate(2); // A and B only; C belongs to the V1 batch.
    assert!(matches!(stage_grid(&db, &v2), StageResult::Pending));
    drop(db);

    let reopened = Database::new(path).unwrap();
    let pending = discover(&reopened, &ids);
    assert!(matches!(
        pending.unacknowledged.as_slice(),
        [RecoverableBatchOperation::Pending { operation_id, request: RecoverableBatchRequest::Direct(_) }] if *operation_id == v1_id
    ));
    assert!(matches!(
        pending.unacknowledged_v2.as_slice(),
        [RecoverableBatchOperationV2::Pending { operation_id, request: RecoverableBatchRequestV2::Grid(_) }] if *operation_id == v2_id
    ));

    let v1_resume = ResumeBatchOperationRequest {
        operation_id: v1_id,
        project_id: ids.project,
        actor_id: actor(),
    };
    let v1_outcome = resume_batch_operation(&reopened, &v1_resume).unwrap();
    // The version-dispatched surface replays the same schema-1 outcome,
    // tagged as schema 1.
    let v1_tagged = resume_batch_operation_v2(&reopened, &v1_resume).unwrap();
    assert!(matches!(&v1_tagged, ResumedBatchOutcome::V1(outcome) if json(outcome) == json(&v1_outcome)));
    assert_eq!(json(&v1_tagged)["schema"], serde_json::json!("v1"));
    let v1_json = json(&v1_outcome);
    assert_eq!(v1_json["applied"]["value"]["changes"][0]["changed"], serde_json::json!(true));
    assert!(v1_json["applied"]["value"]["changes"][0]["after"].get("target_present").is_none());
    let v2_outcome = resume(&reopened, &ids, v2_id);
    let v2_receipt = applied(&v2_outcome);
    assert_eq!(v2_receipt.changes.len(), 2);
    assert!(v2_receipt.changes[0].changed);
    assert!(!v2_receipt.changes[1].changed);

    let after = dump(&reopened);
    assert_eq!(segment_row(&after, ids.a)["target_present"], integer(1));
    assert_eq!(segment_row(&after, ids.b)["target"], text(""));
    assert_eq!(segment_row(&after, ids.b)["target_present"], integer(1));
    assert_eq!(segment_row(&after, ids.c)["target"], text("x"));
    assert_eq!(operation_row(&after, v1_id)["request_schema"], integer(1));
    assert_eq!(operation_row(&after, v2_id)["request_schema"], integer(2));
    assert!(!rows_for(&after, "operation_changes", v1_id)[0]["after_json"].contains("target_present"));
    assert!(rows_for(&after, "operation_changes", v2_id)[0]["after_json"].contains("target_present"));

    let completed = discover(&reopened, &ids);
    assert!(matches!(
        completed.unacknowledged.as_slice(),
        [RecoverableBatchOperation::Completed { operation_id, .. }] if *operation_id == v1_id
    ));
    assert!(matches!(
        completed.unacknowledged_v2.as_slice(),
        [RecoverableBatchOperationV2::Completed { operation_id, .. }] if *operation_id == v2_id
    ));
    // The newest propagation is the schema-2 one; the schema-1 field is empty.
    assert!(completed.latest_propagation.is_none());
    assert_eq!(completed.latest_propagation_v2.unwrap().operation_id, v2_id);
}

// ---------------------------------------------------------------------------
// A schema-1 propagation stays discoverable after a schema-2 single edit made
// one of its targets present-empty: the revision advanced, so the target is
// Conflicted; nothing projects the live row into schema 1.
// ---------------------------------------------------------------------------
#[test]
fn v1_latest_propagation_is_conflicted_not_broken_after_a_v2_present_empty_edit() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let v1_id = OperationId(Uuid::new_v4());
    assert!(matches!(
        apply_segment_batch(&db, &v1_direct_request(&ids, v1_id)).unwrap(),
        ApplyOutcome::Applied { .. }
    ));
    let cleared = apply_edit_v2(
        &db,
        &EditSegmentRequestV2 {
            operation_id: OperationId(Uuid::new_v4()),
            actor_id: actor(),
            segment_id: ids.c,
            expected_revision: RevisionToken(3),
            patch: SegmentPatchV2 {
                target: TargetChangeV2::Set(String::new()),
                ..SegmentPatchV2::default()
            },
            draft_key: None,
        },
    )
    .unwrap();
    assert!(matches!(cleared, ApplyOutcome::Applied { .. }));
    let c = snapshot_v2(&db, ids.c);
    assert_eq!((c.target.as_str(), c.target_present, c.revision), ("", true, RevisionToken(4)));

    let recovery = discover(&db, &ids);
    let latest = recovery.latest_propagation.expect("schema-1 propagation");
    assert_eq!(latest.operation_id, v1_id);
    assert!(matches!(
        latest.undo_state,
        RecoveredUndoState::Conflicted { entity_ids } if entity_ids == vec![ids.c]
    ));
    // And a schema-2 undo of it is the same durable conflict with zero writes.
    let before = dump(&db);
    let undo = undo_segment_batch_v2(&db, &undo_request(&ids, OperationId(Uuid::new_v4()), v1_id)).unwrap();
    assert_eq!(conflict_ids(&undo), [ids.c]);
    assert_eq!(dump(&db)["segments"], before["segments"]);
}

// ---------------------------------------------------------------------------
// Replay identity: a schema-2 request under an id bound to a schema-1
// operation (or a different schema-2 request) is `operation_id_reused` with
// zero writes, resolved in the staging transaction.
// ---------------------------------------------------------------------------
#[test]
fn v2_request_under_a_reused_operation_id_is_rejected_without_writes() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let operation_id = OperationId(Uuid::new_v4());
    assert!(matches!(
        apply_segment_batch(&db, &v1_direct_request(&ids, operation_id)).unwrap(),
        ApplyOutcome::Applied { .. }
    ));
    let before = dump(&db);

    let grid = apply_grid_propagation_v2(&db, &grid_request(&ids, operation_id)).unwrap();
    assert_eq!(rejection_code(&grid), "operation_id_reused");
    let direct = apply_segment_batch_v2(&db, &direct_request(&ids, operation_id)).unwrap();
    assert_eq!(rejection_code(&direct), "operation_id_reused");
    let undo = undo_segment_batch_v2(&db, &undo_request(&ids, operation_id, OperationId(Uuid::new_v4()))).unwrap();
    assert_eq!(rejection_code(&undo), "operation_id_reused");
    assert_eq!(dump(&db), before);

    // A schema-2 id reused by a different schema-2 request. C moved on
    // under the schema-1 batch above, so the grid names only A and B.
    let v2_id = OperationId(Uuid::new_v4());
    let mut v2_grid = grid_request(&ids, v2_id);
    v2_grid.groups[0].targets.truncate(2);
    applied(&apply_grid_propagation_v2(&db, &v2_grid).unwrap());
    let after_grid = dump(&db);
    let mut reordered = v2_grid.clone();
    reordered.groups[0].targets.reverse();
    assert_eq!(
        rejection_code(&apply_grid_propagation_v2(&db, &reordered).unwrap()),
        "operation_id_reused"
    );
    // A schema-1 grid request under the schema-2 id is reused too.
    let v1_grid = crate::models::GridPropagationRequest {
        operation_id: v2_id,
        actor_id: actor(),
        project_id: ids.project,
        scope_file_id: None,
        groups: vec![crate::models::GridPropagationGroup {
            donor_file_id: ids.file,
            donor_segment_id: ids.donor,
            donor_expected_revision: RevisionToken(1),
            donor_expected_source: SOURCE.to_string(),
            targets: vec![crate::models::GridPropagationTarget {
                file_id: ids.file,
                segment_id: ids.c,
                expected_revision: RevisionToken(2),
            }],
        }],
    };
    assert!(matches!(
        super::apply_grid_propagation_batch(&db, &v1_grid).unwrap(),
        ApplyOutcome::Rejected { code, .. } if code == "operation_id_reused"
    ));
    assert_eq!(dump(&db), after_grid);
}

// ---------------------------------------------------------------------------
// Direct schema-2 batch: donor must be present and nonempty; a present-empty
// target is an explicit per-target edit and is overwritten; a no-op target
// is reported unchanged without history.
// ---------------------------------------------------------------------------
#[test]
fn direct_v2_batch_requires_a_present_donor_and_overwrites_explicit_targets() {
    for (donor_target, donor_present) in [("", true), ("", false)] {
        let db = Database::in_memory().unwrap();
        let ids = seed(&db);
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET target=?, target_present=? WHERE id=?",
                params![donor_target, donor_present, ids.donor.to_string()],
            )
            .unwrap();
        let before = dump(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let mut request = direct_request(&ids, operation_id);
        request.changes.iter_mut().for_each(|change| change.patch = v2_patch(""));
        let outcome = apply_segment_batch_v2(&db, &request).unwrap();
        assert_eq!(rejection_code(&outcome), "donor_not_present");
        let after = dump(&db);
        assert_eq!(after["segments"], before["segments"]);
        assert_eq!(operation_row(&after, operation_id)["request_schema"], integer(2));
    }

    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    // Make A already equal to the propagated state so it is a no-op.
    db.get()
        .unwrap()
        .execute(
            "UPDATE segments SET target='x', target_present=1, status='draft' WHERE id=?",
            [ids.a.to_string()],
        )
        .unwrap();
    let before = dump(&db);
    let operation_id = OperationId(Uuid::new_v4());
    let outcome = apply_segment_batch_v2(&db, &direct_request(&ids, operation_id)).unwrap();
    let receipt = applied(&outcome);
    assert!(!receipt.changes[0].changed);
    assert!(receipt.changes[1].changed);
    let after = dump(&db);
    assert_eq!(segment_row(&after, ids.a), segment_row(&before, ids.a));
    let b = segment_row(&after, ids.b);
    assert_eq!((b["target"].as_str(), b["target_present"].as_str(), b["edit_revision"].as_str()), ("text:x", "integer:1", "integer:4"));
    assert_eq!(rows_for(&after, "operation_changes", operation_id).len(), 1);
    assert_eq!(rows_for(&after, "segment_revisions", operation_id).len(), 1);
    let patch_mismatch = {
        let mut request = direct_request(&ids, OperationId(Uuid::new_v4()));
        request.changes[0].patch = v2_patch("other");
        request.changes[0].expected_revision = RevisionToken(0);
        request.changes[1].expected_revision = RevisionToken(4);
        apply_segment_batch_v2(&db, &request).unwrap()
    };
    assert_eq!(rejection_code(&patch_mismatch), "invalid_propagation_patch");
}

// ---------------------------------------------------------------------------
// Grid schema-2 structural rejections mirror schema 1 and are durable.
// ---------------------------------------------------------------------------
#[test]
fn grid_v2_structural_rejections_are_durable_without_writes() {
    let cases: Vec<(&str, Box<dyn Fn(&mut GridPropagationRequestV2, &Ids, &Database)>)> = vec![
        ("empty_grid", Box::new(|request, _, _| request.groups.clear())),
        ("empty_group", Box::new(|request, _, _| request.groups[0].targets.clear())),
        (
            "invalid_revision",
            Box::new(|request, _, _| request.groups[0].targets[0].expected_revision = RevisionToken(-1)),
        ),
        (
            "duplicate_target",
            Box::new(|request, ids, _| request.groups[0].targets[1].segment_id = ids.a),
        ),
        (
            "donor_is_target",
            Box::new(|request, ids, _| request.groups[0].targets[1].segment_id = ids.donor),
        ),
        (
            "donor_source_changed",
            Box::new(|request, _, _| request.groups[0].donor_expected_source = "Other".into()),
        ),
        (
            "target_scope_mismatch",
            Box::new(|request, _, _| request.groups[0].targets[0].file_id = Uuid::new_v4()),
        ),
        (
            "donor_locked",
            Box::new(|_, ids, db| {
                db.get()
                    .unwrap()
                    .execute("UPDATE segments SET locked=1 WHERE id=?", [ids.donor.to_string()])
                    .unwrap();
            }),
        ),
        (
            "segment_locked",
            Box::new(|_, ids, db| {
                db.get()
                    .unwrap()
                    .execute("UPDATE segments SET locked=1 WHERE id=?", [ids.a.to_string()])
                    .unwrap();
            }),
        ),
        (
            "source_mismatch",
            Box::new(|_, ids, db| {
                db.get()
                    .unwrap()
                    .execute("UPDATE segments SET source='Different' WHERE id=?", [ids.b.to_string()])
                    .unwrap();
            }),
        ),
        (
            "invalid_donor_target",
            Box::new(|_, ids, db| {
                db.get()
                    .unwrap()
                    .execute(
                        "UPDATE segments SET target=char(0) || 'x' WHERE id=?",
                        [ids.donor.to_string()],
                    )
                    .unwrap();
            }),
        ),
    ];
    for (code, mutate) in cases {
        let db = Database::in_memory().unwrap();
        let ids = seed(&db);
        let operation_id = OperationId(Uuid::new_v4());
        let mut request = grid_request(&ids, operation_id);
        mutate(&mut request, &ids, &db);
        let before = dump(&db);
        let outcome = apply_grid_propagation_v2(&db, &request).unwrap();
        assert_eq!(rejection_code(&outcome), code);
        let after = dump(&db);
        assert_eq!(after["segments"], before["segments"], "{code}");
        assert_eq!(after["segment_revisions"], before["segment_revisions"], "{code}");
        assert!(rows_for(&after, "operation_changes", operation_id).is_empty(), "{code}");
        assert_eq!(operation_row(&after, operation_id)["request_schema"], integer(2), "{code}");
        assert_eq!(dispatch_row(&after, operation_id)["state"], text("completed"), "{code}");
    }
    // A locked present recipient is protected, not an error: the lock is
    // only consulted for a recipient the fill would write.
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    db.get()
        .unwrap()
        .execute("UPDATE segments SET locked=1 WHERE id IN (?, ?)", params![ids.b.to_string(), ids.c.to_string()])
        .unwrap();
    let receipt_outcome = apply_grid_propagation_v2(&db, &grid_request(&ids, OperationId(Uuid::new_v4()))).unwrap();
    let receipt = applied(&receipt_outcome);
    assert_eq!(
        receipt.changes.iter().map(|change| change.changed).collect::<Vec<_>>(),
        vec![true, false, false]
    );
}

// ---------------------------------------------------------------------------
// Undo schema-2 rejections mirror schema 1 and are durable; corruption of the
// original is an error with zero writes.
// ---------------------------------------------------------------------------
#[test]
fn undo_v2_rejections_and_original_corruption_leave_no_writes() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let other = seed(&db);
    let original_id = OperationId(Uuid::new_v4());
    applied(&apply_grid_propagation_v2(&db, &grid_request(&ids, original_id)).unwrap());
    let conflict_id = OperationId(Uuid::new_v4());
    assert!(matches!(
        apply_grid_propagation_v2(&db, &grid_request(&ids, conflict_id)).unwrap(),
        ApplyOutcome::Conflict { .. }
    ));
    let before = dump(&db);

    let cases = [
        (undo_request(&ids, OperationId(Uuid::new_v4()), OperationId(Uuid::new_v4())), "original_not_found"),
        (undo_request(&other, OperationId(Uuid::new_v4()), original_id), "original_project_mismatch"),
        (undo_request(&ids, OperationId(Uuid::new_v4()), conflict_id), "original_not_applied"),
        (
            {
                let same = OperationId(Uuid::new_v4());
                undo_request(&ids, same, same)
            },
            "invalid_original_operation",
        ),
        (
            UndoSegmentBatchRequestV2 {
                actor_id: ActorId("no-scope".into()),
                ..undo_request(&ids, OperationId(Uuid::new_v4()), original_id)
            },
            "invalid_actor",
        ),
    ];
    for (request, code) in cases {
        let outcome = undo_segment_batch_v2(&db, &request).unwrap();
        assert_eq!(rejection_code(&outcome), code);
        let after = dump(&db);
        assert_eq!(after["segments"], before["segments"], "{code}");
        assert!(rows_for(&after, "operation_changes", request.operation_id).is_empty(), "{code}");
        let replay = undo_segment_batch_v2(&db, &request).unwrap();
        assert_eq!(json(&replay), json(&outcome), "{code}: replay");
    }

    // Corrupting the original's history makes the undo an error, not a write.
    let corrupt = dump(&db);
    db.get()
        .unwrap()
        .execute(
            "UPDATE operation_changes SET after_json = before_json WHERE operation_id=?",
            [original_id.0.to_string()],
        )
        .unwrap();
    let corrupted = dump(&db);
    let undo_id = OperationId(Uuid::new_v4());
    assert!(undo_segment_batch_v2(&db, &undo_request(&ids, undo_id, original_id)).is_err());
    assert_eq!(dump(&db), corrupted);
    assert_ne!(corrupted, corrupt);
    assert!(discover_batch_recovery(
        &db,
        &DiscoverBatchRecoveryRequest {
            project_id: ids.project,
            actor_id: actor(),
        }
    )
    .is_err());
}

// ---------------------------------------------------------------------------
// Rejected schema-2 outcomes are replayable and acknowledgeable; a pending
// schema-2 dispatch cannot be acknowledged.
// ---------------------------------------------------------------------------
#[test]
fn v2_terminal_outcomes_complete_their_dispatch_and_pending_ack_is_denied() {
    let db = Database::in_memory().unwrap();
    let ids = seed(&db);
    let rejected_id = OperationId(Uuid::new_v4());
    let mut rejected = grid_request(&ids, rejected_id);
    rejected.groups.clear();
    assert_eq!(
        rejection_code(&apply_grid_propagation_v2(&db, &rejected).unwrap()),
        "empty_grid"
    );
    ack(&db, &ids, rejected_id).unwrap();

    let pending_id = OperationId(Uuid::new_v4());
    assert!(matches!(stage_grid(&db, &grid_request(&ids, pending_id)), StageResult::Pending));
    let before = dump(&db);
    assert!(ack(&db, &ids, pending_id).is_err());
    assert_eq!(dump(&db), before);
    assert!(matches!(
        discover(&db, &ids).unacknowledged_v2.as_slice(),
        [RecoverableBatchOperationV2::Pending { operation_id, .. }] if *operation_id == pending_id
    ));
}

// ---------------------------------------------------------------------------
// Static fixtures: decode -> canonical -> sha256 byte-identical to recorded.
// ---------------------------------------------------------------------------
const FIXTURE_GRID_REQUEST: &str =
    include_str!("../../../../tests/fixtures/target-state/grid-v2-request.json");
const FIXTURE_UNDO_REQUEST: &str =
    include_str!("../../../../tests/fixtures/target-state/undo-v2-request.json");
const FIXTURE_BATCH_REQUEST: &str =
    include_str!("../../../../tests/fixtures/target-state/batch-v2-request.json");
const FIXTURE_GRID_RECEIPT: &str =
    include_str!("../../../../tests/fixtures/target-state/grid-v2-receipt.json");
const FIXTURE_UNDO_RECEIPT: &str =
    include_str!("../../../../tests/fixtures/target-state/undo-v2-receipt.json");

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestFixture<T> {
    request: T,
    canonical: String,
    sha256: String,
}

#[test]
fn static_v2_request_fixtures_hash_to_their_recorded_canonical_bytes() {
    let grid: RequestFixture<GridPropagationRequestV2> = serde_json::from_str(FIXTURE_GRID_REQUEST).unwrap();
    let canonical = canonical_grid_request_json_v2(&grid.request).unwrap();
    assert_eq!(canonical, grid.canonical, "grid canonical bytes");
    assert_eq!(sha256(&canonical), grid.sha256, "grid sha256");
    let undo: RequestFixture<UndoSegmentBatchRequestV2> = serde_json::from_str(FIXTURE_UNDO_REQUEST).unwrap();
    let canonical = canonical_undo_request_json_v2(&undo.request).unwrap();
    assert_eq!(canonical, undo.canonical, "undo canonical bytes");
    assert_eq!(sha256(&canonical), undo.sha256, "undo sha256");
    let batch: RequestFixture<BatchSegmentEditRequestV2> = serde_json::from_str(FIXTURE_BATCH_REQUEST).unwrap();
    let canonical = canonical_batch_request_json_v2(&batch.request).unwrap();
    assert_eq!(canonical, batch.canonical, "batch canonical bytes");
    assert_eq!(sha256(&canonical), batch.sha256, "batch sha256");
    for (name, canonical, kind) in [
        ("grid", &grid.canonical, GRID_OPERATION_KIND),
        ("undo", &undo.canonical, UNDO_OPERATION_KIND),
        ("batch", &batch.canonical, BATCH_OPERATION_KIND),
    ] {
        let tagged: serde_json::Value = serde_json::from_str(canonical).unwrap();
        assert_eq!(tagged["request_schema"], serde_json::json!(2), "{name}");
        assert_eq!(tagged["kind"], serde_json::json!(kind), "{name}");
        assert!(tagged.get("operation_id").is_none(), "{name}: id is not canonical");
    }
}

#[test]
fn static_v2_receipt_fixtures_round_trip_strictly() {
    for (name, raw) in [("grid", FIXTURE_GRID_RECEIPT), ("undo", FIXTURE_UNDO_RECEIPT)] {
        let outcome: ApplyOutcome<BatchEditReceiptV2> = serde_json::from_str(raw).unwrap();
        let receipt = applied(&outcome);
        let value: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(json(&outcome), value, "{name}: re-serializes identically");
        assert!(receipt
            .changes
            .iter()
            .all(|change| change.before.validate().is_ok() && change.after.validate().is_ok()));
        let stripped = raw.replacen("\"target_present\": ", "\"presence\": ", 1);
        assert_ne!(stripped, raw);
        assert!(
            serde_json::from_str::<ApplyOutcome<BatchEditReceiptV2>>(&stripped).is_err(),
            "{name}: presence is required and unknown fields are refused"
        );
    }
    let grid: ApplyOutcome<BatchEditReceiptV2> = serde_json::from_str(FIXTURE_GRID_RECEIPT).unwrap();
    let grid = applied(&grid);
    assert!(grid.changes[0].changed && !grid.changes[0].before.target_present);
    assert!(!grid.changes[1].changed && grid.changes[1].before.target_present);
    assert!(grid.changes[1].before.target.is_empty());
}

// ---------------------------------------------------------------------------
// Admission on open: schema-2 dispatch rows are admitted and validated by
// `validate_dispatch_ledger_data`; a known kind at schema 3 refuses the open
// before anything is written, leaving the file byte-identical.
// ---------------------------------------------------------------------------
fn file_sha256(path: &std::path::Path) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(std::fs::read(path).unwrap()))
}

fn raw_ledger_dump(path: &std::path::Path) -> Vec<Vec<String>> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let mut rows = Vec::new();
    for query in [
        "SELECT operation_id, kind, request_schema, state FROM operation_dispatches ORDER BY operation_id",
        "SELECT id, kind, request_schema FROM operations ORDER BY id",
        "SELECT MAX(version) FROM schema_version",
    ] {
        let mut statement = conn.prepare(query).unwrap();
        let columns = statement.column_count();
        let mapped = statement
            .query_map([], |row| {
                (0..columns)
                    .map(|index| row.get::<_, rusqlite::types::Value>(index).map(|value| format!("{value:?}")))
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows.extend(mapped);
    }
    rows
}

fn insert_completed_dispatch(path: &std::path::Path, ids: &Ids, kind: &str, schema: i64, request_json: &str) -> OperationId {
    let conn = rusqlite::Connection::open(path).unwrap();
    let operation_id = OperationId(Uuid::new_v4());
    let now = chrono::Utc::now().to_rfc3339();
    let hash = sha256(request_json);
    conn.execute(
        "INSERT INTO operations
         (id,kind,actor_id,request_schema,request_sha256,request_json,outcome_json,created_at,committed_at)
         VALUES (?,?,?,?,?,?,?,?,?)",
        params![
            operation_id.0.to_string(),
            kind,
            ACTOR,
            schema,
            hash,
            request_json,
            r#"{"rejected":{"code":"fixture","message":"preserved"}}"#,
            now,
            now
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO operation_dispatches
         (operation_id,project_id,kind,actor_id,request_schema,request_sha256,request_json,
          state,created_at,completed_at,acknowledged_at)
         VALUES (?,?,?,?,?,?,?,'completed',?,?,NULL)",
        params![
            operation_id.0.to_string(),
            ids.project.to_string(),
            kind,
            ACTOR,
            schema,
            hash,
            request_json,
            now,
            now
        ],
    )
    .unwrap();
    operation_id
}

#[test]
fn schema_three_dispatch_row_refuses_open_without_touching_the_file() {
    for kind in [GRID_OPERATION_KIND, BATCH_OPERATION_KIND, UNDO_OPERATION_KIND] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("schema-three.db");
        let db = Database::new(path.clone()).unwrap();
        let ids = seed(&db);
        drop(db);
        let request_json = format!(
            r#"{{"request_schema":3,"kind":"{kind}","actor_id":"{ACTOR}","project_id":"{}"}}"#,
            ids.project
        );
        insert_completed_dispatch(&path, &ids, kind, 3, &request_json);
        let before_hash = file_sha256(&path);
        let before_rows = raw_ledger_dump(&path);

        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("{kind}: schema-3 dispatch was admitted"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains("unsupported request schema"), "{kind}: {error}");
        assert_eq!(file_sha256(&path), before_hash, "{kind}: file bytes");
        assert_eq!(raw_ledger_dump(&path), before_rows, "{kind}: ledger rows");
        assert!(!path.with_extension("db-wal").exists() || std::fs::metadata(path.with_extension("db-wal")).unwrap().len() == 0);
    }
}

#[test]
fn schema_two_dispatch_rows_are_admitted_and_validated_on_open() {
    // A genuine schema-2 row admits.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("schema-two-admitted.db");
    let db = Database::new(path.clone()).unwrap();
    let ids = seed(&db);
    let operation_id = OperationId(Uuid::new_v4());
    applied(&apply_grid_propagation_v2(&db, &grid_request(&ids, operation_id)).unwrap());
    let committed = dump(&db);
    drop(db);
    let reopened = Database::new(path.clone()).unwrap();
    assert_eq!(dump(&reopened), committed);
    drop(reopened);

    // A schema-2 row whose canonical bytes claim schema 1 is refused on open
    // by the identity predicate, exactly as a schema-1 row would be.
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("schema-two-mismatch.db");
    let db = Database::new(path.clone()).unwrap();
    let ids = seed(&db);
    drop(db);
    let request_json = format!(
        r#"{{"request_schema":1,"kind":"{GRID_OPERATION_KIND}","actor_id":"{ACTOR}","project_id":"{}"}}"#,
        ids.project
    );
    insert_completed_dispatch(&path, &ids, GRID_OPERATION_KIND, 2, &request_json);
    let before_hash = file_sha256(&path);
    let error = match Database::new(path.clone()) {
        Ok(_) => panic!("mismatched schema-2 dispatch was admitted"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("known batch dispatch"), "{error}");
    assert_eq!(file_sha256(&path), before_hash);
}
