//! Emits on-disk core recovery databases for a future native recovery oracle.
//!
//! The adjacent runner temporarily copies this source into housecat-core's
//! integration-test directory. No production registration is added here.
use housecat_core::{
    db::Database,
    models::{
        AcknowledgeBatchOperationRequest, ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceipt,
        BatchRecoveryState, BatchSegmentEditRequest, BatchSegmentPatch,
        DiscoverBatchRecoveryRequest, FieldChange, GridPropagationGroup, GridPropagationRequest,
        GridPropagationTarget, OperationId, RevisionToken, SegmentPatch, SegmentStatus,
        UndoSegmentBatchRequest,
    },
    services::batch_edit::{
        acknowledge_batch_operation, apply_grid_propagation_batch, apply_segment_batch,
        discover_batch_recovery, resume_batch_operation, undo_segment_batch,
    },
};
use rusqlite::params;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const ACTOR: &str = "desktop:local";

struct Fixture {
    project_id: Uuid,
    file_id: Uuid,
    donor_id: Uuid,
    target_id: Uuid,
}

fn uuid(value: &str) -> Uuid {
    Uuid::parse_str(value).unwrap()
}

fn operation(number: u8) -> OperationId {
    OperationId(uuid(&format!("a0000000-0000-4000-8000-{number:012}")))
}

fn actor() -> ActorId {
    ActorId(ACTOR.to_string())
}

fn seed(source_path: PathBuf) -> (Database, Fixture) {
    assert!(!source_path.exists(), "source database path must be fresh");
    let db = Database::new(source_path).unwrap();
    let fixture = Fixture {
        project_id: uuid("11000000-0000-4000-8000-000000000001"),
        file_id: uuid("22000000-0000-4000-8000-000000000001"),
        donor_id: uuid("33000000-0000-4000-8000-000000000001"),
        target_id: uuid("44000000-0000-4000-8000-000000000001"),
    };
    let connection = db.get().unwrap();
    connection
        .execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Native recovery fixture','en','fr','.','{}')",
            [fixture.project_id.to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'native-recovery.xlf','xliff','native-recovery.xlf')",
            params![fixture.file_id.to_string(), fixture.project_id.to_string()],
        )
        .unwrap();
    for (id, index, target, revision) in [
        (fixture.donor_id, 0, "approved translation", 4_i64),
        (fixture.target_id, 1, "", 7_i64),
    ] {
        connection
            .execute(
                "INSERT INTO segments
                 (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,?,? ,?,'translated','[]','{}',?)",
                params![
                    id.to_string(),
                    fixture.file_id.to_string(),
                    fixture.project_id.to_string(),
                    index,
                    "Shared source",
                    target,
                    revision,
                ],
            )
            .unwrap();
    }
    drop(connection);
    (db, fixture)
}

fn direct_request(fixture: &Fixture, operation_id: OperationId) -> BatchSegmentEditRequest {
    BatchSegmentEditRequest {
        operation_id,
        actor_id: actor(),
        intent: BatchEditIntent::Propagation {
            source_segment_id: fixture.donor_id,
            source_expected_revision: RevisionToken(4),
            scope_file_id: Some(fixture.file_id),
        },
        project_id: fixture.project_id,
        changes: vec![BatchSegmentPatch {
            segment_id: fixture.target_id,
            expected_revision: RevisionToken(7),
            patch: SegmentPatch {
                target: FieldChange::Set("approved translation".to_string()),
                status: FieldChange::Set(SegmentStatus::Draft),
                ..SegmentPatch::default()
            },
        }],
    }
}

fn empty_direct_request(fixture: &Fixture, operation_id: OperationId) -> BatchSegmentEditRequest {
    BatchSegmentEditRequest {
        changes: Vec::new(),
        ..direct_request(fixture, operation_id)
    }
}

fn grid_request(fixture: &Fixture, operation_id: OperationId) -> GridPropagationRequest {
    GridPropagationRequest {
        operation_id,
        actor_id: actor(),
        project_id: fixture.project_id,
        scope_file_id: Some(fixture.file_id),
        groups: vec![GridPropagationGroup {
            donor_file_id: fixture.file_id,
            donor_segment_id: fixture.donor_id,
            donor_expected_revision: RevisionToken(4),
            donor_expected_source: "Shared source".to_string(),
            targets: vec![GridPropagationTarget {
                file_id: fixture.file_id,
                segment_id: fixture.target_id,
                expected_revision: RevisionToken(7),
            }],
        }],
    }
}

fn scope(fixture: &Fixture) -> DiscoverBatchRecoveryRequest {
    DiscoverBatchRecoveryRequest {
        project_id: fixture.project_id,
        actor_id: actor(),
    }
}

fn recovery(db: &Database, fixture: &Fixture) -> BatchRecoveryState {
    discover_batch_recovery(db, &scope(fixture)).unwrap()
}

fn json_value(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

fn ledger_rows(db: &Database) -> Value {
    let connection = db.get().unwrap();
    let mut dispatches_statement = connection
        .prepare(
            "SELECT operation_id,project_id,kind,actor_id,request_schema,request_sha256,
                    request_json,state,created_at,completed_at,acknowledged_at
             FROM operation_dispatches ORDER BY operation_id",
        )
        .unwrap();
    let dispatches = dispatches_statement
        .query_map([], |row| {
            let operation_id: String = row.get(0)?;
            let project_id: String = row.get(1)?;
            let kind: String = row.get(2)?;
            let actor_id: String = row.get(3)?;
            let request_schema: i64 = row.get(4)?;
            let request_sha256: String = row.get(5)?;
            let request_json: String = row.get(6)?;
            let state: String = row.get(7)?;
            let created_at: String = row.get(8)?;
            let completed_at: Option<String> = row.get(9)?;
            let acknowledged_at: Option<String> = row.get(10)?;
            Ok(json!({
                "operation_id": operation_id,
                "project_id": project_id,
                "kind": kind,
                "actor_id": actor_id,
                "request_schema": request_schema,
                "request_sha256": request_sha256,
                "request_json": request_json,
                "state": state,
                "created_at": created_at,
                "completed_at": completed_at,
                "acknowledged_at": acknowledged_at,
            }))
        })
        .unwrap()
        .map(|row| row.unwrap())
        .collect::<Vec<_>>();
    let mut operations_statement = connection
        .prepare(
            "SELECT id,kind,actor_id,request_schema,request_sha256,request_json,outcome_json,
                    created_at,committed_at FROM operations ORDER BY id",
        )
        .unwrap();
    let operations = operations_statement
        .query_map([], |row| {
            let id: String = row.get(0)?;
            let kind: String = row.get(1)?;
            let actor_id: String = row.get(2)?;
            let request_schema: i64 = row.get(3)?;
            let request_sha256: String = row.get(4)?;
            let request_json: String = row.get(5)?;
            let outcome_json: String = row.get(6)?;
            let created_at: String = row.get(7)?;
            let committed_at: String = row.get(8)?;
            Ok(json!({
                "id": id,
                "kind": kind,
                "actor_id": actor_id,
                "request_schema": request_schema,
                "request_sha256": request_sha256,
                "request_json": request_json,
                "outcome_json": outcome_json,
                "created_at": created_at,
                "committed_at": committed_at,
            }))
        })
        .unwrap()
        .map(|row| row.unwrap())
        .collect::<Vec<_>>();
    let mut changes_statement = connection
        .prepare(
            "SELECT operation_id,ordinal,entity_kind,entity_id,before_revision,after_revision,
                    before_json,after_json FROM operation_changes ORDER BY operation_id,ordinal",
        )
        .unwrap();
    let changes = changes_statement
        .query_map([], |row| {
            let operation_id: String = row.get(0)?;
            let ordinal: i64 = row.get(1)?;
            let entity_kind: String = row.get(2)?;
            let entity_id: String = row.get(3)?;
            let before_revision: Option<i64> = row.get(4)?;
            let after_revision: Option<i64> = row.get(5)?;
            let before_json: Option<String> = row.get(6)?;
            let after_json: Option<String> = row.get(7)?;
            Ok(json!({
                "operation_id": operation_id,
                "ordinal": ordinal,
                "entity_kind": entity_kind,
                "entity_id": entity_id,
                "before_revision": before_revision,
                "after_revision": after_revision,
                "before_json": before_json,
                "after_json": after_json,
            }))
        })
        .unwrap()
        .map(|row| row.unwrap())
        .collect::<Vec<_>>();
    json!({
        "operation_dispatches": dispatches,
        "operations": operations,
        "operation_changes": changes,
    })
}

fn snapshot(db: &Database, fixture: &Fixture) -> Value {
    json!({
        "rows": ledger_rows(db),
        "recovery": json_value(&recovery(db, fixture)),
    })
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn export_database(db: &Database, fixture: &Fixture, output: &Path, file_name: &str) -> Value {
    let path = output.join(file_name);
    assert!(!path.exists(), "database output must be new");
    let rows_before_reopen = ledger_rows(db);
    let recovery_before_reopen = json_value(&recovery(db, fixture));
    db.backup(&path).unwrap();
    let reopened = Database::new(path.clone()).unwrap();
    assert_eq!(rows_before_reopen, ledger_rows(&reopened));
    assert_eq!(
        recovery_before_reopen,
        json_value(&recovery(&reopened, fixture))
    );
    drop(reopened);
    let bytes = fs::read(&path).unwrap();
    json!({
        "file": file_name,
        "bytes": bytes.len(),
        "sha256": digest(&bytes),
    })
}

fn source_path(output: &Path, file_name: &str) -> PathBuf {
    output.join(format!(".{file_name}.source.sqlite"))
}

fn remove_source_database(path: &Path, output: &Path) {
    assert_eq!(path.parent(), Some(output));
    for candidate in [
        path.to_path_buf(),
        PathBuf::from(format!("{}-wal", path.display())),
        PathBuf::from(format!("{}-shm", path.display())),
    ] {
        if candidate.exists() {
            fs::remove_file(candidate).unwrap();
        }
    }
}

fn install_completion_failure(db: &Database) {
    db.get()
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER fail_dispatch_completion
             BEFORE UPDATE OF state ON operation_dispatches
             BEGIN SELECT RAISE(ABORT, 'native fixture completion failure'); END;",
        )
        .unwrap();
}

fn remove_completion_failure(db: &Database) {
    db.get()
        .unwrap()
        .execute_batch("DROP TRIGGER fail_dispatch_completion")
        .unwrap();
}

fn acknowledge(db: &Database, fixture: &Fixture, operation_id: OperationId) -> Value {
    json_value(
        &acknowledge_batch_operation(
            db,
            &AcknowledgeBatchOperationRequest {
                operation_id,
                project_id: fixture.project_id,
                actor_id: actor(),
            },
        )
        .unwrap(),
    )
}

fn undo(
    db: &Database,
    fixture: &Fixture,
    operation_id: OperationId,
    original: OperationId,
) -> Value {
    let outcome = undo_segment_batch(
        db,
        &UndoSegmentBatchRequest {
            operation_id,
            actor_id: actor(),
            project_id: fixture.project_id,
            original_operation_id: original,
        },
    )
    .unwrap();
    assert!(matches!(&outcome, ApplyOutcome::Applied { .. }));
    json_value(&outcome)
}

fn pending_grid_fixture(output: &Path) -> Value {
    let source = source_path(output, "pending-grid");
    let (db, fixture) = seed(source.clone());
    let operation_id = operation(1);
    install_completion_failure(&db);
    let completion_error = apply_grid_propagation_batch(&db, &grid_request(&fixture, operation_id))
        .expect_err("completion trigger must leave a pending grid dispatch")
        .to_string();
    let prelaunch = snapshot(&db, &fixture);
    remove_completion_failure(&db);
    let database = export_database(&db, &fixture, output, "pending-grid.sqlite");

    let resumed = resume_batch_operation(
        &db,
        &housecat_core::models::ResumeBatchOperationRequest {
            operation_id,
            project_id: fixture.project_id,
            actor_id: actor(),
        },
    )
    .unwrap();
    assert!(matches!(&resumed, ApplyOutcome::Applied { .. }));
    let after_resume = snapshot(&db, &fixture);
    let acknowledgement = acknowledge(&db, &fixture, operation_id);
    let after_acknowledgement = snapshot(&db, &fixture);
    let undo_id = operation(2);
    let undo_outcome = undo(&db, &fixture, undo_id, operation_id);
    let after_undo = snapshot(&db, &fixture);
    let undo_acknowledgement = acknowledge(&db, &fixture, undo_id);
    let after_undo_acknowledgement = snapshot(&db, &fixture);
    let record = json!({
        "id": "pending_grid_resume",
        "database": database,
        "operation_id": operation_id,
        "undo_operation_id": undo_id,
        "prelaunch_completion_error": completion_error,
        "prelaunch_rows": prelaunch["rows"].clone(),
        "prelaunch_recovery": prelaunch["recovery"].clone(),
        "expected_after_resume": { "outcome": json_value(&resumed), "state": after_resume },
        "expected_after_acknowledgement": { "acknowledgement": acknowledgement, "state": after_acknowledgement },
        "expected_after_undo": { "outcome": undo_outcome, "state": after_undo },
        "expected_after_undo_acknowledgement": { "acknowledgement": undo_acknowledgement, "state": after_undo_acknowledgement },
    });
    drop(db);
    remove_source_database(&source, output);
    record
}

fn completed_applied_fixture(output: &Path) -> Value {
    let source = source_path(output, "completed-applied");
    let (db, fixture) = seed(source.clone());
    let operation_id = operation(3);
    let outcome = apply_segment_batch(&db, &direct_request(&fixture, operation_id)).unwrap();
    assert!(matches!(&outcome, ApplyOutcome::Applied { .. }));
    let prelaunch = snapshot(&db, &fixture);
    let database = export_database(&db, &fixture, output, "completed-applied.sqlite");

    let acknowledgement = acknowledge(&db, &fixture, operation_id);
    let after_acknowledgement = snapshot(&db, &fixture);
    let undo_id = operation(4);
    let undo_outcome = undo(&db, &fixture, undo_id, operation_id);
    let after_undo = snapshot(&db, &fixture);
    let undo_acknowledgement = acknowledge(&db, &fixture, undo_id);
    let after_undo_acknowledgement = snapshot(&db, &fixture);
    let record = json!({
        "id": "completed_applied_unacknowledged",
        "database": database,
        "operation_id": operation_id,
        "undo_operation_id": undo_id,
        "prelaunch_outcome": json_value(&outcome),
        "prelaunch_rows": prelaunch["rows"].clone(),
        "prelaunch_recovery": prelaunch["recovery"].clone(),
        "expected_after_acknowledgement": { "acknowledgement": acknowledgement, "state": after_acknowledgement },
        "expected_after_undo": { "outcome": undo_outcome, "state": after_undo },
        "expected_after_undo_acknowledgement": { "acknowledgement": undo_acknowledgement, "state": after_undo_acknowledgement },
    });
    drop(db);
    remove_source_database(&source, output);
    record
}

fn completed_rejected_fixture(output: &Path) -> Value {
    let source = source_path(output, "completed-rejected");
    let (db, fixture) = seed(source.clone());
    let operation_id = operation(5);
    let outcome = apply_segment_batch(&db, &empty_direct_request(&fixture, operation_id)).unwrap();
    assert!(matches!(&outcome, ApplyOutcome::Rejected { .. }));
    let prelaunch = snapshot(&db, &fixture);
    let database = export_database(&db, &fixture, output, "completed-rejected.sqlite");

    let acknowledgement = acknowledge(&db, &fixture, operation_id);
    let after_acknowledgement = snapshot(&db, &fixture);
    let record = json!({
        "id": "completed_rejected_unacknowledged",
        "database": database,
        "operation_id": operation_id,
        "prelaunch_outcome": json_value(&outcome),
        "prelaunch_rows": prelaunch["rows"].clone(),
        "prelaunch_recovery": prelaunch["recovery"].clone(),
        "expected_after_acknowledgement": { "acknowledgement": acknowledgement, "state": after_acknowledgement },
    });
    drop(db);
    remove_source_database(&source, output);
    record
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
fn emits_native_recovery_databases() {
    let output = PathBuf::from(
        std::env::var_os("HOUSECAT_NATIVE_RECOVERY_FIXTURES_OUTPUT")
            .expect("set an isolated fresh output directory"),
    );
    assert!(output.is_absolute(), "output must be absolute");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::create_dir(&output).expect("output must be fresh; never overwrite native fixtures");
    let fixtures = vec![
        pending_grid_fixture(&output),
        completed_applied_fixture(&output),
        completed_rejected_fixture(&output),
    ];
    write_new(
        &output.join("native-recovery-manifest.json"),
        &serde_json::to_vec_pretty(&json!({
            "artifact": "housecat-native-recovery-fixtures",
            "actor_id": ACTOR,
            "fixtures": fixtures,
        }))
        .unwrap(),
    );
}
