//! Secret storage commands
//!
//! Thin IPC wrappers over [`housecat_core::secrets`], which keeps API keys in
//! the OS credential store (Windows Credential Manager, macOS Keychain,
//! libsecret/keyutils on Linux) rather than plaintext on disk. Keyed by a
//! short name like "deepl_api_key".

/// Store a secret. An empty value deletes the entry.
#[tauri::command]
pub async fn set_secret(key: String, value: String) -> Result<(), String> {
    housecat_core::secrets::set_secret(&key, &value)
        .await
        .map_err(|e| e.to_string())
}

/// Read a secret. Returns None when not set.
#[tauri::command]
pub async fn get_secret(key: String) -> Result<Option<String>, String> {
    housecat_core::secrets::get_secret(&key)
        .await
        .map_err(|e| e.to_string())
}
