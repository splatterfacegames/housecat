//! Atomic propagation and exact-undo desktop commands.

use housecat_core::db::Database;
use housecat_core::models::{
    AcknowledgeBatchOperationRequest, ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceipt,
    BatchEditReceiptV2, BatchOperationAcknowledgement, BatchRecoveryState,
    BatchSegmentEditRequest, BatchSegmentEditRequestV2, BatchSegmentPatch, BatchSegmentPatchV2,
    DiscoverBatchRecoveryRequest, GridPropagationGroup, GridPropagationGroupV2,
    GridPropagationRequest, GridPropagationRequestV2, OperationId, ResumeBatchOperationRequest,
    ResumedBatchOutcome, UndoSegmentBatchRequest, UndoSegmentBatchRequestV2,
};
use serde::{Deserialize, Serialize};
use tauri::{State, WebviewWindow};
use tools_frontend_host_tauri::WindowHostBinding;
use uuid::Uuid;

use super::AppState;

const WORKSPACE_PANEL_ID: &str = "housecat.workspace";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopBatchEditRequest {
    pub operation_id: OperationId,
    pub intent: BatchEditIntent,
    pub project_id: Uuid,
    pub changes: Vec<BatchSegmentPatch>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopUndoBatchRequest {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub original_operation_id: OperationId,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopGridPropagationRequest {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub scope_file_id: Option<Uuid>,
    pub groups: Vec<GridPropagationGroup>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopBatchOperationRequest {
    pub operation_id: OperationId,
    pub project_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct DesktopBatchEditResponse {
    pub operation_id: OperationId,
    pub outcome: ApplyOutcome<BatchEditReceipt>,
}

// -- Schema 2 (explicit target presence) --------------------------------------
//
// Each request is the core V2 request minus `actor_id`; the adapter attributes
// every write to `desktop:local`. Presence travels inside the patches
// (`TargetChangeV2`) or is read live by the service (grid), never derived here.

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopBatchEditRequestV2 {
    pub operation_id: OperationId,
    pub intent: BatchEditIntent,
    pub project_id: Uuid,
    pub changes: Vec<BatchSegmentPatchV2>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopUndoBatchRequestV2 {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub original_operation_id: OperationId,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopGridPropagationRequestV2 {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub scope_file_id: Option<Uuid>,
    pub groups: Vec<GridPropagationGroupV2>,
}

#[derive(Debug, Serialize)]
pub struct DesktopBatchEditResponseV2 {
    pub operation_id: OperationId,
    pub outcome: ApplyOutcome<BatchEditReceiptV2>,
}

/// A resumed dispatch replays under its own stored schema, so the outcome is
/// tagged (`{"schema": "v1" | "v2", "outcome": ...}`) rather than lifted.
#[derive(Debug, Serialize)]
pub struct DesktopResumeBatchResponseV2 {
    pub operation_id: OperationId,
    pub outcome: ResumedBatchOutcome,
}

fn apply_desktop_batch_v2(
    db: &Database,
    request: DesktopBatchEditRequestV2,
) -> Result<DesktopBatchEditResponseV2, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::apply_segment_batch_v2(
        db,
        &BatchSegmentEditRequestV2 {
            operation_id,
            actor_id: ActorId("desktop:local".to_string()),
            intent: request.intent,
            project_id: request.project_id,
            changes: request.changes,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopBatchEditResponseV2 {
        operation_id,
        outcome,
    })
}

fn undo_desktop_batch_v2(
    db: &Database,
    request: DesktopUndoBatchRequestV2,
) -> Result<DesktopBatchEditResponseV2, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::undo_segment_batch_v2(
        db,
        &UndoSegmentBatchRequestV2 {
            operation_id,
            actor_id: ActorId("desktop:local".to_string()),
            project_id: request.project_id,
            original_operation_id: request.original_operation_id,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopBatchEditResponseV2 {
        operation_id,
        outcome,
    })
}

fn apply_desktop_grid_v2(
    db: &Database,
    request: DesktopGridPropagationRequestV2,
) -> Result<DesktopBatchEditResponseV2, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::apply_grid_propagation_v2(
        db,
        &GridPropagationRequestV2 {
            operation_id,
            actor_id: ActorId("desktop:local".to_string()),
            project_id: request.project_id,
            scope_file_id: request.scope_file_id,
            groups: request.groups,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopBatchEditResponseV2 {
        operation_id,
        outcome,
    })
}

fn resume_desktop_batch_operation_v2(
    db: &Database,
    request: DesktopBatchOperationRequest,
) -> Result<DesktopResumeBatchResponseV2, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::resume_batch_operation_v2(
        db,
        &ResumeBatchOperationRequest {
            operation_id,
            project_id: request.project_id,
            actor_id: ActorId("desktop:local".to_string()),
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopResumeBatchResponseV2 {
        operation_id,
        outcome,
    })
}

fn apply_desktop_batch(
    db: &Database,
    request: DesktopBatchEditRequest,
) -> Result<DesktopBatchEditResponse, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::apply_segment_batch(
        db,
        &BatchSegmentEditRequest {
            operation_id,
            actor_id: ActorId("desktop:local".to_string()),
            intent: request.intent,
            project_id: request.project_id,
            changes: request.changes,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopBatchEditResponse {
        operation_id,
        outcome,
    })
}

fn undo_desktop_batch(
    db: &Database,
    request: DesktopUndoBatchRequest,
) -> Result<DesktopBatchEditResponse, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::undo_segment_batch(
        db,
        &UndoSegmentBatchRequest {
            operation_id,
            actor_id: ActorId("desktop:local".to_string()),
            project_id: request.project_id,
            original_operation_id: request.original_operation_id,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopBatchEditResponse {
        operation_id,
        outcome,
    })
}

fn validate_batch_binding(project_id: Uuid, binding: &WindowHostBinding) -> Result<(), String> {
    if binding.app_id != "housecat" {
        return Err("batch mutation requires the HouseCat native host".to_string());
    }
    if binding.project_id != project_id.to_string() {
        return Err("batch mutation binding project does not match the request".to_string());
    }
    Ok(())
}

fn apply_desktop_grid(
    db: &Database,
    request: DesktopGridPropagationRequest,
) -> Result<DesktopBatchEditResponse, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::apply_grid_propagation_batch(
        db,
        &GridPropagationRequest {
            operation_id,
            actor_id: ActorId("desktop:local".to_string()),
            project_id: request.project_id,
            scope_file_id: request.scope_file_id,
            groups: request.groups,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopBatchEditResponse {
        operation_id,
        outcome,
    })
}

fn discover_desktop_batch_recovery(
    db: &Database,
    project_id: Uuid,
) -> Result<BatchRecoveryState, String> {
    housecat_core::services::batch_edit::discover_batch_recovery(
        db,
        &DiscoverBatchRecoveryRequest {
            project_id,
            actor_id: ActorId("desktop:local".to_string()),
        },
    )
    .map_err(|error| error.to_string())
}

fn resume_desktop_batch_operation(
    db: &Database,
    request: DesktopBatchOperationRequest,
) -> Result<DesktopBatchEditResponse, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::batch_edit::resume_batch_operation(
        db,
        &ResumeBatchOperationRequest {
            operation_id,
            project_id: request.project_id,
            actor_id: ActorId("desktop:local".to_string()),
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopBatchEditResponse {
        operation_id,
        outcome,
    })
}

fn acknowledge_desktop_batch_operation(
    db: &Database,
    request: DesktopBatchOperationRequest,
) -> Result<BatchOperationAcknowledgement, String> {
    housecat_core::services::batch_edit::acknowledge_batch_operation(
        db,
        &AcknowledgeBatchOperationRequest {
            operation_id: request.operation_id,
            project_id: request.project_id,
            actor_id: ActorId("desktop:local".to_string()),
        },
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn apply_segment_batch(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopBatchEditRequest,
    binding: WindowHostBinding,
) -> Result<DesktopBatchEditResponse, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            apply_desktop_batch(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn undo_segment_batch(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopUndoBatchRequest,
    binding: WindowHostBinding,
) -> Result<DesktopBatchEditResponse, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            undo_desktop_batch(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn apply_grid_propagation_batch(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopGridPropagationRequest,
    binding: WindowHostBinding,
) -> Result<DesktopBatchEditResponse, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            apply_desktop_grid(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn discover_batch_recovery(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<BatchRecoveryState, String> {
    let project_id = Uuid::parse_str(&project_id)
        .map_err(|error| format!("invalid batch recovery project ID: {error}"))?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || discover_desktop_batch_recovery(&db, project_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn resume_batch_operation(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopBatchOperationRequest,
    binding: WindowHostBinding,
) -> Result<DesktopBatchEditResponse, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            resume_desktop_batch_operation(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn acknowledge_batch_operation(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopBatchOperationRequest,
    binding: WindowHostBinding,
) -> Result<BatchOperationAcknowledgement, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            acknowledge_desktop_batch_operation(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

// -- Schema 2 commands. Version-fixed names; the V1 commands above are not
// rebound. `discover_batch_recovery` and `acknowledge_batch_operation` already
// carry the V2 recovery shapes (`unacknowledged_v2`, `latest_propagation_v2`)
// and are shared by both schemas, so they are not duplicated here.

#[tauri::command]
pub async fn apply_segment_batch_v2(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopBatchEditRequestV2,
    binding: WindowHostBinding,
) -> Result<DesktopBatchEditResponseV2, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            apply_desktop_batch_v2(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn undo_segment_batch_v2(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopUndoBatchRequestV2,
    binding: WindowHostBinding,
) -> Result<DesktopBatchEditResponseV2, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            undo_desktop_batch_v2(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn apply_grid_propagation_batch_v2(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopGridPropagationRequestV2,
    binding: WindowHostBinding,
) -> Result<DesktopBatchEditResponseV2, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            apply_desktop_grid_v2(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn resume_batch_operation_v2(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: DesktopBatchOperationRequest,
    binding: WindowHostBinding,
) -> Result<DesktopResumeBatchResponseV2, String> {
    validate_batch_binding(request.project_id, &binding)?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        tools_frontend_host_tauri::with_owned_panel(&window, &binding, WORKSPACE_PANEL_ID, || {
            resume_desktop_batch_operation_v2(&db, request)
        })
        .map_err(|error| error.to_string())?
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use housecat_core::db::run_migrations;
    use housecat_core::models::{RecoverableBatchOperation, RecoverableBatchRequest};
    use rusqlite::params;
    use serde_json::json;
    use std::collections::HashSet;

    fn batch_wire() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../tests/fixtures/batch-edit-wire.json")).unwrap()
    }

    fn grid_wire() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../tests/fixtures/grid-batch-wire.json")).unwrap()
    }

    fn grid_request() -> DesktopGridPropagationRequest {
        serde_json::from_value(grid_wire()["request"].clone()).unwrap()
    }

    fn grid_binding() -> WindowHostBinding {
        serde_json::from_value(grid_wire()["binding"].clone()).unwrap()
    }

    fn grid_database(request: &DesktopGridPropagationRequest) -> Database {
        let db = Database::in_memory().unwrap();
        run_migrations(&db).unwrap();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Grid IPC','en','ja','.','{}')",
            [request.project_id.to_string()],
        )
        .unwrap();

        let mut files = HashSet::new();
        for group in &request.groups {
            files.insert(group.donor_file_id);
            files.extend(group.targets.iter().map(|target| target.file_id));
        }
        for (index, file_id) in files.into_iter().enumerate() {
            conn.execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path)
                 VALUES (?,?,?,'xliff',?)",
                params![
                    file_id.to_string(),
                    request.project_id.to_string(),
                    format!("grid-{index}.xlf"),
                    format!("grid-{index}.xlf")
                ],
            )
            .unwrap();
        }

        let mut ordinal = 0_i64;
        for (group_index, group) in request.groups.iter().enumerate() {
            conn.execute(
                "INSERT INTO segments
                 (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,?,?,?,1, 'reviewed','[]','{}',?)",
                params![
                    group.donor_segment_id.to_string(),
                    group.donor_file_id.to_string(),
                    request.project_id.to_string(),
                    ordinal,
                    group.donor_expected_source,
                    format!("trusted donor translation {group_index}"),
                    group.donor_expected_revision.0,
                ],
            )
            .unwrap();
            ordinal += 1;
            for target in &group.targets {
                conn.execute(
                    "INSERT INTO segments
                     (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
                     VALUES (?,?,?,?,?,'',0,'draft','[]','{}',?)",
                    params![
                        target.segment_id.to_string(),
                        target.file_id.to_string(),
                        request.project_id.to_string(),
                        ordinal,
                        group.donor_expected_source,
                        target.expected_revision.0,
                    ],
                )
                .unwrap();
                ordinal += 1;
            }
        }
        drop(conn);
        db
    }

    fn direct_database(wire: &serde_json::Value) -> Database {
        let project = wire["project_id"].as_str().unwrap();
        let donor = wire["intent"]["source_segment_id"].as_str().unwrap();
        let target = wire["changes"][0]["segment_id"].as_str().unwrap();
        let file = Uuid::new_v4().to_string();
        let db = Database::in_memory().unwrap();
        run_migrations(&db).unwrap();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Recovery IPC','en','fr','.','{}')",
            [project],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path)
             VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
            params![file, project],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,0,'Repeated','Shared translation',1,'reviewed','[]','{}',4)",
            params![donor, file, project],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,1,'Repeated','Before',1,'translated','[]','{}',7)",
            params![target, file, project],
        )
        .unwrap();
        drop(conn);
        db
    }

    fn desktop_operation(
        operation_id: OperationId,
        project_id: Uuid,
    ) -> DesktopBatchOperationRequest {
        DesktopBatchOperationRequest {
            operation_id,
            project_id,
        }
    }

    fn acknowledged_at(db: &Database, operation_id: OperationId) -> Option<String> {
        db.get()
            .unwrap()
            .query_row(
                "SELECT acknowledged_at FROM operation_dispatches WHERE operation_id = ?",
                [operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn desktop_batch_accepts_the_frontend_wire_shape() {
        let wire = batch_wire();
        let request: DesktopBatchEditRequest = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(request.intent).unwrap(),
            wire["intent"]
        );
        assert_eq!(
            serde_json::to_value(request.changes[0].patch.clone()).unwrap()["target"],
            wire["changes"][0]["patch"]["target"]
        );
    }

    #[test]
    fn desktop_batch_and_undo_reject_actor_spoofing_and_unknown_fields() {
        let mut forged = batch_wire();
        forged["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopBatchEditRequest>(forged).is_err());

        let mut undo = json!({
            "operation_id": Uuid::new_v4(),
            "project_id": Uuid::new_v4(),
            "original_operation_id": Uuid::new_v4()
        });
        assert!(serde_json::from_value::<DesktopUndoBatchRequest>(undo.clone()).is_ok());
        undo["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopUndoBatchRequest>(undo).is_err());
    }

    #[test]
    fn desktop_recovery_requests_reject_actor_and_replacement_payloads() {
        let request = json!({
            "operation_id": Uuid::new_v4(),
            "project_id": Uuid::new_v4(),
        });
        assert!(serde_json::from_value::<DesktopBatchOperationRequest>(request.clone()).is_ok());

        for (field, value) in [
            ("actor_id", json!("desktop:someone-else")),
            ("request", grid_wire()["request"].clone()),
            ("changes", json!([])),
            ("groups", json!([])),
            ("original_operation_id", json!(Uuid::new_v4())),
        ] {
            let mut forged = request.clone();
            forged[field] = value;
            assert!(
                serde_json::from_value::<DesktopBatchOperationRequest>(forged).is_err(),
                "accepted forged recovery field {field}"
            );
        }
    }

    #[test]
    fn desktop_batch_owns_actor_attribution_and_replays_the_public_receipt() {
        let wire = batch_wire();
        let request: DesktopBatchEditRequest = serde_json::from_value(wire.clone()).unwrap();
        let project = wire["project_id"].as_str().unwrap();
        let donor = wire["intent"]["source_segment_id"].as_str().unwrap();
        let target = wire["changes"][0]["segment_id"].as_str().unwrap();
        let file = Uuid::new_v4().to_string();
        let db = Database::in_memory().unwrap();
        run_migrations(&db).unwrap();
        {
            let conn = db.get().unwrap();
            conn.execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
                 VALUES (?,'IPC','en','fr','.','{}')",
                [project],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path)
                 VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
                params![file, project],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO segments
                 (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,0,'Repeated','Shared translation',1,'reviewed','[]','{}',4)",
                params![donor, file, project],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO segments
                 (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,1,'Repeated','Before',1,'translated','[]','{}',7)",
                params![target, file, project],
            )
            .unwrap();
        }

        let first = apply_desktop_batch(&db, request).unwrap();
        let first_json = serde_json::to_value(&first).unwrap();
        assert_eq!(
            first_json["outcome"]["applied"]["value"]["changes"][0]["after"]["modified_by"],
            "desktop:local"
        );
        let replay = apply_desktop_batch(&db, serde_json::from_value(wire).unwrap()).unwrap();
        assert_eq!(serde_json::to_value(replay).unwrap(), first_json);
    }

    #[test]
    fn desktop_grid_accepts_the_shared_wire_and_rejects_forged_fields() {
        let fixture = grid_wire();
        let request: DesktopGridPropagationRequest =
            serde_json::from_value(fixture["request"].clone()).unwrap();
        assert_eq!(request.groups.len(), 2);
        assert_eq!(request.groups[0].targets.len(), 2);
        assert_eq!(request.groups[1].targets.len(), 1);
        assert_eq!(request.groups[0].donor_expected_source, "ファイルを開く 🐈");
        assert_eq!(request.groups[1].donor_expected_source, "حفظ الملف café");
        assert_eq!(
            request.groups[0].targets[0].segment_id.to_string(),
            fixture["request"]["groups"][0]["targets"][0]["segment_id"]
        );

        let mut forged_actor = fixture["request"].clone();
        forged_actor["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopGridPropagationRequest>(forged_actor).is_err());

        let mut unknown_group = fixture["request"].clone();
        unknown_group["groups"][0]["normalized_source"] = json!("forged");
        assert!(serde_json::from_value::<DesktopGridPropagationRequest>(unknown_group).is_err());

        let mut unknown_binding = fixture["binding"].clone();
        unknown_binding["renderer_owned_panels"] = json!([WORKSPACE_PANEL_ID]);
        assert!(serde_json::from_value::<WindowHostBinding>(unknown_binding).is_err());
        assert_eq!(WORKSPACE_PANEL_ID, "housecat.workspace");
    }

    #[test]
    fn desktop_grid_binding_rejects_wrong_app_and_project_before_core_work() {
        let request = grid_request();
        let binding = grid_binding();
        validate_batch_binding(request.project_id, &binding).unwrap();

        let wrong_app = WindowHostBinding {
            app_id: "other".to_string(),
            ..binding.clone()
        };
        assert!(validate_batch_binding(request.project_id, &wrong_app)
            .unwrap_err()
            .contains("HouseCat"));

        let wrong_project = WindowHostBinding {
            project_id: Uuid::new_v4().to_string(),
            ..binding
        };
        assert!(validate_batch_binding(request.project_id, &wrong_project)
            .unwrap_err()
            .contains("does not match"));
    }

    #[test]
    fn recovery_fixture_decodes_every_request_and_operation_variant() {
        let fixture = grid_wire();
        let recovery: BatchRecoveryState =
            serde_json::from_value(fixture["recovery"].clone()).unwrap();
        assert_eq!(recovery.unacknowledged.len(), 4);
        assert!(matches!(
            &recovery.unacknowledged[0],
            RecoverableBatchOperation::Pending {
                request: RecoverableBatchRequest::Direct(_),
                ..
            }
        ));
        assert!(matches!(
            &recovery.unacknowledged[1],
            RecoverableBatchOperation::Completed {
                request: RecoverableBatchRequest::Grid(_),
                outcome: ApplyOutcome::Conflict { .. },
                ..
            }
        ));
        assert!(matches!(
            &recovery.unacknowledged[2],
            RecoverableBatchOperation::Pending {
                request: RecoverableBatchRequest::Undo(_),
                ..
            }
        ));
        assert!(matches!(
            &recovery.unacknowledged[3],
            RecoverableBatchOperation::Unsupported {
                request_schema: 2,
                ..
            }
        ));
        assert_eq!(
            recovery.latest_propagation.unwrap().targets[2].file_id,
            None
        );
    }

    #[test]
    fn desktop_grid_applies_and_discovers_atomically_with_trusted_actor() {
        let request = grid_request();
        let operation_id = request.operation_id;
        let project_id = request.project_id;
        let expected_targets = request
            .groups
            .iter()
            .flat_map(|group| group.targets.iter().map(|target| target.segment_id))
            .collect::<Vec<_>>();
        let db = grid_database(&request);

        let response = apply_desktop_grid(&db, request).unwrap();
        assert_eq!(response.operation_id, operation_id);
        let receipt = match &response.outcome {
            ApplyOutcome::Applied {
                operation_id: applied_id,
                value,
            } => {
                assert_eq!(*applied_id, operation_id);
                value
            }
            _ => panic!("grid fixture should apply"),
        };
        assert_eq!(
            receipt
                .changes
                .iter()
                .map(|change| change.segment_id)
                .collect::<Vec<_>>(),
            expected_targets
        );
        assert!(receipt
            .changes
            .iter()
            .all(|change| change.after.modified_by.as_deref() == Some("desktop:local")));

        let recovery = discover_desktop_batch_recovery(&db, project_id).unwrap();
        assert!(matches!(
            &recovery.unacknowledged[0],
            RecoverableBatchOperation::Completed {
                operation_id: recovered_id,
                request: RecoverableBatchRequest::Grid(GridPropagationRequest {
                    actor_id,
                    ..
                }),
                outcome: ApplyOutcome::Applied { value, .. },
            } if *recovered_id == operation_id
                && actor_id.0 == "desktop:local"
                && value.changes.len() == 3
        ));
        let latest = recovery.latest_propagation.unwrap();
        assert_eq!(latest.operation_id, operation_id);
        assert_eq!(latest.receipt.changes.len(), 3);
    }

    #[test]
    fn stale_late_grid_target_causes_zero_prefix_writes() {
        let mut request = grid_request();
        request.operation_id = OperationId(Uuid::new_v4());
        let target_ids = request
            .groups
            .iter()
            .flat_map(|group| group.targets.iter().map(|target| target.segment_id))
            .collect::<Vec<_>>();
        let late_target = *target_ids.last().unwrap();
        let db = grid_database(&request);
        {
            let conn = db.get().unwrap();
            conn.execute(
                "UPDATE segments SET edit_revision = edit_revision + 1 WHERE id = ?",
                [late_target.to_string()],
            )
            .unwrap();
        }

        let response = apply_desktop_grid(&db, request).unwrap();
        assert!(matches!(
            response.outcome,
            ApplyOutcome::Conflict { entity_ids } if entity_ids == vec![late_target]
        ));
        let conn = db.get().unwrap();
        for target_id in target_ids {
            let target: String = conn
                .query_row(
                    "SELECT target FROM segments WHERE id = ?",
                    [target_id.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(target, "");
        }
    }

    #[test]
    fn desktop_resume_replays_completed_direct_and_pending_then_completed_grid() {
        let wire = batch_wire();
        let direct_request: DesktopBatchEditRequest = serde_json::from_value(wire.clone()).unwrap();
        let direct_operation = direct_request.operation_id;
        let direct_project = direct_request.project_id;
        let direct_db = direct_database(&wire);
        let direct = apply_desktop_batch(&direct_db, direct_request).unwrap();
        assert!(matches!(&direct.outcome, ApplyOutcome::Applied { .. }));
        let direct_replay = resume_desktop_batch_operation(
            &direct_db,
            desktop_operation(direct_operation, direct_project),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(direct_replay).unwrap(),
            serde_json::to_value(direct).unwrap()
        );
        let direct_ack = acknowledge_desktop_batch_operation(
            &direct_db,
            desktop_operation(direct_operation, direct_project),
        )
        .unwrap();
        let direct_ack_retry = acknowledge_desktop_batch_operation(
            &direct_db,
            desktop_operation(direct_operation, direct_project),
        )
        .unwrap();
        assert_eq!(direct_ack.operation_id, direct_operation);
        assert_eq!(direct_ack_retry.operation_id, direct_operation);
        assert_eq!(direct_ack.acknowledged_at, direct_ack_retry.acknowledged_at);
        assert_eq!(
            acknowledged_at(&direct_db, direct_operation).as_deref(),
            Some(direct_ack.acknowledged_at.as_str())
        );

        let grid_request = grid_request();
        let grid_operation = grid_request.operation_id;
        let grid_project = grid_request.project_id;
        let grid_db = grid_database(&grid_request);
        grid_db
            .get()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER fail_dispatch_completion
                 BEFORE UPDATE OF state ON operation_dispatches
                 WHEN OLD.operation_id = NEW.operation_id
                 BEGIN SELECT RAISE(ABORT, 'completion failure'); END;",
            )
            .unwrap();
        assert!(apply_desktop_grid(&grid_db, grid_request).is_err());
        assert!(acknowledge_desktop_batch_operation(
            &grid_db,
            desktop_operation(grid_operation, grid_project),
        )
        .is_err());
        assert_eq!(acknowledged_at(&grid_db, grid_operation), None);
        grid_db
            .get()
            .unwrap()
            .execute_batch("DROP TRIGGER fail_dispatch_completion")
            .unwrap();

        let resumed = resume_desktop_batch_operation(
            &grid_db,
            desktop_operation(grid_operation, grid_project),
        )
        .unwrap();
        assert!(matches!(&resumed.outcome, ApplyOutcome::Applied { .. }));
        let completed_replay = resume_desktop_batch_operation(
            &grid_db,
            desktop_operation(grid_operation, grid_project),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(completed_replay).unwrap(),
            serde_json::to_value(resumed).unwrap()
        );
    }

    #[test]
    fn desktop_acknowledgement_is_exact_and_rejects_unknown_or_foreign_scope() {
        let request = grid_request();
        let operation_id = request.operation_id;
        let project_id = request.project_id;
        let db = grid_database(&request);
        apply_desktop_grid(&db, request).unwrap();
        let desktop_request = desktop_operation(operation_id, project_id);

        let foreign_project = Uuid::new_v4();
        db.get()
            .unwrap()
            .execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
                 VALUES (?,'Foreign project','en','ja','.','{}')",
                [foreign_project.to_string()],
            )
            .unwrap();
        let wrong_project = desktop_operation(operation_id, foreign_project);
        assert!(resume_desktop_batch_operation(&db, wrong_project).is_err());
        assert!(acknowledge_desktop_batch_operation(&db, wrong_project).is_err());
        assert_eq!(acknowledged_at(&db, operation_id), None);

        let first = acknowledge_desktop_batch_operation(&db, desktop_request).unwrap();
        let retry = acknowledge_desktop_batch_operation(&db, desktop_request).unwrap();
        assert_eq!(first.operation_id, operation_id);
        assert_eq!(retry.operation_id, operation_id);
        assert_eq!(first.acknowledged_at, retry.acknowledged_at);
        assert_eq!(
            acknowledged_at(&db, operation_id).as_deref(),
            Some(first.acknowledged_at.as_str())
        );

        let unknown = desktop_operation(OperationId(Uuid::new_v4()), project_id);
        assert!(resume_desktop_batch_operation(&db, unknown).is_err());
        assert!(acknowledge_desktop_batch_operation(&db, unknown).is_err());

        let mut foreign_request = grid_request();
        foreign_request.operation_id = OperationId(Uuid::new_v4());
        let foreign_operation = foreign_request.operation_id;
        let foreign_project = foreign_request.project_id;
        let foreign_db = grid_database(&foreign_request);
        housecat_core::services::batch_edit::apply_grid_propagation_batch(
            &foreign_db,
            &GridPropagationRequest {
                operation_id: foreign_operation,
                actor_id: ActorId("desktop:foreign".to_string()),
                project_id: foreign_project,
                scope_file_id: foreign_request.scope_file_id,
                groups: foreign_request.groups,
            },
        )
        .unwrap();
        let local_request = desktop_operation(foreign_operation, foreign_project);
        assert!(resume_desktop_batch_operation(&foreign_db, local_request).is_err());
        assert!(acknowledge_desktop_batch_operation(&foreign_db, local_request).is_err());
        assert_eq!(acknowledged_at(&foreign_db, foreign_operation), None);
    }

    // -- V2 (explicit target presence) ---------------------------------------

    use housecat_core::models::ResumedBatchOutcome;

    fn grid_request_v2() -> DesktopGridPropagationRequestV2 {
        serde_json::from_value(grid_wire()["request"].clone()).unwrap()
    }

    #[test]
    fn desktop_batch_v2_accepts_the_wire_shape_and_rejects_actor_spoofing() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/target-state/batch-v2-request.json"
        ))
        .unwrap();
        let mut wire = fixture["request"].clone();
        assert!(
            serde_json::from_value::<DesktopBatchEditRequestV2>(wire.clone()).is_err(),
            "core request carries actor_id, which the desktop wire must refuse"
        );
        wire.as_object_mut().unwrap().remove("actor_id");
        let request: DesktopBatchEditRequestV2 = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(&request.changes[0].patch).unwrap()["target"],
            json!({"set": "x"})
        );
        let mut forged = wire.clone();
        forged["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopBatchEditRequestV2>(forged).is_err());

        // A V2 change that only V2 can express is a decode rejection for the
        // V1 request type, never a silent V1 apply.
        let mut unset = wire;
        unset["changes"][0]["patch"]["target"] = json!("unset");
        assert!(serde_json::from_value::<DesktopBatchEditRequest>(unset.clone()).is_err());
        assert!(serde_json::from_value::<DesktopBatchEditRequestV2>(unset).is_ok());

        let mut undo = json!({
            "operation_id": Uuid::new_v4(),
            "project_id": Uuid::new_v4(),
            "original_operation_id": Uuid::new_v4()
        });
        assert!(serde_json::from_value::<DesktopUndoBatchRequestV2>(undo.clone()).is_ok());
        undo["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopUndoBatchRequestV2>(undo).is_err());

        let mut grid = grid_wire()["request"].clone();
        assert!(serde_json::from_value::<DesktopGridPropagationRequestV2>(grid.clone()).is_ok());
        grid["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopGridPropagationRequestV2>(grid).is_err());
    }

    #[test]
    fn desktop_batch_v2_owns_actor_and_replays_presence_receipts_identically() {
        let mut wire = batch_wire();
        wire["operation_id"] = json!(Uuid::new_v4());
        let db = direct_database(&wire);
        let target = wire["changes"][0]["segment_id"].as_str().unwrap().to_string();
        {
            // Make the recipient absent so the receipt shows absent -> present.
            let conn = db.get().unwrap();
            conn.execute(
                "UPDATE segments SET target = '', target_present = 0 WHERE id = ?",
                [&target],
            )
            .unwrap();
        }
        let request: DesktopBatchEditRequestV2 = serde_json::from_value(wire.clone()).unwrap();
        let first = apply_desktop_batch_v2(&db, request).unwrap();
        let first_json = serde_json::to_value(&first).unwrap();
        let change = &first_json["outcome"]["applied"]["value"]["changes"][0];
        assert_eq!(change["before"]["target_present"], false);
        assert_eq!(change["after"]["target_present"], true);
        assert_eq!(change["after"]["target"], "Shared translation");
        assert_eq!(change["after"]["modified_by"], "desktop:local");
        let replay =
            apply_desktop_batch_v2(&db, serde_json::from_value(wire).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_string(&replay).unwrap(),
            serde_json::to_string(&first).unwrap()
        );
    }

    #[test]
    fn desktop_grid_v2_fills_absent_targets_and_undo_v2_returns_them_to_absent() {
        // The V2 grid request is shape-identical to V1 (identity and revisions
        // only); the presence semantics live in the service. Seed via V1.
        let db = grid_database(&grid_request());
        let request = grid_request_v2();
        let operation_id = request.operation_id;
        let project_id = request.project_id;

        let response = apply_desktop_grid_v2(&db, request).unwrap();
        assert_eq!(response.operation_id, operation_id);
        let receipt = match &response.outcome {
            ApplyOutcome::Applied { value, .. } => value,
            other => panic!("grid fixture should apply under V2: {other:?}"),
        };
        assert_eq!(receipt.changes.len(), 3);
        assert!(receipt.changes.iter().all(|change| {
            !change.before.target_present
                && change.after.target_present
                && !change.after.target.is_empty()
                && change.after.modified_by.as_deref() == Some("desktop:local")
        }));

        let resumed = resume_desktop_batch_operation_v2(
            &db,
            desktop_operation(operation_id, project_id),
        )
        .unwrap();
        assert!(matches!(
            &resumed.outcome,
            ResumedBatchOutcome::V2(ApplyOutcome::Applied { .. })
        ));
        assert_eq!(
            serde_json::to_value(&resumed).unwrap()["outcome"]["outcome"],
            serde_json::to_value(&response).unwrap()["outcome"]
        );
        assert_eq!(
            serde_json::to_value(&resumed).unwrap()["outcome"]["schema"],
            "v2"
        );

        let undo_id = OperationId(Uuid::new_v4());
        let undone = undo_desktop_batch_v2(
            &db,
            DesktopUndoBatchRequestV2 {
                operation_id: undo_id,
                project_id,
                original_operation_id: operation_id,
            },
        )
        .unwrap();
        let undone_receipt = match &undone.outcome {
            ApplyOutcome::Applied { value, .. } => value,
            other => panic!("undo should apply: {other:?}"),
        };
        assert_eq!(undone_receipt.changes.len(), 3);
        assert!(undone_receipt.changes.iter().all(|change| {
            change.before.target_present
                && !change.after.target_present
                && change.after.target.is_empty()
                && change.after.modified_by.as_deref() == Some("desktop:local")
        }));

        let recovery = discover_desktop_batch_recovery(&db, project_id).unwrap();
        assert_eq!(recovery.unacknowledged_v2.len(), 2);
        assert!(recovery.unacknowledged.is_empty());
    }

    #[test]
    fn desktop_resume_v2_replays_a_v1_dispatch_tagged_as_v1() {
        let wire = batch_wire();
        let request: DesktopBatchEditRequest = serde_json::from_value(wire.clone()).unwrap();
        let operation_id = request.operation_id;
        let project_id = request.project_id;
        let db = direct_database(&wire);
        let direct = apply_desktop_batch(&db, request).unwrap();
        let resumed =
            resume_desktop_batch_operation_v2(&db, desktop_operation(operation_id, project_id))
                .unwrap();
        let resumed_json = serde_json::to_value(&resumed).unwrap();
        assert_eq!(resumed_json["operation_id"], json!(operation_id));
        assert_eq!(resumed_json["outcome"]["schema"], "v1");
        assert_eq!(
            resumed_json["outcome"]["outcome"],
            serde_json::to_value(&direct).unwrap()["outcome"]
        );
        assert!(
            resumed_json["outcome"]["outcome"]["applied"]["value"]["changes"][0]["after"]
                .get("target_present")
                .is_none(),
            "a V1 receipt must not grow a presence field"
        );
    }
}
