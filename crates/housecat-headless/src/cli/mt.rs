use clap::Args;
use housecat_core::mt::{
    DeepLProvider, OllamaProvider, OpenAIProvider,
    Formality, GlossaryHint, MtProvider, TranslationRequest,
};

#[derive(Args)]
pub struct MtArgs {
    #[arg(long)]
    provider: String,

    #[arg(long)]
    text: String,

    #[arg(long)]
    source_lang: String,

    #[arg(long)]
    target_lang: String,

    /// API key. Defaults to HOUSECAT_<PROVIDER>_API_KEY, then the key saved
    /// in the desktop app's settings (OS credential store).
    #[arg(long)]
    api_key: Option<String>,

    /// Model name (for OpenAI, Ollama)
    #[arg(long)]
    model: Option<String>,

    /// Endpoint URL (for Ollama, OpenAI-compatible)
    #[arg(long)]
    endpoint: Option<String>,

    /// Formality: formal, informal, default
    #[arg(long)]
    formality: Option<String>,

    /// Glossary hints as JSON array of {source, target} objects
    #[arg(long)]
    glossary: Option<String>,

    /// Character or scene context sent with the request, the same field the
    /// desktop MT panel fills from a linked character card. Blank is absent.
    #[arg(long)]
    context: Option<String>,
    /// Project UUID. With no --glossary, its approved terminology is
    /// recognized in --text and sent as hints, from the same recognizer the
    /// editor and QA use.
    #[arg(long)]
    project: Option<String>,
}

impl MtArgs {
    /// Resolve `provider`'s API key: `--api-key` first, then the environment
    /// variable, then the OS credential store. `None` when no source has one.
    async fn resolve_api_key(&self, provider: &str) -> Option<String> {
        if let Some(key) = crate::keys::normalize(self.api_key.as_deref()) {
            return Some(key);
        }
        crate::keys::resolve_api_key(provider).await
    }

    pub async fn run(&self, rt: &super::Runtime) -> anyhow::Result<()> {
        // Caller-supplied hints win; the project fills them in only when the
        // caller passed none.
        let supplied: Vec<GlossaryHint> = if let Some(ref json) = self.glossary {
            serde_json::from_str(json).unwrap_or_default()
        } else {
            vec![]
        };
        let glossary_hints = match (supplied.is_empty(), self.project.as_deref()) {
            (true, Some(project)) => {
                let project_id = uuid::Uuid::parse_str(project)?;
                housecat_core::services::terminology::glossary_hints_for_source(
                    &rt.db,
                    &project_id,
                    &self.text,
                )
                .map_err(|error| anyhow::anyhow!("{}", error))?
            }
            _ => supplied,
        };

        let formality = self.formality.as_deref().map(|f| match f {
            "formal" => Formality::Formal,
            "informal" => Formality::Informal,
            _ => Formality::Default,
        });

        let context = crate::keys::normalize(self.context.as_deref());

        let response = match self.provider.as_str() {
            "deepl" => {
                // DeepL will not authenticate without a key, so fail here with
                // a message that names every place one can come from.
                let api_key = self
                    .resolve_api_key("deepl")
                    .await
                    .ok_or_else(|| crate::keys::missing_key_error("deepl"))?;
                let provider = DeepLProvider::new(api_key);
                let req = TranslationRequest {
                    text: self.text.clone(),
                    source_lang: self.source_lang.clone(),
                    target_lang: self.target_lang.clone(),
                    formality,
                    context: context.clone(),
                    glossary_hints,
                };
                provider.translate(&req).await.map_err(|e| anyhow::anyhow!("{}", e))?
            }
            "openai" | "openai_compatible" => {
                // A missing key is not fatal here: OpenAI-compatible endpoints
                // such as a local LM Studio accept unauthenticated requests.
                let api_key = self
                    .resolve_api_key(&self.provider)
                    .await
                    .unwrap_or_default();
                let model = self.model.clone();
                let provider = if let Some(ref ep) = self.endpoint {
                    OpenAIProvider::new(api_key, model).with_base_url(ep.clone())
                } else {
                    OpenAIProvider::new(api_key, model)
                };
                let req = TranslationRequest {
                    text: self.text.clone(),
                    source_lang: self.source_lang.clone(),
                    target_lang: self.target_lang.clone(),
                    formality: None,
                    context: context.clone(),
                    glossary_hints,
                };
                provider.translate(&req).await.map_err(|e| anyhow::anyhow!("{}", e))?
            }
            "ollama" => {
                let provider = OllamaProvider::new(self.endpoint.clone(), self.model.clone());
                let req = TranslationRequest {
                    text: self.text.clone(),
                    source_lang: self.source_lang.clone(),
                    target_lang: self.target_lang.clone(),
                    formality: None,
                    context: context.clone(),
                    glossary_hints,
                };
                provider.translate(&req).await.map_err(|e| anyhow::anyhow!("{}", e))?
            }
            _ => return Err(anyhow::anyhow!("Unknown provider: {}. Use deepl, openai, or ollama", self.provider)),
        };

        println!("{}", serde_json::to_string_pretty(&response)?);
        Ok(())
    }
}
