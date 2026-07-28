//! QA (Quality Assurance) commands

use tauri::State;
use uuid::Uuid;

use housecat_core::core::QaEngine;
use housecat_core::db::SegmentRepository;
use housecat_core::models::{BatchQaResult, QaProfile, QaResult};

use super::AppState;

#[tauri::command]
pub async fn run_qa_check(
    state: State<'_, AppState>,
    segment_id: String,
    profile: Option<QaProfile>,
) -> Result<QaResult, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    
    let repo = SegmentRepository::new(&state.db);
    let segment = repo.get_segment(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Segment not found")?;
    
    let qa_profile = profile.unwrap_or_default();
    let engine = QaEngine::new(qa_profile);
    
    Ok(engine.check_segment(&segment))
}

#[tauri::command]
pub async fn run_batch_qa(
    state: State<'_, AppState>,
    project_id: String,
    profile: Option<QaProfile>,
) -> Result<BatchQaResult, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    
    let repo = SegmentRepository::new(&state.db);
    let segments = repo.list_segments_by_project(&uuid).map_err(|e| e.to_string())?;
    
    let qa_profile = profile.unwrap_or_default();
    let engine = QaEngine::new(qa_profile);
    
    Ok(engine.check_batch(&segments))
}

#[tauri::command]
pub async fn get_default_qa_profile() -> Result<QaProfile, String> {
    Ok(QaProfile::default())
}
