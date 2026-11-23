//! Project management commands

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::State;
use uuid::Uuid;

use crate::core::segmentation::word_count;
use housecat_core::db::archive_store::AssetStore;
use housecat_core::services::archive::backup_project_v3;
// The legacy writer is gone from this adapter: `backup_project` always writes
// format 3 now. The legacy *readers* stay, because a translator's older archive
// must still restore.
use crate::db::{project_backup::restore_project_to, restore_project as restore_project_backup};
use crate::db::{ProjectRepository, SegmentRepository};
use crate::git::GitRepo;
use crate::models::{LanguageCode, Project, ProjectFile, ProjectStats};

/// Application state
// Defined in the core crate so the headless binary shares it; re-exported here
// because every command in this module refers to it by this path.
pub use housecat_core::state::AppState;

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

    let project_path = PathBuf::from(&path);

    // Create project directory if it doesn't exist
    if !project_path.exists() {
        std::fs::create_dir_all(&project_path)
            .map_err(|e| format!("Failed to create project directory: {e}"))?;
    }

    // Initialize git repository if not already a repo
    if !GitRepo::is_repo(&project_path) {
        GitRepo::init(&project_path)
            .map_err(|e| format!("Failed to initialize git repository: {e}"))?;
    }

    let project = Project::new(name, source, target, project_path);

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
pub async fn list_projects(state: State<'_, AppState>) -> Result<Vec<Project>, String> {
    let repo = ProjectRepository::new(&state.db);
    repo.list_projects().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_project(state: State<'_, AppState>, project: Project) -> Result<(), String> {
    let repo = ProjectRepository::new(&state.db);
    repo.update_project(&project).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_project(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = ProjectRepository::new(&state.db);
    repo.delete_project(&uuid).map_err(|e| e.to_string())
}

/// Back up a project and its database-owned translation data to a portable archive.
#[tauri::command]
pub async fn backup_project(
    state: State<'_, AppState>,
    project_id: String,
    destination: String,
) -> Result<(), String> {
    let id = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    // Format 3 is what a backup writes now: the complete-history archive. The
    // format-2 writer stays in the tree only because format-2 archives must
    // still restore.
    let store = AssetStore::for_database(&state.db);
    backup_project_v3(&state.db, &store, id, &PathBuf::from(destination))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Capture the whole workspace: every table, asset and journal, activating
/// none of it. The honest keep-everything path when a project archive cannot
/// admit something.
#[tauri::command]
pub async fn snapshot_workspace(
    state: State<'_, AppState>,
    destination: String,
) -> Result<(), String> {
    let store = AssetStore::for_database(&state.db);
    housecat_core::services::workspace_snapshot::snapshot_workspace(
        &state.db,
        &store,
        &PathBuf::from(destination),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Restore a workspace snapshot into a fresh directory. It never activates the
/// restored workspace, enables a provider, or replays an operation.
#[tauri::command]
pub async fn restore_workspace_snapshot(
    archive: String,
    workspace_dir: String,
) -> Result<(), String> {
    housecat_core::services::workspace_snapshot::restore_workspace_snapshot(
        &PathBuf::from(archive),
        &PathBuf::from(workspace_dir),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Restore a project archive into the local database.
#[tauri::command]
pub async fn restore_project(
    state: State<'_, AppState>,
    archive: String,
) -> Result<String, String> {
    // Dispatch on the archive's own manifest: a format-3 archive reaches the
    // successor reader, every older one the reader it was written for.
    let path = PathBuf::from(archive);
    if housecat_core::services::archive::is_successor_archive(&path).map_err(|e| e.to_string())? {
        let store = AssetStore::for_database(&state.db);
        let root = state.db.path().parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        return housecat_core::services::archive::restore_project_v3(&state.db, &store, &path, &root)
            .map(|receipt| receipt.project_id.to_string())
            .map_err(|e| e.to_string());
    }
    restore_project_backup(&state.db, &path)
        .map(|id| id.to_string())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_project_portable(
    state: State<'_, AppState>,
    archive: String,
    destination: String,
) -> Result<String, String> {
    restore_project_to(
        &state.db,
        &PathBuf::from(archive),
        Some(&PathBuf::from(destination)),
    )
    .map(|id| id.to_string())
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_project_files(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectFile>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = ProjectRepository::new(&state.db);
    repo.list_files(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_project_stats(
    state: State<'_, AppState>,
    id: String,
) -> Result<ProjectStats, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = ProjectRepository::new(&state.db);

    let project = repo
        .get_project(&uuid)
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
    let segments = segment_repo
        .list_segments_by_project(&uuid)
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

        // Translated is presence, not text: a deliberately blanked line is
        // translated; a never-translated one is not. Word and character
        // counts above stay text-based.
        let is_translated = segment.target_present;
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
                crate::models::MatchType::Exact
                | crate::models::MatchType::ContextSingle
                | crate::models::MatchType::ContextDouble => {
                    stats.exact_match_words += source_words;
                }
                // Counted as fuzzy leverage, not exact. The words matched, but
                // the voice did not, so the segment needed review and probably
                // rewriting. Counting it as exact would overstate leverage,
                // which is a number translators bill against.
                crate::models::MatchType::ExactOutOfVoice
                | crate::models::MatchType::Fuzzy => {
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
        stats.segment_progress =
            (stats.translated_segments as f32 / stats.total_segments as f32) * 100.0;
    }
    if stats.total_source_words > 0 {
        stats.word_progress =
            (stats.translated_source_words as f32 / stats.total_source_words as f32) * 100.0;
    }

    Ok(stats)
}

/// Pre-translation settings and result are the core service's own types: the
/// wire shape the frontend sends and receives, unchanged.
pub use housecat_core::services::pretranslate::{PreTranslationResult, PreTranslationSettings};

/// Pre-translate through `services::pretranslate::pretranslate_project`, the
/// single implementation the CLI runs too. Recipients are chosen on presence
/// (a present-empty target is protected), donors must carry text, and the
/// out-of-voice rule applies; the desktop no longer carries its own copy of
/// the loop with a text-emptiness predicate.
#[tauri::command]
pub async fn pretranslate_project(
    state: State<'_, AppState>,
    project_id: String,
    tm_ids: Vec<String>,
    settings: PreTranslationSettings,
) -> Result<PreTranslationResult, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let tm_uuids: Result<Vec<Uuid>, _> = tm_ids.iter().map(|id| Uuid::parse_str(id)).collect();
    let tm_uuids = tm_uuids.map_err(|e| e.to_string())?;
    housecat_core::services::pretranslate::pretranslate_project(
        &state.db,
        project_uuid,
        &tm_uuids,
        &settings,
    )
    .map_err(|e| e.to_string())
}
