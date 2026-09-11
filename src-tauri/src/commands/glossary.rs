//! Glossary commands

use tauri::State;
use uuid::Uuid;

use crate::db::GlossaryRepository;
use crate::models::{Glossary, GlossaryEntry, LanguageCode};

use super::AppState;

#[tauri::command]
pub async fn create_glossary(
    state: State<'_, AppState>,
    name: String,
    source_lang: String,
    target_lang: String,
) -> Result<Glossary, String> {
    let source = LanguageCode::new(&source_lang).map_err(|e| e.to_string())?;
    let target = LanguageCode::new(&target_lang).map_err(|e| e.to_string())?;
    
    let glossary = Glossary::new(name, source, target);
    
    let repo = GlossaryRepository::new(&state.db);
    repo.create_glossary(&glossary).map_err(|e| e.to_string())?;
    
    Ok(glossary)
}

#[tauri::command]
pub async fn get_glossary(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Glossary>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = GlossaryRepository::new(&state.db);
    repo.get_glossary(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_glossaries(
    state: State<'_, AppState>,
) -> Result<Vec<Glossary>, String> {
    let repo = GlossaryRepository::new(&state.db);
    repo.list_glossaries().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_glossary(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = GlossaryRepository::new(&state.db);
    repo.delete_glossary(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_glossary_entry(
    state: State<'_, AppState>,
    glossary_id: String,
    source_term: String,
    target_term: String,
) -> Result<GlossaryEntry, String> {
    let glossary_uuid = Uuid::parse_str(&glossary_id).map_err(|e| e.to_string())?;
    let entry = GlossaryEntry::new(glossary_uuid, source_term, target_term);
    
    let repo = GlossaryRepository::new(&state.db);
    repo.add_entry(&entry).map_err(|e| e.to_string())?;
    
    Ok(entry)
}

#[tauri::command]
pub async fn list_glossary_entries(
    state: State<'_, AppState>,
    glossary_id: String,
) -> Result<Vec<GlossaryEntry>, String> {
    let uuid = Uuid::parse_str(&glossary_id).map_err(|e| e.to_string())?;
    let repo = GlossaryRepository::new(&state.db);
    repo.list_entries(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_glossary_entry(
    state: State<'_, AppState>,
    entry: GlossaryEntry,
) -> Result<(), String> {
    let repo = GlossaryRepository::new(&state.db);
    repo.update_entry(&entry).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_glossary_entry(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = GlossaryRepository::new(&state.db);
    repo.delete_entry(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn find_matching_terms(
    state: State<'_, AppState>,
    text: String,
    glossary_ids: Vec<String>,
) -> Result<Vec<GlossaryEntry>, String> {
    let uuids: Result<Vec<Uuid>, _> = glossary_ids.iter()
        .map(|id| Uuid::parse_str(id))
        .collect();
    let uuids = uuids.map_err(|e| e.to_string())?;
    
    let repo = GlossaryRepository::new(&state.db);
    repo.find_matching_entries(&uuids, &text).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_glossary(
    state: State<'_, AppState>,
    glossary_id: String,
    file_path: String,
) -> Result<usize, String> {
    let glossary_uuid = Uuid::parse_str(&glossary_id).map_err(|e| e.to_string())?;
    let path = std::path::PathBuf::from(&file_path);

    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        housecat_core::services::glossary_io::import_tbx(&db, glossary_uuid, &path)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn export_glossary(
    state: State<'_, AppState>,
    glossary_id: String,
    output_path: String,
) -> Result<(), String> {
    let glossary_uuid = Uuid::parse_str(&glossary_id).map_err(|e| e.to_string())?;
    let path = std::path::PathBuf::from(&output_path);

    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        housecat_core::services::glossary_io::export_tbx(&db, glossary_uuid, &path)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}
