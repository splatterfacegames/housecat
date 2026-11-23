//! Revision-checked desktop edit operations.

use housecat_core::db::Database;
use housecat_core::models::{
    ActorId, ApplyOutcome, DraftKey, EditReceipt, EditReceiptV2, EditSegmentRequest,
    EditSegmentRequestV2, OperationId, RevisionToken, SegmentPatch, SegmentPatchV2,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use super::AppState;

/// Every desktop-originated edit is attributed to this actor.
const DESKTOP_ACTOR_ID: &str = "desktop:local";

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

/// Schema-2 wire request: [`EditSegmentRequestV2`] minus `actor_id`. The
/// `patch.target` field is [`housecat_core::models::TargetChangeV2`]'s serde
/// form — `"keep"`, `{"set": "text"}` or `"unset"` — so target presence is
/// always stated by the caller and never derived from the text.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopEditRequestV2 {
    pub operation_id: OperationId,
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
    pub patch: SegmentPatchV2,
    pub draft_key: Option<DraftKey>,
}

/// Schema-2 response. Deserializable so the shared wire fixture can prove the
/// receipt round-trips with its presence flag intact.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopEditResponseV2 {
    pub operation_id: OperationId,
    pub outcome: ApplyOutcome<EditReceiptV2>,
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

fn apply_desktop_edit_v2(
    db: &Database,
    request: DesktopEditRequestV2,
) -> Result<DesktopEditResponseV2, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::edit::apply_edit_v2(
        db,
        &EditSegmentRequestV2 {
            operation_id,
            actor_id: ActorId(DESKTOP_ACTOR_ID.to_string()),
            segment_id: request.segment_id,
            expected_revision: request.expected_revision,
            patch: request.patch,
            draft_key: request.draft_key,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopEditResponseV2 {
        operation_id,
        outcome,
    })
}

/// Version-fixed schema-2 edit. Never rebinds `apply_segment_edit`.
#[tauri::command]
pub async fn apply_segment_edit_v2(
    state: State<'_, AppState>,
    request: DesktopEditRequestV2,
) -> Result<DesktopEditResponseV2, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || apply_desktop_edit_v2(&db, request))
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

    // -- V2 (explicit target presence) ---------------------------------------

    fn v2_wire() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../tests/fixtures/edit-wire-v2.json")).unwrap()
    }

    fn absent_segment_database() -> (Database, String) {
        let db = Database::in_memory().unwrap();
        run_migrations(&db).unwrap();
        let project = Uuid::new_v4().to_string();
        let file = Uuid::new_v4().to_string();
        let segment = Uuid::new_v4().to_string();
        {
            let conn = db.get().unwrap();
            conn.execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?,'IPC v2','en','fr','.','{}')", [&project]).unwrap();
            conn.execute("INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')", [&file,&project]).unwrap();
            conn.execute("INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata) VALUES (?,?,?,0,'Source','',0,'draft','[]','{}')", [&segment,&file,&project]).unwrap();
        }
        (db, segment)
    }

    #[test]
    fn desktop_edit_v2_accepts_shared_frontend_wire_fixture() {
        let wire = v2_wire();
        let request: DesktopEditRequestV2 =
            serde_json::from_value(wire["request"].clone()).unwrap();
        let serialized_patch = serde_json::to_value(&request.patch).unwrap();
        assert_eq!(serialized_patch["target"], json!({"set": ""}));
        assert_eq!(
            serialized_patch["match_info"],
            wire["request"]["patch"]["match_info"]
        );
        assert_eq!(
            serialized_patch["append_note"],
            wire["request"]["patch"]["append_note"]
        );
        let unset: DesktopEditRequestV2 =
            serde_json::from_value(wire["unset_request"].clone()).unwrap();
        assert_eq!(
            serde_json::to_value(&unset.patch).unwrap()["target"],
            json!("unset")
        );
        // The response half of the fixture is the strict V2 receipt: it must
        // decode with presence and re-serialize to the same value.
        let response: DesktopEditResponseV2 =
            serde_json::from_value(wire["response"].clone()).unwrap();
        assert_eq!(serde_json::to_value(&response).unwrap(), wire["response"]);
        let mut missing_presence = wire["response"].clone();
        missing_presence["outcome"]["applied"]["value"]["segment"]
            .as_object_mut()
            .unwrap()
            .remove("target_present");
        assert!(serde_json::from_value::<DesktopEditResponseV2>(missing_presence).is_err());
    }

    #[test]
    fn desktop_edit_v2_set_empty_is_present_empty_and_replays_identically() {
        let (db, segment) = absent_segment_database();
        let request = json!({
            "operation_id": Uuid::new_v4(), "segment_id": segment,
            "expected_revision": 0, "patch": {"target":{"set":""}}
        });
        let first =
            apply_desktop_edit_v2(&db, serde_json::from_value(request.clone()).unwrap()).unwrap();
        let first = serde_json::to_value(first).unwrap();
        assert_eq!(first["operation_id"], request["operation_id"]);
        let snapshot = &first["outcome"]["applied"]["value"]["segment"];
        assert_eq!(first["outcome"]["applied"]["value"]["changed"], true);
        assert_eq!(snapshot["revision"], 1);
        assert_eq!(snapshot["target"], "");
        assert_eq!(snapshot["target_present"], true);
        assert_eq!(snapshot["modified_by"], "desktop:local");

        let retry =
            apply_desktop_edit_v2(&db, serde_json::from_value(request.clone()).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(retry).unwrap(),
            first,
            "same-ID retry must return the identical receipt"
        );

        let mut stale = request.clone();
        stale["operation_id"] = json!(Uuid::new_v4());
        let conflict =
            apply_desktop_edit_v2(&db, serde_json::from_value(stale).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(conflict).unwrap()["outcome"]["conflict"]["entity_ids"],
            json!([segment])
        );

        let mut unset = request;
        unset["operation_id"] = json!(Uuid::new_v4());
        unset["expected_revision"] = json!(1);
        unset["patch"]["target"] = json!("unset");
        let cleared =
            apply_desktop_edit_v2(&db, serde_json::from_value(unset).unwrap()).unwrap();
        let cleared = serde_json::to_value(cleared).unwrap();
        let snapshot = &cleared["outcome"]["applied"]["value"]["segment"];
        assert_eq!(snapshot["revision"], 2);
        assert_eq!(snapshot["target"], "");
        assert_eq!(snapshot["target_present"], false);
    }

    #[test]
    fn desktop_edit_v2_wire_requires_revision_and_rejects_actor_spoofing() {
        let valid = json!({"operation_id":Uuid::new_v4(),"segment_id":Uuid::new_v4(),"expected_revision":0,"patch":{"target":{"set":""}}});
        assert!(serde_json::from_value::<DesktopEditRequestV2>(valid.clone()).is_ok());
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove("expected_revision");
        assert!(serde_json::from_value::<DesktopEditRequestV2>(missing).is_err());
        let mut forged = valid.clone();
        forged["actor_id"] = json!("desktop:someone-else");
        assert!(serde_json::from_value::<DesktopEditRequestV2>(forged).is_err());
        let mut malformed = valid.clone();
        malformed["patch"]["status"] = json!({"set":"reviewd"});
        assert!(serde_json::from_value::<DesktopEditRequestV2>(malformed).is_err());
        // Presence is never derived: a bare string target is not a V2 change.
        let mut bare = valid;
        bare["patch"]["target"] = json!("");
        assert!(serde_json::from_value::<DesktopEditRequestV2>(bare).is_err());
    }

    /// The V2 wire shape that differs from V1 (`"unset"`) must never decode as
    /// a V1 request: sending it to the V1 command is a rejection, not a silent
    /// V1 apply. (`{"set": ""}` is shape-identical in both schemas; only the
    /// command name fixes its meaning, which is why the names are versioned.)
    #[test]
    fn v2_unset_wire_is_a_decode_rejection_for_the_v1_command() {
        let wire = v2_wire();
        assert!(serde_json::from_value::<DesktopEditRequest>(wire["unset_request"].clone()).is_err());
        assert!(serde_json::from_value::<DesktopEditRequestV2>(wire["unset_request"].clone()).is_ok());
        // And the V1 fixture is untouched by V2: it still decodes as V1.
        let v1: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/edit-wire.json")).unwrap();
        assert!(serde_json::from_value::<DesktopEditRequest>(v1).is_ok());
    }
}
