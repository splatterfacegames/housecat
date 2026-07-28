//! Segment commands

use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;
use regex::Regex;

use housecat_core::db::SegmentRepository;
use housecat_core::models::{Segment, SegmentNote, SegmentStatus, NoteType};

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

#[tauri::command]
pub async fn add_segment_note(
    state: State<'_, AppState>,
    segment_id: String,
    content: String,
    note_type: String,
) -> Result<SegmentNote, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    
    let note_kind = match note_type.as_str() {
        "instruction" => NoteType::Instruction,
        "warning" => NoteType::Warning,
        "context" => NoteType::Context,
        _ => NoteType::Comment,
    };
    
    let note = SegmentNote::new(content, note_kind);
    let repo = SegmentRepository::new(&state.db);
    repo.add_segment_note(&uuid, &note).map_err(|e| e.to_string())?;
    
    Ok(note)
}

#[tauri::command]
pub async fn get_segment_notes(
    state: State<'_, AppState>,
    segment_id: String,
) -> Result<Vec<SegmentNote>, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    
    let segment = repo.get_segment(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Segment not found")?;
    
    Ok(segment.notes)
}

/// Find and replace settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindReplaceSettings {
    /// Text to find
    pub find_text: String,
    /// Text to replace with
    pub replace_text: String,
    /// Use regex pattern
    pub use_regex: bool,
    /// Case sensitive search
    pub case_sensitive: bool,
    /// Search in source (false = target only)
    pub search_in_source: bool,
    /// Search in target
    pub search_in_target: bool,
    /// Only search untranslated segments
    pub only_untranslated: bool,
    /// Preview only (don't apply changes)
    pub preview_only: bool,
}

/// Result of find operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindMatch {
    pub segment_id: String,
    pub segment_number: u32,
    pub field: String, // "source" or "target"
    pub match_text: String,
    pub context_before: String,
    pub context_after: String,
}

/// Result of find/replace operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindReplaceResult {
    pub matches: Vec<FindMatch>,
    pub total_matches: u32,
    pub replaced_count: u32,
    pub segments_affected: u32,
}

#[tauri::command]
pub async fn find_in_project(
    state: State<'_, AppState>,
    project_id: String,
    settings: FindReplaceSettings,
) -> Result<FindReplaceResult, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    
    let segment_repo = SegmentRepository::new(&state.db);
    let segments = segment_repo.list_segments_by_project(&project_uuid)
        .map_err(|e| e.to_string())?;
    
    // Build the search pattern
    let pattern = if settings.use_regex {
        if settings.case_sensitive {
            Regex::new(&settings.find_text)
        } else {
            Regex::new(&format!("(?i){}", &settings.find_text))
        }
    } else {
        let escaped = regex::escape(&settings.find_text);
        if settings.case_sensitive {
            Regex::new(&escaped)
        } else {
            Regex::new(&format!("(?i){}", escaped))
        }
    }.map_err(|e| format!("Invalid pattern: {}", e))?;
    
    let mut matches = Vec::new();
    let mut segments_with_matches = std::collections::HashSet::new();
    
    for segment in &segments {
        // Skip untranslated if setting is enabled
        if settings.only_untranslated && !segment.target.is_empty() {
            continue;
        }
        
        // Search in source
        if settings.search_in_source {
            for mat in pattern.find_iter(&segment.source) {
                let start = mat.start().saturating_sub(30);
                let end = (mat.end() + 30).min(segment.source.len());
                
                matches.push(FindMatch {
                    segment_id: segment.id.to_string(),
                    segment_number: segment.index,
                    field: "source".to_string(),
                    match_text: mat.as_str().to_string(),
                    context_before: segment.source[start..mat.start()].to_string(),
                    context_after: segment.source[mat.end()..end].to_string(),
                });
                segments_with_matches.insert(segment.id);
            }
        }
        
        // Search in target
        if settings.search_in_target {
            for mat in pattern.find_iter(&segment.target) {
                let start = mat.start().saturating_sub(30);
                let end = (mat.end() + 30).min(segment.target.len());
                
                matches.push(FindMatch {
                    segment_id: segment.id.to_string(),
                    segment_number: segment.index,
                    field: "target".to_string(),
                    match_text: mat.as_str().to_string(),
                    context_before: segment.target[start..mat.start()].to_string(),
                    context_after: segment.target[mat.end()..end].to_string(),
                });
                segments_with_matches.insert(segment.id);
            }
        }
    }
    
    Ok(FindReplaceResult {
        total_matches: matches.len() as u32,
        segments_affected: segments_with_matches.len() as u32,
        replaced_count: 0,
        matches,
    })
}

#[tauri::command]
pub async fn replace_in_project(
    state: State<'_, AppState>,
    project_id: String,
    settings: FindReplaceSettings,
) -> Result<FindReplaceResult, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    
    let segment_repo = SegmentRepository::new(&state.db);
    let segments = segment_repo.list_segments_by_project(&project_uuid)
        .map_err(|e| e.to_string())?;
    
    // Build the search pattern
    let pattern = if settings.use_regex {
        if settings.case_sensitive {
            Regex::new(&settings.find_text)
        } else {
            Regex::new(&format!("(?i){}", &settings.find_text))
        }
    } else {
        let escaped = regex::escape(&settings.find_text);
        if settings.case_sensitive {
            Regex::new(&escaped)
        } else {
            Regex::new(&format!("(?i){}", escaped))
        }
    }.map_err(|e| format!("Invalid pattern: {}", e))?;
    
    let mut replaced_count = 0u32;
    let mut segments_affected = 0u32;
    let mut matches = Vec::new();
    
    for segment in &segments {
        // Skip locked segments
        if segment.locked {
            continue;
        }
        
        // Skip untranslated if setting is enabled
        if settings.only_untranslated && !segment.target.is_empty() {
            continue;
        }
        
        let mut segment_modified = false;
        
        // Replace in target only (don't modify source)
        if settings.search_in_target && pattern.is_match(&segment.target) {
            let match_count = pattern.find_iter(&segment.target).count() as u32;
            replaced_count += match_count;
            
            let new_target = pattern.replace_all(&segment.target, &settings.replace_text).to_string();
            
            // Update the segment
            segment_repo.update_segment_target(&segment.id, &new_target, segment.status.clone())
                .map_err(|e| e.to_string())?;
            
            segment_modified = true;
            
            matches.push(FindMatch {
                segment_id: segment.id.to_string(),
                segment_number: segment.index,
                field: "target".to_string(),
                match_text: settings.find_text.clone(),
                context_before: "".to_string(),
                context_after: format!("→ {}", new_target),
            });
        }
        
        if segment_modified {
            segments_affected += 1;
        }
    }
    
    Ok(FindReplaceResult {
        total_matches: replaced_count,
        segments_affected,
        replaced_count,
        matches,
    })
}
