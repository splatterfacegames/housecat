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

    /// API key (required for DeepL, OpenAI)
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
}

impl MtArgs {
    pub async fn run(&self, _rt: &super::Runtime) -> anyhow::Result<()> {
        let glossary_hints: Vec<GlossaryHint> = if let Some(ref json) = self.glossary {
            serde_json::from_str(json).unwrap_or_default()
        } else {
            vec![]
        };

        let formality = self.formality.as_deref().map(|f| match f {
            "formal" => Formality::Formal,
            "informal" => Formality::Informal,
            _ => Formality::Default,
        });

        let response = match self.provider.as_str() {
            "deepl" => {
                let api_key = self.api_key.as_deref()
                    .ok_or_else(|| anyhow::anyhow!("--api-key required for DeepL"))?;
                let provider = DeepLProvider::new(api_key.to_string());
                let req = TranslationRequest {
                    text: self.text.clone(),
                    source_lang: self.source_lang.clone(),
                    target_lang: self.target_lang.clone(),
                    formality,
                    context: None,
                    glossary_hints,
                };
                provider.translate(&req).await.map_err(|e| anyhow::anyhow!("{}", e))?
            }
            "openai" | "openai_compatible" => {
                let api_key = self.api_key.clone().unwrap_or_default();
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
                    context: None,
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
                    context: None,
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
