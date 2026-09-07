//! Project management commands

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;

use crate::core::segmentation::word_count;
use crate::core::{TmContext, TmEngine, TmEngineConfig};
use crate::db::{backup_project as write_project_backup, project_backup::restore_project_to, restore_project as restore_project_backup};
use crate::db::{ProjectRepository, SegmentRepository};
use crate::git::GitRepo;
use crate::models::translation_unit::TmMatchType;
use crate::models::{
    LanguageCode, MatchInfo, MatchType, Project, ProjectFile, ProjectStats, SegmentStatus,
};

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
    write_project_backup(&state.db, id, &PathBuf::from(destination)).map_err(|e| e.to_string())
}

/// Restore a project archive into the local database.
#[tauri::command]
pub async fn restore_project(
    state: State<'_, AppState>,
    archive: String,
) -> Result<String, String> {
    restore_project_backup(&state.db, &PathBuf::from(archive))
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

/// Pre-translation settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreTranslationSettings {
    /// Apply TM matches above this threshold
    pub tm_threshold: u8,
    /// Include 100% exact matches
    pub apply_exact_matches: bool,
    /// Include fuzzy matches (above threshold)
    pub apply_fuzzy_matches: bool,
    /// Include MT when no TM match found
    pub apply_mt: bool,
    /// MT provider to use: "deepl", "openai", "ollama"
    pub mt_provider: Option<String>,
    /// Only process untranslated segments
    pub only_untranslated: bool,
    /// Lock segments after pre-translation
    pub lock_after: bool,
    /// Status to set for pre-translated segments
    pub target_status: String,
}

impl Default for PreTranslationSettings {
    fn default() -> Self {
        Self {
            tm_threshold: 75,
            apply_exact_matches: true,
            apply_fuzzy_matches: true,
            apply_mt: false,
            mt_provider: None,
            only_untranslated: true,
            lock_after: false,
            target_status: "draft".to_string(),
        }
    }
}

/// Result of pre-translation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreTranslationResult {
    pub total_segments: u32,
    pub processed_segments: u32,
    pub exact_matches: u32,
    pub fuzzy_matches: u32,
    pub mt_translations: u32,
    pub skipped_segments: u32,
    pub errors: Vec<String>,
}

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

    // Get project info
    let project_repo = ProjectRepository::new(&state.db);
    let project = project_repo
        .get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;

    // Get all segments
    let segment_repo = SegmentRepository::new(&state.db);
    let segments = segment_repo
        .list_segments_by_project(&project_uuid)
        .map_err(|e| e.to_string())?;

    // Setup TM engine
    let config = TmEngineConfig {
        fuzzy_threshold: settings.tm_threshold,
        ..Default::default()
    };
    let engine = TmEngine::new(Arc::clone(&state.db), config);

    let mut result = PreTranslationResult {
        total_segments: segments.len() as u32,
        processed_segments: 0,
        exact_matches: 0,
        fuzzy_matches: 0,
        mt_translations: 0,
        skipped_segments: 0,
        errors: vec![],
    };

    let target_status = match settings.target_status.as_str() {
        "translated" => SegmentStatus::Translated,
        "reviewed" => SegmentStatus::Reviewed,
        _ => SegmentStatus::Draft,
    };

    for segment in segments {
        // Skip if already translated and only_untranslated is set
        if settings.only_untranslated && !segment.target.trim().is_empty() {
            result.skipped_segments += 1;
            continue;
        }

        // Skip locked segments
        if segment.locked {
            result.skipped_segments += 1;
            continue;
        }

        // Try to find TM match
        let context = TmContext {
            preceding_source: None, // Could enhance with actual context
            following_source: None,
            project_id: project_uuid,
            include_project_tm: true,
            fuzzy_threshold: Some(settings.tm_threshold),
            max_results: Some(1),
        // No voice scope resolved here yet; services::tm_match is the
        // caller that supplies one once a project enables voice.
        voice: None,
    };

        let matches = engine
            .find_matches(
                &segment.source,
                &project.source_lang,
                &project.target_lang,
                &tm_uuids,
                &context,
            )
            .unwrap_or_default();

        let mut applied = false;

        if let Some(best_match) = matches.first() {
            let is_exact = best_match.score >= 100;
            let is_fuzzy = best_match.score >= settings.tm_threshold && best_match.score < 100;

            if (is_exact && settings.apply_exact_matches)
                || (is_fuzzy && settings.apply_fuzzy_matches)
            {
                // Apply TM match
                let match_type = match best_match.match_type {
                    TmMatchType::ContextDouble => MatchType::ContextDouble,
                    TmMatchType::ContextSingle => MatchType::ContextSingle,
                    TmMatchType::Exact => MatchType::Exact,
                    // Demoted below 100 by the out-of-scope penalty, so
                    // `is_exact` above is already false and this can never be
                    // auto-applied as an exact match. Recorded as itself rather
                    // than flattened to fuzzy: the segment should say why its
                    // score is what it is.
                    TmMatchType::ExactOutOfVoice => MatchType::ExactOutOfVoice,
                    TmMatchType::Fuzzy => MatchType::Fuzzy,
                };

                let match_info = MatchInfo {
                    match_type,
                    score: best_match.score,
                    tu_id: best_match.tu.id,
                    tm_id: best_match.tu.tm_id,
                    from_client_tm: best_match.from_project_tm,
                    original_source: if is_fuzzy {
                        Some(best_match.tu.source.clone())
                    } else {
                        None
                    },
                };

                if let Err(e) = segment_repo.update_segment_with_match(
                    &segment.id,
                    &best_match.tu.target,
                    target_status,
                    Some(match_info),
                ) {
                    result
                        .errors
                        .push(format!("Segment {}: {}", segment.index, e));
                    continue;
                }

                result.processed_segments += 1;
                if is_exact {
                    result.exact_matches += 1;
                } else {
                    result.fuzzy_matches += 1;
                }
                applied = true;

                // Lock if requested
                if settings.lock_after {
                    let _ = segment_repo.set_segment_locked(&segment.id, true);
                }
            }
        }

        // If no TM match and MT is enabled, we could apply MT here
        // For now, we skip MT as it requires API keys which should be handled separately
        if !applied && settings.apply_mt {
            // MT would be applied here in a future enhancement
            // This requires async HTTP calls and API key management
            result.skipped_segments += 1;
        } else if !applied {
            result.skipped_segments += 1;
        }
    }

    Ok(result)
}
