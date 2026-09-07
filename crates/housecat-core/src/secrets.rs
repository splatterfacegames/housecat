//! OS credential store access.
//!
//! Secrets (API keys and the like) live in the OS credential store — Windows
//! Credential Manager, macOS Keychain, libsecret/keyutils on Linux — rather
//! than plaintext on disk. Entries are keyed by a short name such as
//! `"deepl_api_key"` under a single service name.
//!
//! The `keyring` calls block, so each one runs on a blocking task; these
//! functions are async and safe to call from an async context.

/// Service name every HouseCat credential is stored under.
const SERVICE: &str = "com.housecat.app";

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

/// Store a secret under `key`.
///
/// An empty `value` deletes the entry instead, so callers that round-trip a
/// text field can clear a secret by submitting a blank one.
pub async fn set_secret(key: &str, value: &str) -> Result<(), SecretError> {
    if value.is_empty() {
        return delete_secret(key).await;
    }

    let key = key.to_string();
    let value = value.to_string();
    tokio::task::spawn_blocking(move || {
        keyring::Entry::new(SERVICE, &key)?.set_password(&value)?;
        Ok(())
    })
    .await?
}

/// Read the secret stored under `key`. Returns `None` when it is not set.
pub async fn get_secret(key: &str) -> Result<Option<String>, SecretError> {
    let key = key.to_string();
    tokio::task::spawn_blocking(move || match keyring::Entry::new(SERVICE, &key)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    })
    .await?
}

/// Delete the secret stored under `key`. Succeeds if no such entry exists.
pub async fn delete_secret(key: &str) -> Result<(), SecretError> {
    let key = key.to_string();
    tokio::task::spawn_blocking(
        move || match keyring::Entry::new(SERVICE, &key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        },
    )
    .await?
}
