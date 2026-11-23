//! Segmentation preview commands.
//!
//! What makes a segmentation rule editable in practice is being able to see
//! what it does *before* it rewrites a file. These are thin wrappers over
//! `housecat_core::services::segmentation`; the CLI subcommand and the MCP
//! `segmentation_preview` tool call the same service.

use tauri::State;
use uuid::Uuid;

use housecat_core::services::segmentation::{
    config_for, preview, preview_for_project, SegmentationPreview,
};

use super::AppState;

/// Preview the boundaries a project's own segmentation rules would produce.
///
/// Reads the project row; writes nothing, and touches no file.
#[tauri::command]
pub async fn preview_segmentation(
    state: State<'_, AppState>,
    project_id: String,
    text: String,
) -> Result<SegmentationPreview, String> {
    let project_id = Uuid::parse_str(&project_id).map_err(|error| error.to_string())?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        preview_for_project(&db, project_id, &text)
            .map_err(|error| format!("{}: {error}", error.code()))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Preview the boundaries a *candidate* settings object would produce, before
/// it is saved to the project.
///
/// This is the one that makes an editor useful: a translator types an
/// abbreviation exception, sees the boundary move, and only then commits it.
#[tauri::command]
pub async fn preview_segmentation_rules(
    settings: housecat_core::models::SegmentationSettings,
    source_lang: String,
    text: String,
) -> Result<SegmentationPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        preview(&config_for(&settings, &source_lang), &text)
            .map_err(|error| format!("{}: {error}", error.code()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use housecat_core::models::SegmentationSettings;

    use super::*;

    /// The command layer adds nothing to the service: an exception typed into
    /// a candidate settings object moves the boundary, and the service's
    /// machine code fronts any refusal.
    #[test]
    fn candidate_rules_preview_without_a_project() {
        let settings = SegmentationSettings {
            extra_abbreviations: vec!["Acme".into()],
            ..Default::default()
        };
        let previewed = preview(&config_for(&settings, "en"), "Acme. ships today. Next.").unwrap();
        assert_eq!(
            previewed
                .boundaries
                .iter()
                .map(|b| b.text.as_str())
                .collect::<Vec<_>>(),
            ["Acme. ships today.", "Next."]
        );
    }

    #[test]
    fn an_unknown_project_is_reported_by_code() {
        let db = housecat_core::Database::in_memory().unwrap();
        let error = preview_for_project(&db, Uuid::new_v4(), "One.").unwrap_err();
        assert_eq!(error.code(), "project_not_found");
    }
}
