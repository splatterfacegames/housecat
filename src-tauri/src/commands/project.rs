//! Project management commands

use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;
use serde::{Deserialize, Serialize};

use crate::db::{Database, ProjectRepository, SegmentRepository};
use crate::models::{LanguageCode, Project, ProjectStats};
use crate::core::segmentation::word_count;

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

/// Detailed project statistics calculated in real-time
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailedProjectStats {
    // Segment counts
    pub total_segments: u32,
    pub translated_segments: u32,
    pub reviewed_segments: u32,
    pub approved_segments: u32,
    pub locked_segments: u32,
    pub untranslated_segments: u32,
    
    // Word counts
    pub total_source_words: u32,
    pub translated_source_words: u32,
    pub untranslated_source_words: u32,
    pub total_target_words: u32,
    
    // Character counts
    pub total_source_chars: u32,
    pub total_target_chars: u32,
    
    // Progress
    pub segment_progress: f32,
    pub word_progress: f32,
    
    // Match leverage (if available)
    pub exact_match_words: u32,
    pub fuzzy_match_words: u32,
    pub no_match_words: u32,
    pub mt_words: u32,
}

#[tauri::command]
pub async fn calculate_project_stats(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<DetailedProjectStats, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    
    let segment_repo = SegmentRepository::new(&state.db);
    let segments = segment_repo.list_segments_by_project(&uuid)
        .map_err(|e| e.to_string())?;
    
    let mut stats = DetailedProjectStats {
        total_segments: 0,
        translated_segments: 0,
        reviewed_segments: 0,
        approved_segments: 0,
        locked_segments: 0,
        untranslated_segments: 0,
        total_source_words: 0,
        translated_source_words: 0,
        untranslated_source_words: 0,
        total_target_words: 0,
        total_source_chars: 0,
        total_target_chars: 0,
        segment_progress: 0.0,
        word_progress: 0.0,
        exact_match_words: 0,
        fuzzy_match_words: 0,
        no_match_words: 0,
        mt_words: 0,
    };
    
    for segment in &segments {
        stats.total_segments += 1;
        
        let source_words = word_count(&segment.source) as u32;
        let target_words = word_count(&segment.target) as u32;
        
        stats.total_source_words += source_words;
        stats.total_target_words += target_words;
        stats.total_source_chars += segment.source.chars().count() as u32;
        stats.total_target_chars += segment.target.chars().count() as u32;
        
        if segment.locked {
            stats.locked_segments += 1;
        }
        
        // Count by status
        let is_translated = !segment.target.trim().is_empty();
        if is_translated {
            stats.translated_segments += 1;
            stats.translated_source_words += source_words;
        } else {
            stats.untranslated_segments += 1;
            stats.untranslated_source_words += source_words;
        }
        
        match segment.status {
            crate::models::SegmentStatus::Reviewed => stats.reviewed_segments += 1,
            crate::models::SegmentStatus::Approved => {
                stats.reviewed_segments += 1;
                stats.approved_segments += 1;
            }
            _ => {}
        }
        
        // Count by match type (leverage)
        if let Some(ref match_info) = segment.match_info {
            match match_info.match_type {
                crate::models::MatchType::Exact | 
                crate::models::MatchType::ContextSingle | 
                crate::models::MatchType::ContextDouble => {
                    stats.exact_match_words += source_words;
                }
                crate::models::MatchType::Fuzzy => {
                    stats.fuzzy_match_words += source_words;
                }
                crate::models::MatchType::MachineTranslation => {
                    stats.mt_words += source_words;
                }
                crate::models::MatchType::NoMatch => {
                    stats.no_match_words += source_words;
                }
            }
        } else {
            stats.no_match_words += source_words;
        }
    }
    
    // Calculate progress percentages
    if stats.total_segments > 0 {
        stats.segment_progress = (stats.translated_segments as f32 / stats.total_segments as f32) * 100.0;
    }
    if stats.total_source_words > 0 {
        stats.word_progress = (stats.translated_source_words as f32 / stats.total_source_words as f32) * 100.0;
    }
    
    Ok(stats)
}
