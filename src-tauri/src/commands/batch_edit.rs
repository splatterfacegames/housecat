//! Atomic propagation and exact-undo desktop commands.

use housecat_core::db::Database;
use housecat_core::models::{
    ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceipt, BatchRecoveryState,
    BatchSegmentEditRequest, BatchSegmentPatch, DiscoverBatchRecoveryRequest, GridPropagationGroup,
    GridPropagationRequest, OperationId, UndoSegmentBatchRequest,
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

#[derive(Debug, Serialize)]
pub struct DesktopBatchEditResponse {
    pub operation_id: OperationId,
    pub outcome: ApplyOutcome<BatchEditReceipt>,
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
                 (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,?,?,?, 'reviewed','[]','{}',?)",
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
                     (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
                     VALUES (?,?,?,?,?,'','draft','[]','{}',?)",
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
                 (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,0,'Repeated','Shared translation','reviewed','[]','{}',4)",
                params![donor, file, project],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO segments
                 (id,file_id,project_id,idx,source,target,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,1,'Repeated','Before','translated','[]','{}',7)",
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
}
