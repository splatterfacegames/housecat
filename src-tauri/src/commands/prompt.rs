//! Translation Prompt commands

use tauri::State;
use uuid::Uuid;

use housecat_core::db::PromptRepository;
use housecat_core::models::{TranslationPrompt, PromptContext};

use super::AppState;

#[tauri::command]
pub async fn create_prompt(
    state: State<'_, AppState>,
    name: String,
    model_target: Option<String>,
    system_prompt: String,
    user_template: String,
    character_card_ids: Vec<String>,
) -> Result<TranslationPrompt, String> {
    // Parse character card IDs
    let card_ids: Result<Vec<Uuid>, _> = character_card_ids
        .iter()
        .map(|id| Uuid::parse_str(id))
        .collect();
    let card_ids = card_ids.map_err(|e| format!("Invalid character card ID: {}", e))?;

    let repo = PromptRepository::new(&state.db);
    repo.create_prompt(name, model_target, system_prompt, user_template, card_ids)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_prompt(
    state: State<'_, AppState>,
    id: String,
    model_target: Option<String>,
    system_prompt: String,
    user_template: String,
    character_card_ids: Vec<String>,
) -> Result<TranslationPrompt, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;

    // Parse character card IDs
    let card_ids: Result<Vec<Uuid>, _> = character_card_ids
        .iter()
        .map(|id| Uuid::parse_str(id))
        .collect();
    let card_ids = card_ids.map_err(|e| format!("Invalid character card ID: {}", e))?;

    let repo = PromptRepository::new(&state.db);
    repo.update_prompt(&uuid, model_target, system_prompt, user_template, card_ids)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_prompt(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<TranslationPrompt>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = PromptRepository::new(&state.db);
    repo.get_prompt(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_prompt_versions(
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<TranslationPrompt>, String> {
    let repo = PromptRepository::new(&state.db);
    repo.get_prompt_versions(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_prompts(
    state: State<'_, AppState>,
) -> Result<Vec<TranslationPrompt>, String> {
    let repo = PromptRepository::new(&state.db);
    repo.list_prompts().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_prompt(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = PromptRepository::new(&state.db);
    repo.delete_prompt(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn duplicate_prompt(
    state: State<'_, AppState>,
    id: String,
    new_name: String,
) -> Result<TranslationPrompt, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = PromptRepository::new(&state.db);
    repo.duplicate_prompt(&uuid, new_name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_latest_prompt_by_name(
    state: State<'_, AppState>,
    name: String,
) -> Result<Option<TranslationPrompt>, String> {
    let repo = PromptRepository::new(&state.db);
    repo.get_latest_by_name(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn render_prompt(
    state: State<'_, AppState>,
    id: String,
    source: String,
    target: Option<String>,
    character: Option<String>,
    context_before: Option<String>,
    context_after: Option<String>,
) -> Result<RenderedPrompt, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = PromptRepository::new(&state.db);

    let prompt = repo
        .get_prompt(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Prompt not found".to_string())?;

    let context = PromptContext {
        source,
        target,
        character,
        context_before,
        context_after,
    };

    let rendered_user = prompt.render_template(&context);

    Ok(RenderedPrompt {
        system_prompt: prompt.system_prompt.clone(),
        user_prompt: rendered_user,
    })
}

/// Rendered prompt result
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RenderedPrompt {
    pub system_prompt: String,
    pub user_prompt: String,
}
