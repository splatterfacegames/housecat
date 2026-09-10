//! Glossary commands

use housecat_core::db::Database;
use housecat_core::services::terminology::{self, SegmentTerminology};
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

/// Recognize the project's approved terminology in one segment's text.
///
/// The desktop shell owns no matcher of its own: this is the same
/// `services::terminology` call the CLI, the MCP tool and QA make, so the
/// terms the editor underlines are exactly the terms QA will check.
pub(crate) fn recognize_terms(
    db: &Database,
    project_id: &Uuid,
    text: &str,
    target: Option<&str>,
) -> Result<SegmentTerminology, String> {
    terminology::recognize_project_text(db, project_id, text, target)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn find_matching_terms(
    state: State<'_, AppState>,
    project_id: String,
    text: String,
    target: Option<String>,
) -> Result<SegmentTerminology, String> {
    let project_id = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        recognize_terms(&db, &project_id, &text, target.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "glossary/glossary_tests.rs"]
mod glossary_tests;
