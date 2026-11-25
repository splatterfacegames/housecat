//! OS credential store access.
//!
//! Secrets (API keys and the like) live in the OS credential store — Windows
//! Credential Manager, macOS Keychain, libsecret/keyutils on Linux — rather
//! than plaintext on disk. Entries are keyed by a short name such as
//! `"deepl_api_key"` under a single service name.
//!
//! The `keyring` calls block, so each one runs on a blocking task; these
//! functions are async and safe to call from an async context.

/// Service name every HouseCat credential is normally stored under.
pub const SERVICE: &str = "com.housecat.app";

static ISOLATED_SERVICE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
static ISOLATED_KEYS: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Store this process's credentials under `service` instead of [`SERVICE`].
///
/// For a run against scratch data (a self-test, a demo): with this set the
/// process can neither read nor overwrite the user's real API keys. Call it
/// once, before anything touches the credential store; later calls are
/// ignored. `service` must not be the real service name.
pub fn use_isolated_service(service: &str) {
    // Windows Credential Manager compares names without case.
    assert!(!service.eq_ignore_ascii_case(SERVICE), "an isolated service must not be the real one");
    let _ = ISOLATED_SERVICE.set(service.to_string());
}

/// The service name in force for this process.
pub fn service_name() -> &'static str {
    ISOLATED_SERVICE.get().map(String::as_str).unwrap_or(SERVICE)
}

/// Whether this process is using an isolated service.
pub fn is_isolated() -> bool {
    ISOLATED_SERVICE.get().is_some()
}

/// Delete every credential this process stored under its isolated service.
/// Does nothing, and touches nothing, when the real service is in use.
/// Returns how many entries were removed. Blocking: call it at exit.
pub fn delete_isolated_entries() -> usize {
    let Some(service) = ISOLATED_SERVICE.get() else {
        return 0;
    };
    let keys: Vec<String> = ISOLATED_KEYS
        .lock()
        .map(|keys| keys.iter().cloned().collect())
        .unwrap_or_default();
    let mut removed = 0;
    for key in keys {
        if let Ok(entry) = keyring::Entry::new(service, &key) {
            if entry.delete_credential().is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn remember_isolated_key(key: &str) {
    if is_isolated() {
        if let Ok(mut keys) = ISOLATED_KEYS.lock() {
            keys.insert(key.to_string());
        }
    }
}

/// Errors that can occur while talking to the OS credential store.
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    /// The credential store rejected or failed the operation.
    #[error(transparent)]
    Keyring(#[from] keyring::Error),

    /// The blocking task running the credential store call failed to complete.
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
}

/// Store a secret under `key`, on this thread. An empty `value` deletes
/// the entry instead.
pub fn set_secret_blocking(key: &str, value: &str) -> Result<(), SecretError> {
    if value.is_empty() {
        return delete_secret_blocking(key);
    }
    remember_isolated_key(key);
    keyring::Entry::new(service_name(), key)?.set_password(value)?;
    Ok(())
}

/// Read the secret stored under `key`, on this thread. `None` when unset.
pub fn get_secret_blocking(key: &str) -> Result<Option<String>, SecretError> {
    match keyring::Entry::new(service_name(), key)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Delete the secret stored under `key`, on this thread. Succeeds if no such
/// entry exists.
pub fn delete_secret_blocking(key: &str) -> Result<(), SecretError> {
    match keyring::Entry::new(service_name(), key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Store a secret under `key`.
///
/// An empty `value` deletes the entry instead, so callers that round-trip a
/// text field can clear a secret by submitting a blank one.
pub async fn set_secret(key: &str, value: &str) -> Result<(), SecretError> {
    let key = key.to_string();
    let value = value.to_string();
    tokio::task::spawn_blocking(move || set_secret_blocking(&key, &value)).await?
}

/// Read the secret stored under `key`. Returns `None` when it is not set.
pub async fn get_secret(key: &str) -> Result<Option<String>, SecretError> {
    let key = key.to_string();
    tokio::task::spawn_blocking(move || get_secret_blocking(&key)).await?
}

/// Delete the secret stored under `key`. Succeeds if no such entry exists.
pub async fn delete_secret(key: &str) -> Result<(), SecretError> {
    let key = key.to_string();
    tokio::task::spawn_blocking(move || delete_secret_blocking(&key)).await?
}
