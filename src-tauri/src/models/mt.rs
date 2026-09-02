//! Machine Translation models

use serde::{Deserialize, Serialize};

/// MT provider types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MtProvider {
    DeepL,
    OpenAI,
    Anthropic,
    Ollama,
    GoogleTranslate,
    Custom,
}

impl MtProvider {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::DeepL => "DeepL",
            Self::OpenAI => "OpenAI",
            Self::Anthropic => "Anthropic Claude",
            Self::Ollama => "Ollama (Local)",
            Self::GoogleTranslate => "Google Translate",
            Self::Custom => "Custom API",
        }
    }

    pub fn requires_api_key(&self) -> bool {
        !matches!(self, Self::Ollama)
    }

    pub fn supports_formality(&self) -> bool {
        matches!(self, Self::DeepL)
    }
}

/// MT request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MtRequest {
    /// Text to translate
    pub text: String,
    /// Source language code
    pub source_lang: String,
    /// Target language code
    pub target_lang: String,
    /// Provider to use
    pub provider: MtProvider,
    /// Context (for context-aware MT)
    pub context: Option<MtContext>,
    /// Formality preference (if supported)
    pub formality: Option<MtFormality>,
    /// Glossary entries to enforce
    #[serde(default)]
    pub glossary_hints: Vec<GlossaryHint>,
}

/// MT context for better translations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MtContext {
    /// Preceding sentence (already translated)
    pub preceding_source: Option<String>,
    pub preceding_target: Option<String>,
    /// Following sentence
    pub following_source: Option<String>,
    /// Domain/subject hint
    pub domain: Option<String>,
    /// Voice profile prompt
    pub voice_prompt: Option<String>,
}

/// Formality levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MtFormality {
    Formal,
    Informal,
    Default,
}

/// Glossary hint for MT
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlossaryHint {
    pub source: String,
    pub target: String,
}

/// MT response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MtResponse {
    /// Translated text
    pub translation: String,
    /// Provider used
    pub provider: MtProvider,
    /// Model used (if applicable)
    pub model: Option<String>,
    /// Detected source language (if auto-detected)
    pub detected_source_lang: Option<String>,
    /// Confidence score (0-1, if available)
    pub confidence: Option<f32>,
    /// Response time in milliseconds
    pub response_time_ms: u64,
    /// Alternative translations (if available)
    #[serde(default)]
    pub alternatives: Vec<String>,
}

/// MT provider configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MtProviderConfig {
    /// Provider type
    pub provider: MtProvider,
    /// API key, supplied only for the provider request
    pub api_key: Option<String>,
    /// API endpoint (for custom/Ollama)
    pub endpoint: Option<String>,
    /// Model to use
    pub model: Option<String>,
    /// Enabled
    pub enabled: bool,
    /// Priority (lower = higher priority)
    pub priority: u8,
    /// Rate limit (requests per minute)
    pub rate_limit: Option<u32>,
}

impl Default for MtProviderConfig {
    fn default() -> Self {
        Self {
            provider: MtProvider::DeepL,
            api_key: None,
            endpoint: None,
            model: None,
            enabled: false,
            priority: 0,
            rate_limit: None,
        }
    }
}

/// Provider-specific settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepLSettings {
    pub api_key: String,
    pub formality_default: MtFormality,
    pub preserve_formatting: bool,
    pub split_sentences: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAISettings {
    pub api_key: String,
    pub model: String,
    pub temperature: f32,
    pub system_prompt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaSettings {
    pub endpoint: String,
    pub model: String,
    pub system_prompt: Option<String>,
}

/// MT batch request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MtBatchRequest {
    /// Texts to translate
    pub texts: Vec<String>,
    /// Source language
    pub source_lang: String,
    /// Target language
    pub target_lang: String,
    /// Provider
    pub provider: MtProvider,
}

/// MT batch response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MtBatchResponse {
    /// Translations (same order as input)
    pub translations: Vec<String>,
    /// Provider used
    pub provider: MtProvider,
    /// Total response time
    pub response_time_ms: u64,
    /// Errors (index -> error message)
    #[serde(default)]
    pub errors: std::collections::HashMap<usize, String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_provider_properties() {
        assert!(MtProvider::DeepL.requires_api_key());
        assert!(!MtProvider::Ollama.requires_api_key());
        assert!(MtProvider::DeepL.supports_formality());
        assert!(!MtProvider::OpenAI.supports_formality());
    }
}
