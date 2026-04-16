//! Character Card Commands
//!
//! Tauri IPC commands for managing character cards (voice profiles).

use tauri::State;
use uuid::Uuid;

use crate::db::{CharacterCardRepository, CharacterCard, CharacterCardGroup};
use super::AppState;

// ============================================================
// Character Card Group Commands
// ============================================================

/// Create a new character card group
#[tauri::command]
pub async fn create_character_card_group(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
) -> Result<CharacterCardGroup, String> {
    let repo = CharacterCardRepository::new(&state.db);
    repo.create_group(name, description).map_err(|e| e.to_string())
}

/// Update a character card group
#[tauri::command]
pub async fn update_character_card_group(
    state: State<'_, AppState>,
    id: String,
    name: String,
    description: Option<String>,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = CharacterCardRepository::new(&state.db);
    repo.update_group(&uuid, name, description).map_err(|e| e.to_string())
}

/// Delete a character card group
#[tauri::command]
pub async fn delete_character_card_group(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = CharacterCardRepository::new(&state.db);
    repo.delete_group(&uuid).map_err(|e| e.to_string())
}

/// Get a character card group by ID
#[tauri::command]
pub async fn get_character_card_group(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<CharacterCardGroup>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = CharacterCardRepository::new(&state.db);
    repo.get_group(&uuid).map_err(|e| e.to_string())
}

/// List all character card groups
#[tauri::command]
pub async fn list_character_card_groups(
    state: State<'_, AppState>,
) -> Result<Vec<CharacterCardGroup>, String> {
    let repo = CharacterCardRepository::new(&state.db);
    repo.list_groups().map_err(|e| e.to_string())
}

// ============================================================
// Character Card Commands
// ============================================================

/// Create a new character card
#[tauri::command]
pub async fn create_character_card(
    state: State<'_, AppState>,
    group_id: Option<String>,
    name: String,
    voice_profile: String,
    vocabulary_notes: Option<String>,
    example_segment_ids: String,
) -> Result<CharacterCard, String> {
    let group_uuid = group_id
        .map(|id| Uuid::parse_str(&id))
        .transpose()
        .map_err(|e| e.to_string())?;

    let repo = CharacterCardRepository::new(&state.db);
    repo.create_card(group_uuid, name, voice_profile, vocabulary_notes, example_segment_ids)
        .map_err(|e| e.to_string())
}

/// Update a character card
#[tauri::command]
pub async fn update_character_card(
    state: State<'_, AppState>,
    id: String,
    group_id: Option<String>,
    name: String,
    voice_profile: String,
    vocabulary_notes: Option<String>,
    example_segment_ids: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let group_uuid = group_id
        .map(|id| Uuid::parse_str(&id))
        .transpose()
        .map_err(|e| e.to_string())?;

    let repo = CharacterCardRepository::new(&state.db);
    repo.update_card(&uuid, group_uuid, name, voice_profile, vocabulary_notes, example_segment_ids)
        .map_err(|e| e.to_string())
}

/// Delete a character card
#[tauri::command]
pub async fn delete_character_card(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = CharacterCardRepository::new(&state.db);
    repo.delete_card(&uuid).map_err(|e| e.to_string())
}

/// Get a character card by ID
#[tauri::command]
pub async fn get_character_card(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<CharacterCard>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = CharacterCardRepository::new(&state.db);
    repo.get_card(&uuid).map_err(|e| e.to_string())
}

/// List character cards, optionally filtered by group
#[tauri::command]
pub async fn list_character_cards(
    state: State<'_, AppState>,
    group_id: Option<String>,
) -> Result<Vec<CharacterCard>, String> {
    let group_uuid = group_id
        .map(|id| Uuid::parse_str(&id))
        .transpose()
        .map_err(|e| e.to_string())?;

    let repo = CharacterCardRepository::new(&state.db);
    repo.list_cards(group_uuid).map_err(|e| e.to_string())
}

/// List character cards assigned to a project
#[tauri::command]
pub async fn list_character_cards_for_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<CharacterCard>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = CharacterCardRepository::new(&state.db);
    repo.list_cards_for_project(&uuid).map_err(|e| e.to_string())
}

// ============================================================
// Project-Card Assignment Commands
// ============================================================

/// Assign a character card to a project
#[tauri::command]
pub async fn assign_character_card_to_project(
    state: State<'_, AppState>,
    project_id: String,
    character_card_id: String,
) -> Result<(), String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let card_uuid = Uuid::parse_str(&character_card_id).map_err(|e| e.to_string())?;

    let repo = CharacterCardRepository::new(&state.db);
    repo.assign_card_to_project(&project_uuid, &card_uuid).map_err(|e| e.to_string())
}

/// Unassign a character card from a project
#[tauri::command]
pub async fn unassign_character_card_from_project(
    state: State<'_, AppState>,
    project_id: String,
    character_card_id: String,
) -> Result<(), String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let card_uuid = Uuid::parse_str(&character_card_id).map_err(|e| e.to_string())?;

    let repo = CharacterCardRepository::new(&state.db);
    repo.unassign_card_from_project(&project_uuid, &card_uuid).map_err(|e| e.to_string())
}
