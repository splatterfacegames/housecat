//! Machine translation: one text sent to a provider.
//!
//! This is the one action that leaves the machine, and the one that waits on
//! the network. It writes nothing in HouseCat, so `changed` is always false;
//! it is marked as a write because it has a dry run, and it has a dry run
//! because a real call costs money and sends text to a third party. A dry
//! run refuses everything a real call would refuse before the request is
//! sent, and does not send it.

use serde_json::{json, Value};

use super::{
    block_on, optional, optional_from_context, require_project, required, to_value, write, Action,
    Args, Context, Db, Failure, ParamKind,
};
use crate::mt::{
    DeepLProvider, Formality, GlossaryHint, MtError, MtProvider, OllamaProvider, OpenAIProvider,
    TranslationRequest,
};
use crate::services::terminology;

fn glossary_schema() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "source": { "type": "string" },
                "target": { "type": "string" }
            },
            "required": ["source", "target"]
        }
    })
}

pub(super) const ACTIONS: &[Action] = &[Action {
    spec: write(
        "mt_translate",
        "Machine-translate a text",
        "Machine-translate a text with a configured MT provider (`deepl`, `openai`, \
         `openai_compatible` or `ollama`) and return its `translation`, with `flags` when \
         the reply does not look like a translation of the text. The text is sent to that \
         provider. The API key is `api_key` if given, otherwise the one this HouseCat \
         holds for the provider (its environment variable, then the credential store the \
         desktop app saves to); `ollama` needs none. With a project and no `glossary`, the \
         project's approved terms found in the text are sent as hints. Nothing in HouseCat \
         is changed, so `changed` is always false. With `dry_run` nothing is sent: the \
         result says which provider and model would be called, how much text and how many \
         hints would go, and where the key would come from.",
        "H-10",
        &[
            required("provider", ParamKind::Text, "deepl, openai, openai_compatible, or ollama"),
            required("text", ParamKind::Text, "Text to translate"),
            required("source_lang", ParamKind::Text, "Source language code"),
            required("target_lang", ParamKind::Text, "Target language code"),
            optional("api_key", ParamKind::Text, "API key; falls back to the key this HouseCat holds for the provider"),
            optional("model", ParamKind::Text, "Model name (openai, openai_compatible, ollama)"),
            optional("endpoint", ParamKind::Text, "Base URL (openai_compatible, ollama)"),
            optional("formality", ParamKind::Text, "formal, informal, or default (DeepL only)"),
            optional_from_context(
                "project_id",
                Context::Project,
                "Project UUID. With no `glossary`, its approved terminology is recognized in `text` and sent as hints.",
            ),
            optional("glossary", ParamKind::ObjectList, "Glossary hints; supplied hints win over project terminology")
                .schema(glossary_schema),
        ],
    )
    .for_programs(),
    run: mt_translate,
}];

/// The providers, by the names a caller uses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Provider {
    DeepL,
    OpenAi,
    OpenAiCompatible,
    Ollama,
}

impl Provider {
    fn parse(name: &str) -> Result<Self, Failure> {
        match name {
            "deepl" => Ok(Self::DeepL),
            "openai" => Ok(Self::OpenAi),
            "openai_compatible" => Ok(Self::OpenAiCompatible),
            "ollama" => Ok(Self::Ollama),
            other => Err(Failure::new(
                format!("`{other}` is not a machine-translation provider HouseCat knows."),
                "Pass `provider` as deepl, openai, openai_compatible or ollama.",
            )),
        }
    }
}

fn provider_failure(provider: &str, error: MtError) -> Failure {
    let next = match &error {
        MtError::RateLimit => {
            "The provider is limiting requests. Wait a little and call mt_translate again, or use another provider."
        }
        MtError::Network(_) => {
            "The provider could not be reached. Check the network and, for openai_compatible or ollama, that `endpoint` is the server's base URL and the server is running; then call mt_translate again."
        }
        MtError::UnsupportedLanguage(_, _) => {
            "This provider does not translate that language pair. Check `source_lang` and `target_lang`, or use another provider."
        }
        MtError::Config(_) => {
            "Check `model` and `endpoint` for this provider, then call mt_translate again."
        }
        _ => {
            "The provider refused the request. Check the API key and `model`; a dry run (`dry_run: true`) shows what would be sent without sending it."
        }
    };
    Failure::new(format!("{provider} did not translate the text: {error}."), next)
}

fn mt_translate(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let provider_name = args.text("provider").unwrap_or_default();
    let provider = Provider::parse(provider_name)?;
    let text = args.text("text").unwrap_or_default().to_string();
    let model = args.text("model").map(str::to_string);
    let endpoint = args.text("endpoint").map(str::to_string);
    let formality = match args.text("formality") {
        None => None,
        Some("formal") => Some(Formality::Formal),
        Some("informal") => Some(Formality::Informal),
        Some("default") => Some(Formality::Default),
        Some(other) => {
            return Err(Failure::new(
                format!("`{other}` is not a formality."),
                "Pass `formality` as formal, informal or default, or leave it out.",
            ))
        }
    };

    // Caller-supplied hints win. With none, the project's own terminology
    // fills them in through the one recognizer, so a provider is told about
    // exactly the terms QA will check. Without a project either, the request
    // carries no hints.
    let supplied: Vec<GlossaryHint> = if args.values.contains_key("glossary") {
        args.decode("glossary", "Pass `glossary` as [{\"source\": \"...\", \"target\": \"...\"}].")?
    } else {
        Vec::new()
    };
    let (hints, hints_from) = if !supplied.is_empty() {
        (supplied, "glossary")
    } else if let Some(project_id) = args.opt_uuid("project_id") {
        require_project(db, project_id)?;
        let hints = terminology::glossary_hints_for_source(db, &project_id, &text).map_err(|error| {
            Failure::new(
                format!("The project's terminology could not be read: {error}."),
                "See the project's glossaries with project_glossary_links; or pass `glossary` yourself, or leave `project_id` out to send no hints.",
            )
        })?;
        (hints, "project")
    } else {
        (Vec::new(), "none")
    };

    // An explicit key wins; otherwise the key the hosting process holds, so
    // a configured install works without repeating secrets in a call.
    let (api_key, key_from) = match args.text("api_key").map(str::trim).filter(|key| !key.is_empty()) {
        Some(key) => (Some(key.to_string()), "argument"),
        None => match args.host.api_key(provider_name) {
            Some(key) => (Some(key), "stored"),
            None => (None, "none"),
        },
    };
    if provider == Provider::DeepL && api_key.is_none() {
        return Err(Failure::new(
            "No DeepL API key was found.",
            "Pass `api_key`, or set the HOUSECAT_DEEPL_API_KEY environment variable for the \
             HouseCat process, or save a key in the desktop app under Settings > Machine \
             Translation.",
        ));
    }

    if args.dry_run {
        return Ok(json!({
            "would_call": true,
            "provider": provider_name,
            "model": model.as_deref().unwrap_or("the provider's default"),
            "endpoint": endpoint.as_deref().unwrap_or("the provider's default"),
            "source_lang": args.text("source_lang"),
            "target_lang": args.text("target_lang"),
            "formality": args.text("formality"),
            "characters": text.chars().count(),
            "bytes": text.len(),
            "glossary_hints": hints.len(),
            "glossary_hints_from": hints_from,
            "api_key": key_from,
            "changed": false,
        }));
    }

    let request = |formality| TranslationRequest {
        text: text.clone(),
        source_lang: args.text("source_lang").unwrap_or_default().to_string(),
        target_lang: args.text("target_lang").unwrap_or_default().to_string(),
        formality,
        context: None,
        glossary_hints: hints.clone(),
    };
    let response = block_on(async {
        match provider {
            Provider::DeepL => {
                DeepLProvider::new(api_key.unwrap_or_default()).translate(&request(formality)).await
            }
            Provider::OpenAi | Provider::OpenAiCompatible => {
                let provider = OpenAIProvider::new(api_key.unwrap_or_default(), model);
                let provider = match endpoint {
                    Some(url) => provider.with_base_url(url),
                    None => provider,
                };
                provider.translate(&request(None)).await
            }
            Provider::Ollama => OllamaProvider::new(endpoint, model).translate(&request(None)).await,
        }
    })?
    .map_err(|error| provider_failure(provider_name, error))?;

    let mut result = super::object(to_value(&response)?);
    result.insert("changed".into(), json!(false));
    Ok(Value::Object(result))
}
