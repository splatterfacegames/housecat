//! Desktop adapters for the narrative character and phase library.
//!
//! The business rules remain in `housecat_core::services::character`; these
//! commands only validate IPC input, parse identifiers, and serialize the core
//! models unchanged for the desktop client.

use tauri::State;
use uuid::Uuid;

use crate::models::{Character, CharacterPhase};

use super::AppState;

fn parse_id(id: &str) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_| format!("Invalid ID: {id}"))
}

fn required_text(value: String, field: &str) -> Result<String, String> {
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err(format!("A narrative character needs a nonblank {field}"));
    }
    Ok(value)
}

#[tauri::command]
pub async fn list_characters(
    state: State<'_, AppState>,
) -> Result<Vec<Character>, String> {
    housecat_core::services::character::list_characters(&state.db).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_characters_for_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<Character>, String> {
    let project_id = parse_id(&project_id)?;
    housecat_core::services::character::list_characters_for_project(&state.db, &project_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_character_phases(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<Vec<CharacterPhase>, String> {
    let character_id = parse_id(&character_id)?;
    housecat_core::services::character::list_phases(&state.db, &character_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn create_character(
    state: State<'_, AppState>,
    key: String,
    name: String,
) -> Result<Character, String> {
    let key = required_text(key, "key")?;
    let name = required_text(name, "name")?;
    housecat_core::services::character::create_character(&state.db, &key, &name)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn link_character_to_project(
    state: State<'_, AppState>,
    project_id: String,
    character_id: String,
    default_phase_id: Option<String>,
) -> Result<(), String> {
    let project_id = parse_id(&project_id)?;
    let character_id = parse_id(&character_id)?;
    let default_phase_id = default_phase_id
        .as_deref()
        .map(parse_id)
        .transpose()?;

    housecat_core::services::character::link_to_project(
        &state.db,
        &project_id,
        &character_id,
        default_phase_id.as_ref(),
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn create_character_phase(
    state: State<'_, AppState>,
    character_id: String,
    key: String,
    name: String,
    phase_index: Option<i32>,
) -> Result<CharacterPhase, String> {
    let character_id = parse_id(&character_id)?;
    let key = required_text(key, "phase key")?;
    let name = required_text(name, "phase name")?;
    housecat_core::services::character::create_phase(&state.db, &character_id, &key, &name, phase_index)
        .map_err(|error| error.to_string())
}
