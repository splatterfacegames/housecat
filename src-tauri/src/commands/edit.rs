//! Revision-checked desktop edit operations.

use housecat_core::db::Database;
use housecat_core::models::{
    ActorId, ApplyOutcome, DraftKey, EditReceipt, EditSegmentRequest, OperationId, RevisionToken,
    SegmentPatch,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use super::AppState;

/// Actor attribution belongs to the desktop adapter, never to the IPC caller.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopEditRequest {
    pub operation_id: OperationId,
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
    pub patch: SegmentPatch,
    pub draft_key: Option<DraftKey>,
}

#[derive(Debug, Serialize)]
pub struct DesktopEditResponse {
    pub operation_id: OperationId,
    pub outcome: ApplyOutcome<EditReceipt>,
}

fn apply_desktop_edit(
    db: &Database,
    request: DesktopEditRequest,
) -> Result<DesktopEditResponse, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::edit::apply_edit(
        db,
        &EditSegmentRequest {
            operation_id,
            actor_id: ActorId("desktop:local".to_string()),
            segment_id: request.segment_id,
            expected_revision: request.expected_revision,
            patch: request.patch,
            draft_key: request.draft_key,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopEditResponse {
        operation_id,
        outcome,
    })
}

#[tauri::command]
pub async fn apply_segment_edit(
    state: State<'_, AppState>,
    request: DesktopEditRequest,
) -> Result<DesktopEditResponse, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || apply_desktop_edit(&db, request))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use housecat_core::db::{run_migrations, Database};
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn desktop_edit_accepts_shared_frontend_wire_fixture() {
        let wire: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/edit-wire.json")).unwrap();
        let request: DesktopEditRequest = serde_json::from_value(wire.clone()).unwrap();
        let serialized_patch = serde_json::to_value(request.patch).unwrap();
        assert_eq!(serialized_patch["match_info"], wire["patch"]["match_info"]);
        assert_eq!(
            serialized_patch["append_note"],
            wire["patch"]["append_note"]
        );
    }

    #[test]
    fn desktop_edit_contract_preserves_identity_and_trusted_actor() {
        let db = Database::in_memory().unwrap();
        run_migrations(&db).unwrap();
        let project = Uuid::new_v4().to_string();
        let file = Uuid::new_v4().to_string();
        let segment = Uuid::new_v4().to_string();
        {
            let conn = db.get().unwrap();
            conn.execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?,'IPC','en','fr','.','{}')", [&project]).unwrap();
            conn.execute("INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')", [&file,&project]).unwrap();
            conn.execute("INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata) VALUES (?,?,?,0,'Source','',0,'draft','[]','{}')", [&segment,&file,&project]).unwrap();
        }
        let request = json!({
            "operation_id": Uuid::new_v4(), "segment_id": segment,
            "expected_revision": 0, "patch": {"target":{"set":"Translation"}}
        });
        let first =
            apply_desktop_edit(&db, serde_json::from_value(request.clone()).unwrap()).unwrap();
        let first = serde_json::to_value(first).unwrap();
        assert_eq!(first["operation_id"], request["operation_id"]);
        assert_eq!(
            first["outcome"]["applied"]["value"]["segment"]["revision"],
            1
        );
        assert_eq!(
            first["outcome"]["applied"]["value"]["segment"]["modified_by"],
            "desktop:local"
        );
        let retry =
            apply_desktop_edit(&db, serde_json::from_value(request.clone()).unwrap()).unwrap();
        assert_eq!(serde_json::to_value(retry).unwrap(), first);

        let mut stale = request.clone();
        stale["operation_id"] = json!(Uuid::new_v4());
        let conflict = apply_desktop_edit(&db, serde_json::from_value(stale).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(conflict).unwrap()["outcome"]["conflict"]["entity_ids"],
            json!([segment])
        );
        let mut reused = request;
        reused["patch"]["target"]["set"] = json!("Different");
        let rejected = apply_desktop_edit(&db, serde_json::from_value(reused).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(rejected).unwrap()["outcome"]["rejected"]["code"],
            "operation_id_reused"
        );
    }

    #[test]
    fn desktop_edit_wire_requires_revision_and_rejects_actor_spoofing() {
        let valid = json!({"operation_id":Uuid::new_v4(),"segment_id":Uuid::new_v4(),"expected_revision":0,"patch":{"target":{"set":"Text"}}});
        assert!(serde_json::from_value::<DesktopEditRequest>(valid.clone()).is_ok());
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove("expected_revision");
        assert!(serde_json::from_value::<DesktopEditRequest>(missing).is_err());
        let mut forged = valid.clone();
        forged["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopEditRequest>(forged).is_err());
        let mut malformed = valid;
        malformed["patch"]["status"] = json!({"set":"reviewd"});
        assert!(serde_json::from_value::<DesktopEditRequest>(malformed).is_err());
    }
}
