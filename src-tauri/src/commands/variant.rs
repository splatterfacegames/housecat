//! Desktop IPC for editable document variants (L08-04).
//!
//! Thin wrappers over `housecat_core::services::variant`. The desktop shell
//! has no variant logic of its own: the CLI and the MCP server call exactly
//! the same service, so the three cannot drift.

use housecat_core::models::{
    ActorId, ApplyOutcome, DocumentUnitVariants, EditDocumentVariantReceipt,
    EditDocumentVariantRequest, OperationId, RevisionToken, VariantContent,
};
use housecat_core::state::AppState;
use housecat_core::Database;
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

const DESKTOP_ACTOR_ID: &str = "desktop:local";

/// Wire request: the contract's `EditDocumentVariantRequest` minus
/// `actor_id`, which the surface supplies.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopEditVariantRequest {
    pub operation_id: OperationId,
    pub file_id: Uuid,
    pub unit_id: Uuid,
    pub variant_id: Uuid,
    pub content: VariantContent,
    pub expected_variant_revision: RevisionToken,
    pub expected_source_epoch: RevisionToken,
    #[serde(default)]
    pub draft_key: Option<housecat_core::models::DraftKey>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopEditVariantResponse {
    pub operation_id: OperationId,
    pub outcome: ApplyOutcome<EditDocumentVariantReceipt>,
}

fn apply_desktop_variant_edit(
    db: &Database,
    request: DesktopEditVariantRequest,
) -> Result<DesktopEditVariantResponse, String> {
    let operation_id = request.operation_id;
    let outcome = housecat_core::services::variant::edit_document_variant(
        db,
        &EditDocumentVariantRequest {
            operation_id,
            actor_id: ActorId(DESKTOP_ACTOR_ID.to_string()),
            file_id: request.file_id,
            unit_id: request.unit_id,
            variant_id: request.variant_id,
            content: request.content,
            expected_variant_revision: request.expected_variant_revision,
            expected_source_epoch: request.expected_source_epoch,
            draft_key: request.draft_key,
        },
    )
    .map_err(|error| error.to_string())?;
    Ok(DesktopEditVariantResponse {
        operation_id,
        outcome,
    })
}

/// Edit exactly one form of a unit.
#[tauri::command]
pub async fn edit_document_variant(
    state: State<'_, AppState>,
    request: DesktopEditVariantRequest,
) -> Result<DesktopEditVariantResponse, String> {
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || apply_desktop_variant_edit(&db, request))
        .await
        .map_err(|error| error.to_string())?
}

/// Every form of a unit, with the tokens an edit must present back.
#[tauri::command]
pub async fn list_document_variants(
    state: State<'_, AppState>,
    unit_id: String,
) -> Result<Option<DocumentUnitVariants>, String> {
    let db = state.db.clone();
    let unit_id = Uuid::parse_str(&unit_id).map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        housecat_core::services::variant::read_unit_variants(&db, unit_id)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}
