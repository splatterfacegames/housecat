//! Project Context Commands
//!
//! Tauri IPC commands for managing project context (metadata, guidelines).

use std::path::PathBuf;
use tauri::State;
use uuid::Uuid;

use housecat_core::db::ProjectRepository;
use housecat_core::project_context::{ProjectContext, ProjectContextManager};
use super::AppState;

/// Helper to get ProjectContextManager for a project
fn get_manager(state: &AppState, project_id: &str) -> Result<ProjectContextManager, String> {
    let uuid = Uuid::parse_str(project_id)
        .map_err(|e| format!("Invalid project ID: {}", e))?;

    let repo = ProjectRepository::new(&state.db);
    let project = repo
        .get_project(&uuid)
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or_else(|| format!("Project not found: {}", project_id))?;

    let project_path = PathBuf::from(&project.path);
    Ok(ProjectContextManager::new(&project_path))
}

/// Get the project context
#[tauri::command]
pub async fn get_project_context(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectContext, String> {
    let manager = get_manager(&state, &project_id)?;
    manager.get_context()
}

/// Save/update the project context
#[tauri::command]
pub async fn save_project_context(
    state: State<'_, AppState>,
    project_id: String,
    context: ProjectContext,
) -> Result<(), String> {
    let manager = get_manager(&state, &project_id)?;

    // Update timestamp
    let mut context = context;
    context.updated_at = chrono::Utc::now().to_rfc3339();

    manager.save_context(&context)
}

/// Get the formatted context string for prompt injection
#[tauri::command]
pub async fn get_project_context_for_prompt(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    let manager = get_manager(&state, &project_id)?;
    let context = manager.get_context()?;
    Ok(context.to_prompt_context())
}
