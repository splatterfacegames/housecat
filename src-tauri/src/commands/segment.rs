//! Segment commands

use tauri::State;
use uuid::Uuid;

use crate::db::SegmentRepository;
use crate::models::{Segment, SegmentStatus};

use super::AppState;

#[tauri::command]
pub async fn get_segment(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Segment>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.get_segment(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_segments_by_file(
    state: State<'_, AppState>,
    file_id: String,
) -> Result<Vec<Segment>, String> {
    let uuid = Uuid::parse_str(&file_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.list_segments_by_file(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_segments_by_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<Segment>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.list_segments_by_project(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_segment_target(
    state: State<'_, AppState>,
    id: String,
    target: String,
    status: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let segment_status = match status.as_str() {
        "draft" => SegmentStatus::Draft,
        "translated" => SegmentStatus::Translated,
        "reviewed" => SegmentStatus::Reviewed,
        "approved" => SegmentStatus::Approved,
        "rejected" => SegmentStatus::Rejected,
        _ => SegmentStatus::Draft,
    };
    
    let repo = SegmentRepository::new(&state.db);
    repo.update_segment_target(&uuid, &target, segment_status)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn confirm_segment(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.update_segment_status(&uuid, SegmentStatus::Reviewed)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn lock_segment(
    state: State<'_, AppState>,
    id: String,
    locked: bool,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.set_segment_locked(&uuid, locked).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_segment_with_context(
    state: State<'_, AppState>,
    id: String,
) -> Result<SegmentWithContext, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    
    let result = repo.get_segment_with_context(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Segment not found")?;
    
    Ok(SegmentWithContext {
        previous: result.0,
        current: result.1,
        next: result.2,
    })
}

#[derive(serde::Serialize)]
pub struct SegmentWithContext {
    pub previous: Option<Segment>,
    pub current: Segment,
    pub next: Option<Segment>,
}
