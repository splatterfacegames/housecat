//! Application settings commands

use tauri::State;
use serde::{Deserialize, Serialize};

use super::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: String,
    pub language: String,
    pub auto_save: bool,
    pub auto_save_interval: u32,
    pub show_source_preview: bool,
    pub show_target_preview: bool,
    pub font_size: u32,
    pub editor_font_family: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            language: "en".to_string(),
            auto_save: true,
            auto_save_interval: 60,
            show_source_preview: true,
            show_target_preview: true,
            font_size: 14,
            editor_font_family: "JetBrains Mono".to_string(),
        }
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let conn = state.db.get().map_err(|e| e.to_string())?;
    
    let result = conn.query_row(
        "SELECT value FROM app_settings WHERE key = 'settings'",
        [],
        |row| row.get::<_, String>(0),
    );
    
    match result {
        Ok(json) => serde_json::from_str(&json).map_err(|e| e.to_string()),
        Err(_) => Ok(AppSettings::default()),
    }
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    let conn = state.db.get().map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
    
    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('settings', ?)",
        [json],
    ).map_err(|e| e.to_string())?;
    
    Ok(())
}

#[tauri::command]
pub async fn get_data_directory() -> Result<String, String> {
    let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .ok_or("Could not determine data directory")?;
    
    let data_dir = dirs.data_dir();
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    
    Ok(data_dir.to_string_lossy().to_string())
}
