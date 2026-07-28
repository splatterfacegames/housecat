//! Translation Memory commands

use std::sync::Arc;
use tauri::State;
use uuid::Uuid;

use housecat_core::core::{TmContext, TmEngine, TmEngineConfig};
use housecat_core::db::TmRepository;
use housecat_core::models::{LanguageCode, TmMatch, TmType, TranslationMemory, TranslationUnit};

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
) -> Result<Vec<TmMatch>, String> {
    let source = LanguageCode::new(&source_lang).map_err(|e| e.to_string())?;
    let target = LanguageCode::new(&target_lang).map_err(|e| e.to_string())?;
    
    let tm_uuids: Result<Vec<Uuid>, _> = tm_ids.iter()
        .map(|id| Uuid::parse_str(id))
        .collect();
    let tm_uuids = tm_uuids.map_err(|e| e.to_string())?;
    
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    
    let config = TmEngineConfig {
        fuzzy_threshold: fuzzy_threshold.unwrap_or(75),
        ..Default::default()
    };
    
    let engine = TmEngine::new(Arc::clone(&state.db), config);
    
    let context = TmContext {
        preceding_source,
        following_source,
        project_id: project_uuid,
        include_project_tm: true,
        fuzzy_threshold,
        max_results: Some(10),
    };
    
    engine.find_matches(&source_text, &source, &target, &tm_uuids, &context)
        .map_err(|e| e.to_string())
}

#[tauri::command]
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
    let source = LanguageCode::new(&source_lang).map_err(|e| e.to_string())?;
    let target = LanguageCode::new(&target_lang).map_err(|e| e.to_string())?;
    
    let tm_uuids: Result<Vec<Uuid>, _> = tm_ids.iter()
        .map(|id| Uuid::parse_str(id))
        .collect();
    let tm_uuids = tm_uuids.map_err(|e| e.to_string())?;
    
    let config = TmEngineConfig::default();
    let engine = TmEngine::new(Arc::clone(&state.db), config);
    
    engine.concordance_search(&query, &source, &target, &tm_uuids, limit.unwrap_or(50))
        .map_err(|e| e.to_string())
}
