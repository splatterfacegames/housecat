//! Atomic propagation and exact-undo desktop commands.

use housecat_core::db::Database;
use housecat_core::models::{
    ActorId, ApplyOutcome, BatchEditIntent, BatchEditReceipt, BatchSegmentEditRequest,
    BatchSegmentPatch, OperationId, UndoSegmentBatchRequest,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use super::AppState;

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

#[tauri::command]
pub async fn apply_segment_batch(
    state: State<'_, AppState>,
    request: DesktopBatchEditRequest,
) -> Result<DesktopBatchEditResponse, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || apply_desktop_batch(&db, request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn undo_segment_batch(
    state: State<'_, AppState>,
    request: DesktopUndoBatchRequest,
) -> Result<DesktopBatchEditResponse, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || undo_desktop_batch(&db, request))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use housecat_core::db::run_migrations;
    use rusqlite::params;
    use serde_json::json;

    fn batch_wire() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../tests/fixtures/batch-edit-wire.json")).unwrap()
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
}
