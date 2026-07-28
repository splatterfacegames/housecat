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

    // Display options
    #[serde(default)]
    pub show_whitespace: bool,
    #[serde(default)]
    pub show_non_breaking_spaces: bool,
    #[serde(default)]
    pub show_bidi_chars: bool,
    #[serde(default)]
    pub show_paragraph_markers: bool,
    #[serde(default = "default_font_size")]
    pub source_font_size: u32,
    #[serde(default = "default_font_size")]
    pub target_font_size: u32,
    #[serde(default = "default_font_family")]
    pub source_font_family: String,
    #[serde(default = "default_font_family")]
    pub target_font_family: String,

    // Editor behavior
    #[serde(default = "default_true")]
    pub go_to_next_untranslated_after_confirm: bool,
    #[serde(default)]
    pub insert_source_on_empty: bool,
    #[serde(default = "default_true")]
    pub allow_translation_equal_source: bool,

    // Language preferences
    #[serde(default)]
    pub setup_completed: bool,
    #[serde(default)]
    pub preferred_languages: Vec<String>,
}

fn default_font_size() -> u32 { 14 }
fn default_font_family() -> String { "system-ui".to_string() }
fn default_true() -> bool { true }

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
            show_whitespace: false,
            show_non_breaking_spaces: false,
            show_bidi_chars: false,
            show_paragraph_markers: false,
            source_font_size: 14,
            target_font_size: 14,
            source_font_family: "system-ui".to_string(),
            target_font_family: "system-ui".to_string(),
            go_to_next_untranslated_after_confirm: true,
            insert_source_on_empty: false,
            allow_translation_equal_source: true,
            setup_completed: false,
            preferred_languages: vec![],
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

/// Create a manual backup of the database. Returns the backup file path.
#[tauri::command]
pub async fn backup_database(state: State<'_, AppState>) -> Result<String, String> {
    let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .ok_or("Could not determine data directory")?;
    let backups_dir = dirs.data_dir().join("backups");

    let conn = state.db.get().map_err(|e| e.to_string())?;
    let path = housecat_core::db::backup::backup_live(
        &conn,
        &backups_dir,
        housecat_core::db::backup::DEFAULT_KEEP,
    )?;

    Ok(path.to_string_lossy().to_string())
}

/// List existing database backups (filename, size in bytes), newest first
#[tauri::command]
pub async fn list_database_backups() -> Result<Vec<(String, u64)>, String> {
    let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .ok_or("Could not determine data directory")?;
    let backups_dir = dirs.data_dir().join("backups");

    if !backups_dir.exists() {
        return Ok(Vec::new());
    }

    let mut backups: Vec<(String, u64)> = std::fs::read_dir(&backups_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("housecat-") && name.ends_with(".db") {
                let size = e.metadata().ok()?.len();
                Some((name, size))
            } else {
                None
            }
        })
        .collect();

    backups.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(backups)
}
