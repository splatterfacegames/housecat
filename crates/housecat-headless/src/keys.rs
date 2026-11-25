//! API key resolution for headless runs.
//!
//! Headless runs should see the same machine-translation credentials the
//! desktop app saved, so a key is looked up in this order:
//!
//! 1. `--api-key` on the command line (handled by the caller, before this
//!    module is consulted).
//! 2. A provider-specific environment variable, for scripted and CI use.
//! 3. The OS credential store, under the same key names the desktop app
//!    writes from its settings UI.
//!
//! Values are only ever returned to the caller — nothing in this module logs
//! or prints a key, and the error produced by [`missing_key_error`] names the
//! sources it looked at, never their contents.

/// Where a provider's API key can be found, besides `--api-key`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySources {
    /// Environment variable consulted before the credential store.
    pub env_var: &'static str,
    /// Entry name in the OS credential store. Must match the desktop app.
    pub credential_key: &'static str,
    /// Human-readable provider name, for error messages.
    pub label: &'static str,
}

/// Providers that carry an API key, and where each key lives.
///
/// The `credential_key` values must stay in step with the desktop frontend
/// (`secretsApi.get('<provider>_api_key')` in `src/`), or headless runs will
/// not see keys the user saved in the app.
const PROVIDERS: &[(&str, KeySources)] = &[
    (
        "deepl",
        KeySources {
            env_var: "HOUSECAT_DEEPL_API_KEY",
            credential_key: "deepl_api_key",
            label: "DeepL",
        },
    ),
    (
        "openai",
        KeySources {
            env_var: "HOUSECAT_OPENAI_API_KEY",
            credential_key: "openai_api_key",
            label: "OpenAI",
        },
    ),
    (
        "openai_compatible",
        KeySources {
            env_var: "HOUSECAT_OPENAI_COMPATIBLE_API_KEY",
            credential_key: "openai_compatible_api_key",
            label: "OpenAI-compatible",
        },
    ),
];

/// Look up the sources for `provider`, tolerating case and `-`/`_` spelling.
pub fn sources_for(provider: &str) -> Option<KeySources> {
    let normalized = provider.trim().to_ascii_lowercase().replace('-', "_");
    PROVIDERS
        .iter()
        .find(|(name, _)| *name == normalized)
        .map(|(_, sources)| *sources)
}

/// Trim a candidate key and discard it if nothing is left.
///
/// Blank values are treated as absent everywhere: an exported-but-empty
/// environment variable should fall through to the credential store rather
/// than authenticate as the empty string, and keys pasted with a trailing
/// newline (`--api-key "$(cat key.txt)"`) should still work.
pub fn normalize(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Read `provider`'s key from its environment variable, if set and non-blank.
fn key_from_env(provider: &str) -> Option<String> {
    let sources = sources_for(provider)?;
    normalize(std::env::var(sources.env_var).ok().as_deref())
}

/// Read `provider`'s key from the OS credential store.
///
/// A credential store that is unavailable (headless Linux with no keyring
/// daemon, for instance) is treated the same as an unset key: providers that
/// tolerate a missing key keep working, and providers that do not produce
/// [`missing_key_error`], which spells out every place a key can come from.
async fn key_from_credential_store(provider: &str) -> Option<String> {
    let sources = sources_for(provider)?;
    match housecat_core::secrets::get_secret(sources.credential_key).await {
        Ok(value) => normalize(value.as_deref()),
        Err(_) => None,
    }
}

/// Resolve `provider`'s API key from the environment, then the OS credential
/// store. Returns `None` when neither has one.
///
/// An explicit `--api-key` takes priority over both and is applied by the
/// caller before this is reached.
pub async fn resolve_api_key(provider: &str) -> Option<String> {
    if let Some(key) = key_from_env(provider) {
        return Some(key);
    }
    key_from_credential_store(provider).await
}

/// The keys this process holds, for registry actions
/// (`housecat_core::services::actions::Host`): the provider's environment
/// variable, then the OS credential store, the same order as
/// [`resolve_api_key`]. An action asks only when the call carried no key of
/// its own, which is the `--api-key` step of the order above.
pub struct StoredKeys;

impl housecat_core::services::actions::Host for StoredKeys {
    fn api_key(&self, provider: &str) -> Option<String> {
        // Actions run on a blocking thread of the runtime (the MCP server and
        // `do` both use `spawn_blocking`), where waiting on the credential
        // store is allowed. With no runtime at all only the environment can
        // be read.
        match tokio::runtime::Handle::try_current() {
            Ok(handle) => handle.block_on(resolve_api_key(provider)),
            Err(_) => key_from_env(provider),
        }
    }
}

/// Error for a provider that needs a key when every source came up empty.
///
/// Names each source so the message is actionable; never includes a value.
pub fn missing_key_error(provider: &str) -> anyhow::Error {
    match sources_for(provider) {
        Some(sources) => anyhow::anyhow!(
            "No {label} API key found. Provide one of:\n  \
             --api-key <KEY>\n  \
             the {env_var} environment variable\n  \
             a key saved in the HouseCat desktop app under Settings > Machine Translation \
             (stored in the OS credential store as \"{credential_key}\")",
            label = sources.label,
            env_var = sources.env_var,
            credential_key = sources.credential_key,
        ),
        None => anyhow::anyhow!("No API key found for provider \"{provider}\", and none is known for it"),
    }
}

#[cfg(test)]
mod tests {
    /// H-42: a key saved in the window's Settings is found here, because
    /// both read the credential store under the same names.
    #[test]
    fn credential_names_match_the_ones_the_window_writes() {
        for (provider, entry) in housecat_core::services::settings::KEY_NAMES {
            let sources = sources_for(provider).expect("every provider the window keys is known here");
            assert_eq!(sources.credential_key, *entry, "{provider}");
        }
        assert_eq!(PROVIDERS.len(), housecat_core::services::settings::KEY_NAMES.len());
    }

    use super::*;
    use std::sync::{Mutex, OnceLock};

    /// Environment variables are process-wide, so env-touching tests take a
    /// lock rather than racing each other under the test harness's threads.
    fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    /// Run `body` with `var` set to `value` (or unset for `None`), restoring
    /// whatever was there before.
    fn with_env_var<T>(var: &str, value: Option<&str>, body: impl FnOnce() -> T) -> T {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var(var).ok();
        match value {
            Some(value) => std::env::set_var(var, value),
            None => std::env::remove_var(var),
        }
        let result = body();
        match previous {
            Some(previous) => std::env::set_var(var, previous),
            None => std::env::remove_var(var),
        }
        result
    }

    #[test]
    fn credential_keys_match_the_desktop_app() {
        // These strings are what `secretsApi.get(...)` uses in the frontend.
        assert_eq!(sources_for("deepl").unwrap().credential_key, "deepl_api_key");
        assert_eq!(sources_for("openai").unwrap().credential_key, "openai_api_key");
        assert_eq!(
            sources_for("openai_compatible").unwrap().credential_key,
            "openai_compatible_api_key"
        );
    }

    #[test]
    fn env_var_names_are_provider_specific() {
        assert_eq!(sources_for("deepl").unwrap().env_var, "HOUSECAT_DEEPL_API_KEY");
        assert_eq!(sources_for("openai").unwrap().env_var, "HOUSECAT_OPENAI_API_KEY");
        assert_eq!(
            sources_for("openai_compatible").unwrap().env_var,
            "HOUSECAT_OPENAI_COMPATIBLE_API_KEY"
        );
    }

    #[test]
    fn provider_lookup_tolerates_spelling() {
        assert_eq!(sources_for("OpenAI-Compatible"), sources_for("openai_compatible"));
        assert_eq!(sources_for(" deepl "), sources_for("deepl"));
        assert!(sources_for("ollama").is_none());
        assert!(sources_for("").is_none());
    }

    #[test]
    fn normalize_discards_blank_values() {
        assert_eq!(normalize(None), None);
        assert_eq!(normalize(Some("")), None);
        assert_eq!(normalize(Some("   ")), None);
        assert_eq!(normalize(Some(" key \n")), Some("key".to_string()));
    }

    #[test]
    fn env_var_supplies_the_key() {
        let key = with_env_var("HOUSECAT_DEEPL_API_KEY", Some("test-value"), || {
            key_from_env("deepl")
        });
        assert_eq!(key, Some("test-value".to_string()));
    }

    #[test]
    fn empty_env_var_counts_as_absent() {
        let key = with_env_var("HOUSECAT_OPENAI_API_KEY", Some("   "), || {
            key_from_env("openai")
        });
        assert_eq!(key, None, "a blank env var must fall through to the credential store");
    }

    #[test]
    fn unset_env_var_yields_nothing() {
        let key = with_env_var("HOUSECAT_OPENAI_COMPATIBLE_API_KEY", None, || {
            key_from_env("openai_compatible")
        });
        assert_eq!(key, None);
    }

    #[test]
    fn env_vars_do_not_leak_across_providers() {
        let key = with_env_var("HOUSECAT_DEEPL_API_KEY", Some("deepl-value"), || {
            key_from_env("openai")
        });
        assert_eq!(key, None);
    }

    #[test]
    fn keyless_providers_have_no_sources() {
        assert!(key_from_env("ollama").is_none());
    }

    #[test]
    fn missing_key_error_names_every_source_and_no_value() {
        let message = missing_key_error("deepl").to_string();
        assert!(message.contains("--api-key"));
        assert!(message.contains("HOUSECAT_DEEPL_API_KEY"));
        assert!(message.contains("deepl_api_key"));
        assert!(message.contains("desktop app"));
    }
}
