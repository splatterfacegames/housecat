//! Settings (journey H-42): the editor settings and the MT keys, on one
//! dialog.
//!
//! Settings are read and written with the registry's `settings_get` and
//! `settings_set`, the same calls the CLI and MCP make. Keys are not
//! settings and have no action: a key typed here goes straight to the OS
//! credential store (`secrets`), under the names the headless binary reads,
//! and is never shown again. Cancel discards whatever was typed.

use housecat_core::secrets;
use housecat_core::services::settings::KEY_NAMES;

use crate::workspace::Workspace;

/// The text fields of the dialog that are settings, with their setting
/// names.
pub const FIELDS: &[&str] = &["theme", "target_font_size", "ollama_endpoint", "openai_compatible_endpoint"];

/// What the dialog shows: each setting as text, and per provider whether a
/// key is stored.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Loaded {
    pub values: Vec<String>,
    pub stored: Vec<(String, bool)>,
}

/// Read the settings and which keys are stored.
pub fn load(workspace: &Workspace) -> Result<Loaded, String> {
    let read = workspace.action("settings_get", serde_json::json!({}))?;
    let text = |name: &str| match &read["settings"][name] {
        serde_json::Value::String(value) => value.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    };
    let stored = KEY_NAMES
        .iter()
        .map(|(provider, _)| (provider.to_string(), read["keys_stored"][*provider] == serde_json::Value::Bool(true)))
        .collect();
    Ok(Loaded { values: FIELDS.iter().map(|name| text(name)).collect(), stored })
}

/// "stored" or "not stored".
pub fn state(loaded: &Loaded, provider: &str) -> &'static str {
    match loaded.stored.iter().find(|(p, _)| p == provider) {
        Some((_, true)) => "stored",
        _ => "not stored",
    }
}

/// Save what changed: each changed setting through `settings_set`, and each
/// typed key into the credential store (a single space deletes it). Returns
/// one line on what was done.
pub fn save(
    workspace: &Workspace,
    before: &Loaded,
    values: &[String],
    keys: &[(&str, String)],
) -> Result<String, String> {
    let mut done = Vec::new();
    for (index, name) in FIELDS.iter().enumerate() {
        let value = values.get(index).map(|v| v.trim().to_string()).unwrap_or_default();
        if before.values.get(index).map(String::as_str) == Some(value.as_str()) {
            continue;
        }
        workspace.action("settings_set", serde_json::json!({ "name": name, "value": value }))?;
        done.push(name.replace('_', " "));
    }
    for (provider, typed) in keys {
        if typed.is_empty() {
            continue;
        }
        let entry = KEY_NAMES
            .iter()
            .find(|(p, _)| p == provider)
            .map(|(_, entry)| *entry)
            .ok_or_else(|| format!("There is no key for {provider}."))?;
        if typed.trim().is_empty() {
            secrets::delete_secret_blocking(entry).map_err(|error| format!("The key was not deleted: {error}"))?;
            done.push(format!("{provider} key deleted"));
        } else {
            secrets::set_secret_blocking(entry, typed.trim())
                .map_err(|error| format!("The key was not stored: {error}"))?;
            done.push(format!("{provider} key stored"));
        }
    }
    Ok(if done.is_empty() { "Nothing changed.".to_string() } else { format!("Saved: {}.", done.join(", ")) })
}

/// The "Test" buttons: `settings_test_provider`.
pub fn test(workspace: &Workspace, provider: &str) -> Result<String, String> {
    let answer = workspace.action("settings_test_provider", serde_json::json!({ "provider": provider }))?;
    Ok(answer["message"].as_str().unwrap_or("It answered.").to_string())
}
