//! Editor settings (journey H-42): one record, stored in the database's
//! `app_settings` table as the desktop app always stored it, read and written
//! by the Slint window, the CLI and MCP alike.
//!
//! API keys are not settings and never pass through here: they live in the
//! OS credential store under [`KEY_NAMES`] (`crate::secrets`), where the
//! headless binary finds them too. No settings record holds a key.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::db::{Database, DbError};

/// The credential-store names of the MT keys, by provider. The headless
/// binary's `keys.rs` reads the same names.
pub const KEY_NAMES: &[(&str, &str)] = &[
    ("deepl", "deepl_api_key"),
    ("openai", "openai_api_key"),
    ("openai_compatible", "openai_compatible_api_key"),
];

/// Every field the settings UI writes lives here: the payload is stored
/// verbatim, so a field missing from this struct is dropped on save.
/// `serde(default)` keeps rows written by older builds loadable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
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

    // Machine translation (not keys: those are in the credential store)
    /// The Ollama server's address.
    pub ollama_endpoint: String,
    /// An OpenAI-compatible server's base URL (OpenRouter, LM Studio, a
    /// local proxy). Empty for OpenAI itself.
    pub openai_compatible_endpoint: String,
    /// The model to ask that server for. Empty for its default.
    pub openai_compatible_model: String,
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

            ollama_endpoint: "http://localhost:11434".to_string(),
            openai_compatible_endpoint: String::new(),
            openai_compatible_model: String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("the stored settings do not decode: {0}")]
    Decode(serde_json::Error),
    #[error("there is no setting `{0}`")]
    NoSuchSetting(String),
    #[error("`{name}` cannot be {value}: {reason}")]
    BadValue { name: String, value: String, reason: String },
    #[error("`{0}` looks like an API key; keys go in the OS credential store, not in settings")]
    LooksLikeAKey(String),
}

/// The settings, or the defaults when none were saved.
pub fn get(db: &Database) -> Result<AppSettings, SettingsError> {
    let conn = db.get()?;
    let stored: Option<String> = rusqlite::OptionalExtension::optional(conn.query_row(
        "SELECT value FROM app_settings WHERE key = 'settings'",
        [],
        |row| row.get(0),
    ))?;
    match stored {
        Some(json) => serde_json::from_str(&json).map_err(SettingsError::Decode),
        None => Ok(AppSettings::default()),
    }
}

/// The stored theme, if the settings were ever saved: a fresh install has
/// none, and the window keeps its own default.
pub fn stored_theme(db: &Database) -> Option<String> {
    let conn = db.get().ok()?;
    let stored: Option<String> = rusqlite::OptionalExtension::optional(conn.query_row(
        "SELECT value FROM app_settings WHERE key = 'settings'",
        [],
        |row| row.get(0),
    ))
    .ok()?;
    stored.and_then(|json| serde_json::from_str::<AppSettings>(&json).ok()).map(|s| s.theme)
}

/// Save the whole record. Returns whether anything changed.
pub fn save(db: &Database, settings: &AppSettings) -> Result<bool, SettingsError> {
    if get(db)? == *settings {
        return Ok(false);
    }
    let json = serde_json::to_string(settings).map_err(SettingsError::Decode)?;
    db.get()?
        .execute("INSERT OR REPLACE INTO app_settings (key, value) VALUES ('settings', ?1)", [json])?;
    Ok(true)
}

/// `settings` with one field set from `value` (JSON, or a bare string for a
/// text field). Refuses an unknown name, a value of the wrong type, and
/// anything named like a key.
pub fn with_field(settings: &AppSettings, name: &str, value: &str) -> Result<AppSettings, SettingsError> {
    let lowered = name.to_ascii_lowercase();
    if lowered.contains("key") || lowered.contains("secret") || lowered.contains("token") || lowered.contains("password") {
        return Err(SettingsError::LooksLikeAKey(name.to_string()));
    }
    let mut record = serde_json::to_value(settings).map_err(SettingsError::Decode)?;
    let object = record.as_object_mut().expect("settings serialise to an object");
    let current = object.get(name).ok_or_else(|| SettingsError::NoSuchSetting(name.to_string()))?;
    let parsed = match current {
        Value::String(_) => match serde_json::from_str::<Value>(value) {
            Ok(Value::String(text)) => Value::String(text),
            _ => Value::String(value.to_string()),
        },
        _ => serde_json::from_str::<Value>(value).map_err(|error| SettingsError::BadValue {
            name: name.to_string(),
            value: value.to_string(),
            reason: error.to_string(),
        })?,
    };
    object.insert(name.to_string(), parsed);
    let next: AppSettings = serde_json::from_value(record).map_err(|error| SettingsError::BadValue {
        name: name.to_string(),
        value: value.to_string(),
        reason: error.to_string(),
    })?;
    if name == "theme" && !matches!(next.theme.as_str(), "dark" | "light") {
        return Err(SettingsError::BadValue {
            name: name.to_string(),
            value: value.to_string(),
            reason: "it is `dark` or `light`".into(),
        });
    }
    Ok(next)
}

/// Which providers have a key in the credential store. Says only whether one
/// is stored, never what it is.
pub fn stored_keys() -> Vec<(&'static str, bool)> {
    KEY_NAMES
        .iter()
        .map(|(provider, name)| {
            (*provider, matches!(crate::secrets::get_secret_blocking(name), Ok(Some(value)) if !value.is_empty()))
        })
        .collect()
}

/// Ask a provider whether it answers, with the key stored for it and the
/// endpoints in `settings` (the "Test" button, H-42). The key is read from
/// the credential store here and goes nowhere else; the result names the
/// provider and says whether it answered, never what the key is.
pub fn test_provider(provider: &str, settings: &AppSettings) -> Result<String, String> {
    use crate::mt::{DeepLProvider, MtProvider, OllamaProvider, OpenAIProvider};

    let key = |name: &str| -> Result<String, String> {
        let entry = KEY_NAMES
            .iter()
            .find(|(p, _)| *p == name)
            .map(|(_, entry)| *entry)
            .ok_or_else(|| format!("{name} has no key"))?;
        match crate::secrets::get_secret_blocking(entry) {
            Ok(Some(value)) if !value.is_empty() => Ok(value),
            Ok(_) => Err(format!("No {name} key is stored. Type it in Settings and save first.")),
            Err(error) => Err(format!("The credential store could not be read: {error}")),
        }
    };
    let (label, built): (&str, Box<dyn MtProvider>) = match provider {
        "deepl" => ("DeepL", Box::new(DeepLProvider::new(key("deepl")?))),
        "openai" => ("OpenAI", Box::new(OpenAIProvider::new(key("openai")?, None))),
        "openai_compatible" => {
            if settings.openai_compatible_endpoint.trim().is_empty() {
                return Err("Set the OpenAI-compatible endpoint first.".into());
            }
            let model = Some(settings.openai_compatible_model.clone()).filter(|m| !m.is_empty());
            (
                "The OpenAI-compatible server",
                Box::new(
                    OpenAIProvider::new(key("openai_compatible")?, model)
                        .with_base_url(settings.openai_compatible_endpoint.trim().to_string()),
                ),
            )
        }
        "ollama" => (
            "Ollama",
            Box::new(OllamaProvider::new(Some(settings.ollama_endpoint.trim().to_string()), None)),
        ),
        other => return Err(format!("There is no provider {other}; use deepl, openai, openai_compatible or ollama.")),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let answered = runtime.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(15), built.test_connection()).await
    });
    match answered {
        Ok(Ok(true)) => Ok(format!("{label} answered. The connection works.")),
        // A provider reports an unreachable server and a refused key alike.
        Ok(Ok(false)) => Err(format!("{label} did not answer, or refused the connection. Check the key and the endpoint.")),
        Ok(Err(error)) => Err(format!("{label} did not answer: {error}")),
        Err(_) => Err(format!("{label} did not answer within 15 seconds.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("housecat.db")).unwrap();
        (dir, db)
    }

    #[test]
    fn settings_round_trip_and_a_save_of_the_same_record_changes_nothing() {
        let (_dir, db) = db();
        assert_eq!(get(&db).unwrap(), AppSettings::default());
        let next = with_field(&get(&db).unwrap(), "theme", "light").unwrap();
        assert!(save(&db, &next).unwrap());
        assert!(!save(&db, &next).unwrap());
        assert_eq!(get(&db).unwrap().theme, "light");
        let next = with_field(&next, "font_size", "16").unwrap();
        let next = with_field(&next, "ollama_endpoint", "http://127.0.0.1:9").unwrap();
        save(&db, &next).unwrap();
        let read = get(&db).unwrap();
        assert_eq!((read.font_size, read.ollama_endpoint.as_str()), (16, "http://127.0.0.1:9"));
    }

    #[test]
    fn unknown_names_wrong_types_and_key_like_names_are_refused() {
        let settings = AppSettings::default();
        assert!(matches!(with_field(&settings, "colour", "red"), Err(SettingsError::NoSuchSetting(_))));
        assert!(matches!(with_field(&settings, "font_size", "big"), Err(SettingsError::BadValue { .. })));
        assert!(matches!(with_field(&settings, "theme", "purple"), Err(SettingsError::BadValue { .. })));
        assert!(matches!(with_field(&settings, "deepl_api_key", "x"), Err(SettingsError::LooksLikeAKey(_))));
        // The stored record has no field that could hold a key.
        let json = serde_json::to_string(&settings).unwrap().to_ascii_lowercase();
        assert!(!json.contains("key\"") && !json.contains("secret") && !json.contains("token"), "{json}");
    }

    // Ported from the Tauri shell's settings command tests when it was removed.
    #[test]
    fn a_row_written_by_an_older_build_loads_with_defaults_for_what_it_lacks() {
        let legacy = r#"{"theme":"light","language":"en","auto_save":true,
            "auto_save_interval":60,"show_source_preview":true,
            "show_target_preview":true,"font_size":14,
            "editor_font_family":"JetBrains Mono"}"#;

        let loaded: AppSettings = serde_json::from_str(legacy).unwrap();

        assert_eq!(loaded.theme, "light");
        assert_eq!(loaded.editor_font_family, "JetBrains Mono");
        assert_eq!(loaded.go_to_next_untranslated_after_confirm, AppSettings::default().go_to_next_untranslated_after_confirm);
        assert_eq!(loaded.source_font_family, AppSettings::default().source_font_family);
    }
}
