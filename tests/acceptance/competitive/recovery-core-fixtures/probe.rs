//! Emits recovery fixtures from the public core batch APIs.
//!
//! This file is copied temporarily into `housecat-core/tests` by the adjacent
//! runner. It is deliberately not a production test registration.
use housecat_core::{
    db::{Database, SegmentRepository},
    models::{
        AcknowledgeBatchOperationRequest, ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceipt,
        BatchSegmentEditRequest, BatchSegmentPatch, DiscoverBatchRecoveryRequest, FieldChange,
        GridPropagationGroup, GridPropagationRequest, GridPropagationTarget, OperationId,
        RecoveredUndoState, ResumeBatchOperationRequest, RevisionToken, SegmentPatch,
        SegmentStatus, UndoSegmentBatchRequest,
    },
    services::batch_edit::{
        acknowledge_batch_operation, apply_grid_propagation_batch, apply_segment_batch,
        discover_batch_recovery, resume_batch_operation,
    },
};
use rusqlite::params;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const ACTOR: &str = "desktop:local";

struct Fixture {
    project: Uuid,
    file: Uuid,
    donor: Uuid,
    other_donor: Uuid,
    target_a: Uuid,
    target_b: Uuid,
}

enum ProbeRequest {
    Direct(BatchSegmentEditRequest),
    Grid(GridPropagationRequest),
    Undo(UndoSegmentBatchRequest),
}

fn uuid(value: &str) -> Uuid {
    Uuid::parse_str(value).unwrap()
}

fn operation(number: u8) -> OperationId {
    OperationId(uuid(&format!("90000000-0000-4000-8000-{number:012}")))
}

fn actor() -> ActorId {
    ActorId(ACTOR.to_string())
}

fn fixture() -> (Database, Fixture) {
    let db = Database::in_memory().unwrap();
    let fixture = Fixture {
        project: uuid("10000000-0000-4000-8000-000000000001"),
        file: uuid("20000000-0000-4000-8000-000000000001"),
        donor: uuid("30000000-0000-4000-8000-000000000001"),
        other_donor: uuid("30000000-0000-4000-8000-000000000002"),
        target_a: uuid("40000000-0000-4000-8000-000000000001"),
        target_b: uuid("40000000-0000-4000-8000-000000000002"),
    };
    let connection = db.get().unwrap();
    connection
        .execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Recovery fixture','en','fr','.','{}')",
            [fixture.project.to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'recovery.xlf','xliff','recovery.xlf')",
            params![fixture.file.to_string(), fixture.project.to_string()],
        )
        .unwrap();
    for (id, index, source, target, revision) in [
        (fixture.donor, 0, "Shared source", "seed translation", 4_i64),
        (
            fixture.other_donor,
            1,
            "Other source",
            "other translation",
            5_i64,
        ),
        (fixture.target_a, 2, "Shared source", "before A", 7_i64),
        (fixture.target_b, 3, "Shared source", "before B", 11_i64),
    ] {
        connection
            .execute(
                "INSERT INTO segments
                 (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,?,?,?,'translated','[]','{}',?)",
                params![
                    id.to_string(),
                    fixture.file.to_string(),
                    fixture.project.to_string(),
                    index,
                    source,
                    target,
                    revision,
                ],
            )
            .unwrap();
    }
    drop(connection);
    (db, fixture)
}

fn propagation_patch() -> SegmentPatch {
    SegmentPatch {
        target: FieldChange::Set("seed translation".to_string()),
        status: FieldChange::Set(SegmentStatus::Draft),
        ..SegmentPatch::default()
    }
}

fn direct_request(
    fixture: &Fixture,
    operation_id: OperationId,
    source_revision: i64,
    changes: Vec<BatchSegmentPatch>,
) -> BatchSegmentEditRequest {
    BatchSegmentEditRequest {
        operation_id,
        actor_id: actor(),
        intent: BatchEditIntent::Propagation {
            source_segment_id: fixture.donor,
            source_expected_revision: RevisionToken(source_revision),
            scope_file_id: Some(fixture.file),
        },
        project_id: fixture.project,
        changes,
    }
}

fn valid_direct_request(fixture: &Fixture, operation_id: OperationId) -> BatchSegmentEditRequest {
    direct_request(
        fixture,
        operation_id,
        4,
        vec![BatchSegmentPatch {
            segment_id: fixture.target_a,
            expected_revision: RevisionToken(7),
            patch: propagation_patch(),
        }],
    )
}

fn grid_group(
    fixture: &Fixture,
    donor: Uuid,
    donor_revision: i64,
    donor_source: &str,
    targets: Vec<(Uuid, i64)>,
) -> GridPropagationGroup {
    GridPropagationGroup {
        donor_file_id: fixture.file,
        donor_segment_id: donor,
        donor_expected_revision: RevisionToken(donor_revision),
        donor_expected_source: donor_source.to_string(),
        targets: targets
            .into_iter()
            .map(|(segment_id, expected_revision)| GridPropagationTarget {
                file_id: fixture.file,
                segment_id,
                expected_revision: RevisionToken(expected_revision),
            })
            .collect(),
    }
}

fn grid_request(
    fixture: &Fixture,
    operation_id: OperationId,
    groups: Vec<GridPropagationGroup>,
) -> GridPropagationRequest {
    GridPropagationRequest {
        operation_id,
        actor_id: actor(),
        project_id: fixture.project,
        scope_file_id: Some(fixture.file),
        groups,
    }
}

fn request_empty_direct(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Direct(direct_request(fixture, operation_id, 4, Vec::new()))
}

fn request_negative_direct_source(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Direct(direct_request(
        fixture,
        operation_id,
        -1,
        vec![BatchSegmentPatch {
            segment_id: fixture.target_a,
            expected_revision: RevisionToken(8),
            patch: SegmentPatch::default(),
        }],
    ))
}

fn request_negative_direct_target(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Direct(direct_request(
        fixture,
        operation_id,
        4,
        vec![BatchSegmentPatch {
            segment_id: fixture.target_a,
            expected_revision: RevisionToken(-1),
            patch: SegmentPatch::default(),
        }],
    ))
}

fn request_empty_grid(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Grid(grid_request(fixture, operation_id, Vec::new()))
}

fn request_empty_group(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Grid(grid_request(
        fixture,
        operation_id,
        vec![grid_group(
            fixture,
            fixture.donor,
            4,
            "Shared source",
            Vec::new(),
        )],
    ))
}

fn request_duplicate_donor(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Grid(grid_request(
        fixture,
        operation_id,
        vec![
            grid_group(
                fixture,
                fixture.donor,
                4,
                "Shared source",
                vec![(fixture.target_a, 8)],
            ),
            grid_group(
                fixture,
                fixture.donor,
                4,
                "Shared source",
                vec![(fixture.target_b, 11)],
            ),
        ],
    ))
}

fn request_duplicate_target(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Grid(grid_request(
        fixture,
        operation_id,
        vec![
            grid_group(
                fixture,
                fixture.donor,
                4,
                "Shared source",
                vec![(fixture.target_a, 8)],
            ),
            grid_group(
                fixture,
                fixture.other_donor,
                5,
                "Other source",
                vec![(fixture.target_a, 8)],
            ),
        ],
    ))
}

fn request_negative_grid_donor(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Grid(grid_request(
        fixture,
        operation_id,
        vec![grid_group(
            fixture,
            fixture.donor,
            -1,
            "Shared source",
            vec![(fixture.target_a, 8)],
        )],
    ))
}

fn request_negative_grid_target(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Grid(grid_request(
        fixture,
        operation_id,
        vec![grid_group(
            fixture,
            fixture.donor,
            4,
            "Shared source",
            vec![(fixture.target_a, -1)],
        )],
    ))
}

fn request_self_undo(fixture: &Fixture, operation_id: OperationId) -> ProbeRequest {
    ProbeRequest::Undo(UndoSegmentBatchRequest {
        operation_id,
        actor_id: actor(),
        project_id: fixture.project,
        original_operation_id: operation_id,
    })
}

fn apply(db: &Database, request: &ProbeRequest) -> Result<ApplyOutcome<BatchEditReceipt>, String> {
    match request {
        ProbeRequest::Direct(request) => apply_segment_batch(db, request),
        ProbeRequest::Grid(request) => apply_grid_propagation_batch(db, request),
        ProbeRequest::Undo(request) => {
            housecat_core::services::batch_edit::undo_segment_batch(db, request)
        }
    }
    .map_err(|error| error.to_string())
}

fn install_completion_failure(db: &Database) {
    db.get()
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER fail_dispatch_completion
             BEFORE UPDATE OF state ON operation_dispatches
             BEGIN SELECT RAISE(ABORT, 'fixture completion failure'); END;",
        )
        .unwrap();
}

fn remove_completion_failure(db: &Database) {
    db.get()
        .unwrap()
        .execute_batch("DROP TRIGGER fail_dispatch_completion")
        .unwrap();
}

fn recovery_scope(fixture: &Fixture) -> DiscoverBatchRecoveryRequest {
    DiscoverBatchRecoveryRequest {
        project_id: fixture.project,
        actor_id: actor(),
    }
}

fn json_value(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

fn seed_latest_propagation(db: &Database, fixture: &Fixture, operation_id: OperationId) -> Value {
    let outcome = apply_segment_batch(db, &valid_direct_request(fixture, operation_id)).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied { .. }));
    let before_ack = discover_batch_recovery(db, &recovery_scope(fixture)).unwrap();
    assert_eq!(before_ack.unacknowledged.len(), 1);
    assert!(before_ack.latest_propagation.is_some());
    let acknowledgement = acknowledge_batch_operation(
        db,
        &AcknowledgeBatchOperationRequest {
            operation_id,
            project_id: fixture.project,
            actor_id: actor(),
        },
    )
    .unwrap();
    let after_ack = discover_batch_recovery(db, &recovery_scope(fixture)).unwrap();
    assert!(after_ack.unacknowledged.is_empty());
    assert!(after_ack.latest_propagation.is_some());
    json!({
        "outcome": json_value(&outcome),
        "before_ack_recovery": json_value(&before_ack),
        "acknowledgement": json_value(&acknowledgement),
        "after_ack_recovery": json_value(&after_ack),
    })
}

fn capture_case(
    case_id: &str,
    operation_id: OperationId,
    expected_code: &str,
    build: fn(&Fixture, OperationId) -> ProbeRequest,
) -> Value {
    let (db, fixture) = fixture();
    let latest_seed = seed_latest_propagation(
        &db,
        &fixture,
        operation(100 + operation_id.0.as_bytes()[15]),
    );
    let request = build(&fixture, operation_id);

    install_completion_failure(&db);
    let initial_error =
        apply(&db, &request).expect_err("trigger must leave an exact pending dispatch");
    let pending = discover_batch_recovery(&db, &recovery_scope(&fixture)).unwrap();
    assert_eq!(pending.unacknowledged.len(), 1);
    assert!(pending.latest_propagation.is_some());
    remove_completion_failure(&db);

    let resumed = resume_batch_operation(
        &db,
        &ResumeBatchOperationRequest {
            operation_id,
            project_id: fixture.project,
            actor_id: actor(),
        },
    )
    .unwrap();
    match &resumed {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, expected_code),
        outcome => panic!("{case_id} must resume as a core rejection, got {outcome:?}"),
    }
    let completed = discover_batch_recovery(&db, &recovery_scope(&fixture)).unwrap();
    assert_eq!(completed.unacknowledged.len(), 1);
    assert!(completed.latest_propagation.is_some());
    let acknowledgement = acknowledge_batch_operation(
        &db,
        &AcknowledgeBatchOperationRequest {
            operation_id,
            project_id: fixture.project,
            actor_id: actor(),
        },
    )
    .unwrap();
    let after_ack = discover_batch_recovery(&db, &recovery_scope(&fixture)).unwrap();
    assert!(after_ack.unacknowledged.is_empty());
    assert!(after_ack.latest_propagation.is_some());

    json!({
        "id": case_id,
        "operation_id": operation_id,
        "latest_seed": latest_seed,
        "initial_completion_error": initial_error,
        "pending_recovery": json_value(&pending),
        "resumed_outcome": json_value(&resumed),
        "completed_recovery": json_value(&completed),
        "acknowledgement": json_value(&acknowledgement),
        "after_ack_recovery": json_value(&after_ack),
    })
}

fn apply_scoped_direct(
    db: &Database,
    fixture: &Fixture,
    operation_id: OperationId,
) -> ApplyOutcome<BatchEditReceipt> {
    let outcome = apply_segment_batch(db, &valid_direct_request(fixture, operation_id)).unwrap();
    assert!(matches!(&outcome, ApplyOutcome::Applied { .. }));
    outcome
}

fn acknowledge(
    db: &Database,
    fixture: &Fixture,
    operation_id: OperationId,
) -> housecat_core::models::BatchOperationAcknowledgement {
    acknowledge_batch_operation(
        db,
        &AcknowledgeBatchOperationRequest {
            operation_id,
            project_id: fixture.project,
            actor_id: actor(),
        },
    )
    .unwrap()
}

fn latest_propagation_state(
    db: &Database,
    fixture: &Fixture,
) -> housecat_core::models::BatchRecoveryState {
    let recovery = discover_batch_recovery(db, &recovery_scope(fixture)).unwrap();
    assert!(recovery.unacknowledged.is_empty());
    assert!(recovery.latest_propagation.is_some());
    recovery
}

fn deleted_donor_ready_case() -> Value {
    let (db, fixture) = fixture();
    let propagation_id = operation(201);
    let propagation = apply_scoped_direct(&db, &fixture, propagation_id);
    let propagation_acknowledgement = acknowledge(&db, &fixture, propagation_id);
    SegmentRepository::new(&db)
        .delete_segment(&fixture.donor)
        .unwrap();
    let recovery = latest_propagation_state(&db, &fixture);
    let latest = recovery.latest_propagation.as_ref().unwrap();
    assert_eq!(latest.scope_file_id, Some(fixture.file));
    assert_eq!(latest.donors.len(), 1);
    assert_eq!(latest.donors[0].segment_id, fixture.donor);
    assert_eq!(latest.donors[0].file_id, None);
    assert_eq!(latest.targets.len(), 1);
    assert_eq!(latest.targets[0].segment_id, fixture.target_a);
    assert_eq!(latest.targets[0].file_id, Some(fixture.file));
    assert!(matches!(&latest.undo_state, RecoveredUndoState::Ready));
    json!({
        "id": "scoped_direct_deleted_donor_ready",
        "propagation_outcome": json_value(&propagation),
        "propagation_acknowledgement": json_value(&propagation_acknowledgement),
        "recovery": json_value(&recovery),
    })
}

fn deleted_target_conflicted_case() -> Value {
    let (db, fixture) = fixture();
    let propagation_id = operation(202);
    let propagation = apply_scoped_direct(&db, &fixture, propagation_id);
    let propagation_acknowledgement = acknowledge(&db, &fixture, propagation_id);
    SegmentRepository::new(&db)
        .delete_segment(&fixture.target_a)
        .unwrap();
    let recovery = latest_propagation_state(&db, &fixture);
    let latest = recovery.latest_propagation.as_ref().unwrap();
    assert_eq!(latest.scope_file_id, Some(fixture.file));
    assert_eq!(latest.donors.len(), 1);
    assert_eq!(latest.donors[0].file_id, Some(fixture.file));
    assert_eq!(latest.targets.len(), 1);
    assert_eq!(latest.targets[0].segment_id, fixture.target_a);
    assert_eq!(latest.targets[0].file_id, None);
    assert!(matches!(
        &latest.undo_state,
        RecoveredUndoState::Conflicted { entity_ids } if entity_ids == &vec![fixture.target_a]
    ));
    json!({
        "id": "scoped_direct_deleted_target_conflicted",
        "propagation_outcome": json_value(&propagation),
        "propagation_acknowledgement": json_value(&propagation_acknowledgement),
        "recovery": json_value(&recovery),
    })
}

fn undone_deleted_target_case() -> Value {
    let (db, fixture) = fixture();
    let propagation_id = operation(203);
    let propagation = apply_scoped_direct(&db, &fixture, propagation_id);
    let propagation_acknowledgement = acknowledge(&db, &fixture, propagation_id);
    let undo_id = operation(204);
    let undo = housecat_core::services::batch_edit::undo_segment_batch(
        &db,
        &UndoSegmentBatchRequest {
            operation_id: undo_id,
            actor_id: actor(),
            project_id: fixture.project,
            original_operation_id: propagation_id,
        },
    )
    .unwrap();
    assert!(matches!(&undo, ApplyOutcome::Applied { .. }));
    let undo_acknowledgement = acknowledge(&db, &fixture, undo_id);
    SegmentRepository::new(&db)
        .delete_segment(&fixture.target_a)
        .unwrap();
    let recovery = latest_propagation_state(&db, &fixture);
    let latest = recovery.latest_propagation.as_ref().unwrap();
    assert_eq!(latest.scope_file_id, Some(fixture.file));
    assert_eq!(latest.targets.len(), 1);
    assert_eq!(latest.targets[0].segment_id, fixture.target_a);
    assert_eq!(latest.targets[0].file_id, None);
    assert!(matches!(
        &latest.undo_state,
        RecoveredUndoState::Undone { undo_operation_id } if *undo_operation_id == undo_id
    ));
    json!({
        "id": "scoped_direct_undone_deleted_target_undone",
        "propagation_outcome": json_value(&propagation),
        "propagation_acknowledgement": json_value(&propagation_acknowledgement),
        "undo_outcome": json_value(&undo),
        "undo_acknowledgement": json_value(&undo_acknowledgement),
        "recovery": json_value(&recovery),
    })
}

fn write_new(path: &Path, bytes: &[u8]) {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap();
    file.write_all(bytes).unwrap();
}

#[test]
fn emits_core_generated_recovery_fixtures() {
    let output = PathBuf::from(
        std::env::var_os("HOUSECAT_RECOVERY_CORE_FIXTURES_OUTPUT")
            .expect("set an isolated fresh output directory"),
    );
    assert!(output.is_absolute(), "output must be absolute");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::create_dir(&output).expect("output must be fresh; never overwrite prior evidence");

    let cases = vec![
        capture_case(
            "empty_direct",
            operation(1),
            "empty_batch",
            request_empty_direct,
        ),
        capture_case(
            "negative_direct_source_revision",
            operation(2),
            "invalid_revision",
            request_negative_direct_source,
        ),
        capture_case(
            "negative_direct_target_revision",
            operation(3),
            "invalid_revision",
            request_negative_direct_target,
        ),
        capture_case("empty_grid", operation(4), "empty_grid", request_empty_grid),
        capture_case(
            "empty_group",
            operation(5),
            "empty_group",
            request_empty_group,
        ),
        capture_case(
            "duplicate_donor",
            operation(6),
            "duplicate_donor",
            request_duplicate_donor,
        ),
        capture_case(
            "duplicate_target",
            operation(7),
            "duplicate_target",
            request_duplicate_target,
        ),
        capture_case(
            "negative_grid_donor_revision",
            operation(8),
            "invalid_revision",
            request_negative_grid_donor,
        ),
        capture_case(
            "negative_grid_target_revision",
            operation(9),
            "invalid_revision",
            request_negative_grid_target,
        ),
        capture_case(
            "self_undo",
            operation(10),
            "invalid_original_operation",
            request_self_undo,
        ),
    ];
    let latest_propagation_lifecycle_cases = vec![
        deleted_donor_ready_case(),
        deleted_target_conflicted_case(),
        undone_deleted_target_case(),
    ];
    let artifact = json!({
        "artifact": "housecat-core-recovery-fixtures",
        "actor_id": ACTOR,
        "generation": "public-core-api-plus-test-only-completion-trigger",
        "cases": cases,
        "latest_propagation_lifecycle_cases": latest_propagation_lifecycle_cases,
    });
    write_new(
        &output.join("recovery-core-fixtures.json"),
        &serde_json::to_vec_pretty(&artifact).unwrap(),
    );
}
