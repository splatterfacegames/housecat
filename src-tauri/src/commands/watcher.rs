//! File watcher commands

use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State};

use crate::watcher::ProjectWatcher;

/// Watcher state managed by Tauri
pub struct WatcherState {
    pub watcher: Arc<ProjectWatcher>,
}

impl WatcherState {
    pub fn new() -> Self {
        Self {
            watcher: Arc::new(ProjectWatcher::new()),
        }
    }
}

impl Default for WatcherState {
    fn default() -> Self {
        Self::new()
    }
}

#[tauri::command]
pub async fn start_watching_project(
    app_handle: AppHandle,
    state: State<'_, WatcherState>,
    project_id: String,
    project_path: String,
) -> Result<(), String> {
    log::info!("[Watcher Command] start_watching_project called for: {} at {}", project_id, project_path);
    let path = PathBuf::from(&project_path);

    if !path.exists() {
        log::error!("[Watcher Command] Path does not exist: {}", project_path);
        return Err(format!("Project path does not exist: {}", project_path));
    }

    let result = state.watcher.start_watching(app_handle, project_id, path);
    log::info!("[Watcher Command] start_watching result: {:?}", result.is_ok());
    result
}

#[tauri::command]
pub async fn stop_watching_project(
    state: State<'_, WatcherState>,
    project_id: String,
) -> Result<(), String> {
    state.watcher.stop_watching(&project_id)
}

#[tauri::command]
pub async fn is_watching_project(
    state: State<'_, WatcherState>,
    project_id: String,
) -> Result<bool, String> {
    Ok(state.watcher.is_watching(&project_id))
}
