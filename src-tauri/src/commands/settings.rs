//! Application settings commands

use tauri::State;
use serde::{Deserialize, Serialize};

use super::AppState;

/// Structured, non-sensitive details emitted by the frontend when a command
/// fails.  The frontend applies an allow-list to `context`; this command keeps
/// the envelope stable for log collectors and support bundles.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendFailureDiagnostic {
    pub command: String,
    #[serde(default)]
    pub operation: String,
    pub operation_id: String,
    pub correlation_id: String,
    pub normalized_error: String,
    #[serde(default)]
    pub context: serde_json::Value,
}

#[tauri::command]
pub async fn record_backend_failure(diagnostic: BackendFailureDiagnostic) -> Result<(), String> {
    let encoded = serde_json::to_string(&diagnostic).map_err(|error| error.to_string())?;
    log::error!(target: "housecat::diagnostic", "backend_failure {}", encoded);
    Ok(())
}

/// Every field the settings UI writes has to live here: the payload is stored
/// verbatim, so a field missing from this struct is silently dropped on save and
/// comes back `undefined` on the next launch.
///
/// `serde(default)` keeps rows written by older builds loadable.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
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
    pub show_whitespace: bool,
    pub show_non_breaking_spaces: bool,
    pub show_bidi_chars: bool,
    pub show_paragraph_markers: bool,
    pub source_font_size: u32,
    pub target_font_size: u32,
    pub source_font_family: String,
    pub target_font_family: String,

    // Editor behavior
    pub go_to_next_untranslated_after_confirm: bool,
    pub insert_source_on_empty: bool,
    pub allow_translation_equal_source: bool,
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
        }
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let conn = state.db.get().map_err(|e| { log::error!("get_settings database connection failed: {e}"); e.to_string() })?;
    
    let result = conn.query_row(
        "SELECT value FROM app_settings WHERE key = 'settings'",
        [],
        |row| row.get::<_, String>(0),
    );
    
    match result {
        Ok(json) => serde_json::from_str(&json).map_err(|e| { log::error!("get_settings decode failed: {e}"); e.to_string() }),
        Err(_) => Ok(AppSettings::default()),
    }
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    let conn = state.db.get().map_err(|e| { log::error!("save_settings database connection failed: {e}"); e.to_string() })?;
    let json = serde_json::to_string(&settings).map_err(|e| { log::error!("save_settings encode failed: {e}"); e.to_string() })?;
    
    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('settings', ?)",
        [json],
    ).map_err(|e| { log::error!("save_settings database write failed: {e}"); e.to_string() })?;
    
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

/// Open the directory containing diagnostic logs in the platform file manager.
#[tauri::command]
pub async fn open_logs_directory() -> Result<(), String> {
    let dirs = directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .ok_or("Could not determine data directory")?;
    let log_dir = dirs.data_dir().join("logs");
    std::fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer").arg(&log_dir).spawn().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    std::process::Command::new("open").arg(&log_dir).spawn().map_err(|e| e.to_string())?;
    #[cfg(all(unix, not(target_os = "macos")))]
    std::process::Command::new("xdg-open").arg(&log_dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_editor_behavior_and_display_settings() {
        let settings = AppSettings {
            go_to_next_untranslated_after_confirm: false,
            show_whitespace: true,
            target_font_family: "Noto Sans JP".to_string(),
            ..Default::default()
        };

        let json = serde_json::to_string(&settings).unwrap();
        let loaded: AppSettings = serde_json::from_str(&json).unwrap();

        assert!(!loaded.go_to_next_untranslated_after_confirm);
        assert!(loaded.show_whitespace);
        assert_eq!(loaded.target_font_family, "Noto Sans JP");
    }

    #[test]
    fn fills_defaults_for_rows_written_by_older_builds() {
        let legacy = r#"{"theme":"light","language":"en","auto_save":true,
            "auto_save_interval":60,"show_source_preview":true,
            "show_target_preview":true,"font_size":14,
            "editor_font_family":"JetBrains Mono"}"#;

        let loaded: AppSettings = serde_json::from_str(legacy).unwrap();

        assert_eq!(loaded.theme, "light");
        assert!(loaded.go_to_next_untranslated_after_confirm);
        assert_eq!(loaded.source_font_family, "system-ui");
    }
}
