//! Character Card Commands
//!
//! Tauri IPC commands for managing character cards (voice profiles).
//! Character cards are stored as JSON files in the project's `.housecat/characters/` directory.

use std::path::PathBuf;
use tauri::State;
use uuid::Uuid;

use housecat_core::character::{CharacterCardManager, CharacterCard, CharacterGroup, CharacterVoiceProfile};
use housecat_core::db::ProjectRepository;
use super::AppState;

/// Helper to get CharacterCardManager for a project
fn get_manager(state: &AppState, project_id: &str) -> Result<CharacterCardManager, String> {
    let uuid = Uuid::parse_str(project_id)
        .map_err(|e| format!("Invalid project ID: {}", e))?;

    let repo = ProjectRepository::new(&state.db);
    let project = repo
        .get_project(&uuid)
        .map_err(|e| format!("Failed to get project: {}", e))?
        .ok_or_else(|| format!("Project not found: {}", project_id))?;

    let project_path = PathBuf::from(&project.path);
    Ok(CharacterCardManager::new(&project_path))
}

// ============================================================
// Character Card Group Commands
// ============================================================

/// Create a new character card group
#[tauri::command]
pub async fn create_character_card_group(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
    description: Option<String>,
) -> Result<CharacterGroup, String> {
    let manager = get_manager(&state, &project_id)?;
    manager.create_group(name, description.unwrap_or_default())
}

/// Update a character card group
#[tauri::command]
pub async fn update_character_card_group(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
    name: String,
    description: Option<String>,
) -> Result<(), String> {
    let manager = get_manager(&state, &project_id)?;
    manager.update_group(&id, name, description.unwrap_or_default())
}

/// Delete a character card group
#[tauri::command]
pub async fn delete_character_card_group(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
) -> Result<(), String> {
    let manager = get_manager(&state, &project_id)?;
    manager.delete_group(&id)
}

/// List all character card groups
#[tauri::command]
pub async fn list_character_card_groups(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<CharacterGroup>, String> {
    let manager = get_manager(&state, &project_id)?;
    manager.list_groups()
}

// ============================================================
// Character Card Commands
// ============================================================

/// Create a new character card
#[tauri::command]
pub async fn create_character_card(
    state: State<'_, AppState>,
    project_id: String,
    group_id: Option<String>,
    name: String,
    voice_profile: CharacterVoiceProfile,
    vocabulary_notes: Option<String>,
    example_segment_ids: Option<Vec<String>>,
) -> Result<CharacterCard, String> {
    let manager = get_manager(&state, &project_id)?;
    manager.create_card(
        group_id.as_deref(),
        name,
        voice_profile,
        vocabulary_notes.unwrap_or_default(),
        example_segment_ids.unwrap_or_default(),
    )
}

/// Update a character card
#[tauri::command]
pub async fn update_character_card(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
    group_id: Option<String>,
    name: String,
    voice_profile: CharacterVoiceProfile,
    vocabulary_notes: Option<String>,
    example_segment_ids: Option<Vec<String>>,
) -> Result<(), String> {
    let manager = get_manager(&state, &project_id)?;
    manager.update_card(
        &id,
        group_id.as_deref(),
        name,
        voice_profile,
        vocabulary_notes.unwrap_or_default(),
        example_segment_ids.unwrap_or_default(),
    )
}

/// Delete a character card
#[tauri::command]
pub async fn delete_character_card(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
) -> Result<(), String> {
    let manager = get_manager(&state, &project_id)?;
    manager.delete_card(&id)
}

/// Get a character card by ID
#[tauri::command]
pub async fn get_character_card(
    state: State<'_, AppState>,
    project_id: String,
    id: String,
) -> Result<Option<CharacterCard>, String> {
    let manager = get_manager(&state, &project_id)?;
    manager.get_card(&id)
}

/// List character cards, optionally filtered by group
#[tauri::command]
pub async fn list_character_cards(
    state: State<'_, AppState>,
    project_id: String,
    group_id: Option<String>,
) -> Result<Vec<CharacterCard>, String> {
    let manager = get_manager(&state, &project_id)?;
    manager.list_cards(group_id.as_deref())
}

// ============================================================
// Import/Export Commands
// ============================================================

/// Import a character card from another project
#[tauri::command]
pub async fn import_character_card(
    state: State<'_, AppState>,
    source_project_id: String,
    target_project_id: String,
    card_id: String,
    target_group_id: Option<String>,
) -> Result<CharacterCard, String> {
    // Get the card from source project
    let source_manager = get_manager(&state, &source_project_id)?;
    let card = source_manager.export_card(&card_id)?;

    // Import to target project
    let target_manager = get_manager(&state, &target_project_id)?;
    target_manager.import_card(&card, target_group_id.as_deref())
}

/// List character cards from another project (for import picker)
#[tauri::command]
pub async fn list_importable_character_cards(
    state: State<'_, AppState>,
    source_project_id: String,
) -> Result<Vec<CharacterCard>, String> {
    let manager = get_manager(&state, &source_project_id)?;
    manager.list_cards(None)
}
