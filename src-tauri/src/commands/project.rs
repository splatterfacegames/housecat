//! Project management commands

use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;

use crate::db::{Database, ProjectRepository};
use crate::models::{LanguageCode, Project, ProjectStats};

/// Application state
pub struct AppState {
    pub db: Arc<Database>,
}

#[tauri::command]
pub async fn create_project(
    state: State<'_, AppState>,
    name: String,
    source_lang: String,
    target_lang: String,
    path: String,
) -> Result<Project, String> {
    let source = LanguageCode::new(&source_lang).map_err(|e| e.to_string())?;
    let target = LanguageCode::new(&target_lang).map_err(|e| e.to_string())?;
    
    let project = Project::new(name, source, target, PathBuf::from(path));
    
    let repo = ProjectRepository::new(&state.db);
    repo.create_project(&project).map_err(|e| e.to_string())?;
    
    Ok(project)
}

#[tauri::command]
pub async fn get_project(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Project>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = ProjectRepository::new(&state.db);
    repo.get_project(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_projects(
    state: State<'_, AppState>,
) -> Result<Vec<Project>, String> {
    let repo = ProjectRepository::new(&state.db);
    repo.list_projects().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_project(
    state: State<'_, AppState>,
    project: Project,
) -> Result<(), String> {
    let repo = ProjectRepository::new(&state.db);
    repo.update_project(&project).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_project(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = ProjectRepository::new(&state.db);
    repo.delete_project(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_project_stats(
    state: State<'_, AppState>,
    id: String,
) -> Result<ProjectStats, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = ProjectRepository::new(&state.db);
    
    let project = repo.get_project(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;
    
    Ok(project.stats)
}
