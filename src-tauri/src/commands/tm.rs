//! Translation Memory commands

use tauri::State;
use uuid::Uuid;

use housecat_core::db::TmRepository;
use housecat_core::models::{
    LanguageCode, TmMatch, TmType, TranslationMemory, TranslationUnit, VoiceScope,
};
use housecat_core::services::tm_match::{self, ConcordanceQuery, TmMatchQuery};
use housecat_core::services::tm_write;

use super::AppState;

#[tauri::command]
pub async fn create_tm(
    state: State<'_, AppState>,
    name: String,
    source_lang: String,
    target_lang: String,
    tm_type: String,
) -> Result<TranslationMemory, String> {
    let source = LanguageCode::new(&source_lang).map_err(|e| e.to_string())?;
    let target = LanguageCode::new(&target_lang).map_err(|e| e.to_string())?;
    
    let tm = match tm_type.as_str() {
        "master" => TranslationMemory::new_master(name, source, target),
        "project" => {
            // For project TM, we'd need a client_id - simplified here
            let mut tm = TranslationMemory::new_master(name, source, target);
            tm.tm_type = TmType::Project;
            tm
        }
        _ => TranslationMemory::new_master(name, source, target),
    };
    
    let repo = TmRepository::new(&state.db);
    repo.create_tm(&tm).map_err(|e| e.to_string())?;
    
    Ok(tm)
}

#[tauri::command]
pub async fn get_tm(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<TranslationMemory>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = TmRepository::new(&state.db);
    repo.get_tm(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_tms(
    state: State<'_, AppState>,
) -> Result<Vec<TranslationMemory>, String> {
    let repo = TmRepository::new(&state.db);
    repo.list_tms().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_tm(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = TmRepository::new(&state.db);
    repo.delete_tm(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn find_tm_matches(
    state: State<'_, AppState>,
    source_text: String,
    source_lang: String,
    target_lang: String,
    tm_ids: Vec<String>,
    project_id: String,
    preceding_source: Option<String>,
    following_source: Option<String>,
    fuzzy_threshold: Option<u8>,
    segment_id: Option<String>,
) -> Result<Vec<TmMatch>, String> {
    let query = TmMatchQuery {
        source_text,
        source_lang,
        target_lang,
        tm_ids,
        project_id,
        preceding_source,
        following_source,
        fuzzy_threshold,
        // Additive and optional. Omitting it — which every pre-Milestone-B
        // caller does — gives a lookup with no voice scope, identical to
        // before. Supplying it lets the engine demote a match that is the
        // right words in the wrong voice. The scope is derived from the
        // segment rather than accepted from the caller, so the frontend
        // cannot assert a voice the database disagrees with.
        segment_id,
        voice_scope: None,
    };

    tm_match::find_matches(&state.db, &query).map_err(|e| e.to_string())
}

/// Add a translation unit to a TM.
///
/// `voice_character_key` / `voice_phase_key` are additive and optional: the
/// existing frontend sends neither, and a call without them behaves exactly as
/// it did before — the unit is stored voice-neutral, as every pre-Milestone-B
/// unit is. Callers that know the voice a unit came from state it here; callers
/// that have a *segment* should prefer `add_segment_to_tm`, which derives the
/// scope rather than trusting the caller to.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn add_tu_to_tm(
    state: State<'_, AppState>,
    tm_id: String,
    source: String,
    target: String,
    source_lang: String,
    target_lang: String,
    context_prev: Option<String>,
    context_next: Option<String>,
    source_file: Option<String>,
    voice_character_key: Option<String>,
    voice_phase_key: Option<String>,
) -> Result<TranslationUnit, String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let src_lang = LanguageCode::new(&source_lang).map_err(|e| e.to_string())?;
    let tgt_lang = LanguageCode::new(&target_lang).map_err(|e| e.to_string())?;

    let mut tu = TranslationUnit::with_context(
        tm_uuid, src_lang, tgt_lang, source, target, context_prev, context_next
    );

    // Set the source filename in metadata
    if source_file.is_some() {
        tu.metadata.filename = source_file;
    }

    let scope = tm_write::normalize_scope(VoiceScope {
        character_key: voice_character_key,
        phase_key: voice_phase_key,
    });
    tu.voice_character_key = scope.character_key;
    tu.voice_phase_key = scope.phase_key;

    let repo = TmRepository::new(&state.db);
    repo.add_tu(&tu).map_err(|e| e.to_string())?;

    Ok(tu)
}

#[tauri::command]
pub async fn concordance_search(
    state: State<'_, AppState>,
    query: String,
    source_lang: String,
    target_lang: String,
    tm_ids: Vec<String>,
    limit: Option<usize>,
) -> Result<Vec<TranslationUnit>, String> {
    let query = ConcordanceQuery {
        query,
        source_lang,
        target_lang,
        tm_ids,
        limit,
    };

    tm_match::concordance_search(&state.db, &query).map_err(|e| e.to_string())
}
