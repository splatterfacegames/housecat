//! Ollama (local LLM) integration for translation

use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use super::{MtError, MtProvider, MtResult, TranslationRequest, TranslationResponse};

/// Ollama MT provider (local LLM)
pub struct OllamaProvider {
    endpoint: String,
    model: String,
    client: Client,
    system_prompt: Option<String>,
}

impl OllamaProvider {
    pub fn new(endpoint: Option<String>, model: Option<String>) -> Self {
        Self {
            endpoint: endpoint.unwrap_or_else(|| "http://localhost:11434".to_string()),
            model: model.unwrap_or_else(|| "llama3.1".to_string()),
            client: Client::new(),
            system_prompt: None,
        }
    }

    pub fn with_system_prompt(mut self, prompt: String) -> Self {
        self.system_prompt = Some(prompt);
        self
    }

    fn build_prompt(&self, request: &TranslationRequest) -> String {
        let mut prompt = format!(
            "Translate the following text from {} to {}.\n\n",
            request.source_lang, request.target_lang
        );

        if !request.glossary_hints.is_empty() {
            prompt.push_str("Use the following terminology:\n");
            for hint in &request.glossary_hints {
                prompt.push_str(&format!("- {} → {}\n", hint.source, hint.target));
            }
            prompt.push('\n');
        }

        prompt.push_str("Text:\n");
        prompt.push_str(&request.text);
        prompt.push_str("\n\nTranslation:");

        prompt
    }
}

impl Default for OllamaProvider {
    fn default() -> Self {
        Self::new(None, None)
    }
}

#[async_trait]
impl MtProvider for OllamaProvider {
    fn name(&self) -> &'static str {
        "Ollama"
    }

    async fn translate(&self, request: &TranslationRequest) -> MtResult<TranslationResponse> {
        let url = format!("{}/api/generate", self.endpoint);

        let system = self.system_prompt.clone().unwrap_or_else(|| {
            format!(
                "You are a professional translator. Translate accurately from {} to {}. \
                 Only output the translation, no explanations.",
                request.source_lang, request.target_lang
            )
        });

        let body = OllamaRequest {
            model: self.model.clone(),
            prompt: self.build_prompt(request),
            system: Some(system),
            stream: false,
            options: Some(OllamaOptions {
                temperature: 0.3,
                num_predict: 4096,
            }),
        };

        let response = self.client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| MtError::Api(format!("Failed to connect to Ollama: {}. Is Ollama running?", e)))?;

        if !response.status().is_success() {
            let error_text = response.text().await.unwrap_or_default();
            return Err(MtError::Api(format!("Ollama error: {}", error_text)));
        }

        let result: OllamaResponse = response.json().await?;

        Ok(TranslationResponse {
            translation: result.response.trim().to_string(),
            detected_source_lang: None,
            confidence: None,
            alternatives: Vec::new(),
        })
    }

    fn supports_language(&self, _source: &str, _target: &str) -> bool {
        // LLMs generally support many languages, depends on model
        true
    }

    fn is_configured(&self) -> bool {
        true // No API key required for local Ollama
    }

    async fn test_connection(&self) -> MtResult<bool> {
        let url = format!("{}/api/tags", self.endpoint);
        
        let response = self.client
            .get(&url)
            .send()
            .await;

        match response {
            Ok(r) => Ok(r.status().is_success()),
            Err(_) => Ok(false),
        }
    }
}

#[derive(Debug, Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    system: Option<String>,
    stream: bool,
    options: Option<OllamaOptions>,
}

#[derive(Debug, Serialize)]
struct OllamaOptions {
    temperature: f32,
    num_predict: u32,
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    response: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let provider = OllamaProvider::default();
        assert!(provider.endpoint.contains("localhost"));
        assert!(provider.is_configured());
    }
}
