//! Editor settings (H-42). API keys are not settings and have no action:
//! they go in the OS credential store, from the window's Settings view or the
//! command line's own key flags, and nothing here can read or write one.

use serde_json::{json, Value};

use super::{read, required, storage_failure, to_value, write, Action, Args, Db, Failure, ParamKind};
use crate::services::settings::{self, SettingsError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "settings_get",
            "Show the editor settings",
            "The editor settings as one record (`settings`), and for each MT provider whether a \
             key is stored in the OS credential store (`keys_stored`; never the key).",
            "H-42",
            &[],
        ),
        run: settings_get,
    },
    Action {
        spec: write(
            "settings_set",
            "Change an editor setting",
            "Set one field of the editor settings (settings_get lists them) to `value`: text as \
             written, a number or true/false as JSON. Returns the whole record. A name that \
             looks like a key or token is refused: keys go in the OS credential store.",
            "H-42",
            &[
                required("name", ParamKind::Text, "The setting's field name, as settings_get shows it"),
                required("value", ParamKind::AnyText, "The new value"),
            ],
        ),
        run: settings_set,
    },
    Action {
        spec: read(
            "settings_test_provider",
            "Test a machine translation provider",
            "Ask `provider` (deepl, openai, openai_compatible or ollama) whether it answers, using              the key stored for it in the OS credential store and the endpoints in the editor              settings. Says whether it answered; the key itself is never read back.",
            "H-42",
            &[required("provider", ParamKind::Text, "deepl, openai, openai_compatible or ollama")],
        ),
        run: settings_test_provider,
    },
];

fn settings_failure(error: SettingsError) -> Failure {
    match error {
        SettingsError::NoSuchSetting(name) => Failure::new(
            format!("There is no setting `{name}`."),
            "Call settings_get and pass one of the field names of `settings`.",
        ),
        SettingsError::BadValue { name, value, reason } => Failure::new(
            format!("`{name}` cannot be {value}: {reason}."),
            format!("Pass `value` as the type settings_get shows for `{name}`."),
        ),
        SettingsError::LooksLikeAKey(name) => Failure::new(
            format!("`{name}` looks like a key; keys are never settings."),
            "Store a key in the OS credential store: the window's Settings view, or the \
             command line's --api-key and environment variable.",
        ),
        other => storage_failure(other),
    }
}

fn keys_stored() -> Value {
    let mut map = serde_json::Map::new();
    for (provider, stored) in settings::stored_keys() {
        map.insert(provider.to_string(), Value::Bool(stored));
    }
    Value::Object(map)
}

fn settings_get(db: &Db, _args: &Args<'_>) -> Result<Value, Failure> {
    let current = settings::get(db).map_err(settings_failure)?;
    Ok(json!({ "settings": to_value(&current)?, "keys_stored": keys_stored() }))
}

fn settings_set(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let current = settings::get(db).map_err(settings_failure)?;
    let next = settings::with_field(
        &current,
        args.text("name").unwrap_or_default(),
        args.text("value").unwrap_or_default(),
    )
    .map_err(settings_failure)?;
    let changed = next != current;
    if changed && !args.dry_run {
        settings::save(db, &next).map_err(settings_failure)?;
    }
    Ok(json!({ "settings": to_value(&next)?, "changed": changed }))
}

fn settings_test_provider(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let current = settings::get(db).map_err(settings_failure)?;
    let provider = args.text("provider").unwrap_or_default();
    match settings::test_provider(provider, &current) {
        Ok(said) => Ok(json!({ "provider": provider, "answered": true, "message": said })),
        Err(said) => Err(Failure::new(
            said,
            "Store the provider's key in Settings (or set its environment variable for the command line), check its endpoint in settings_get, then test again.",
        )),
    }
}
