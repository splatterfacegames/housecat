//! OpenAI API integration for translation

use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use super::{MtError, MtProvider, MtResult, TranslationRequest, TranslationResponse};

/// Default OpenAI API base URL
pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

/// OpenAI MT provider. Also works against any OpenAI-compatible server
/// (LM Studio, vLLM, llama.cpp, LiteLLM, ...) via `with_base_url`.
pub struct OpenAIProvider {
    api_key: String,
    model: String,
    base_url: String,
    client: Client,
    system_prompt: Option<String>,
}

impl OpenAIProvider {
    pub fn new(api_key: String, model: Option<String>) -> Self {
        Self {
            api_key,
            model: model.unwrap_or_else(|| "gpt-4o-mini".to_string()),
            base_url: OPENAI_BASE_URL.to_string(),
            client: Client::new(),
            system_prompt: None,
        }
    }

    /// Point at an OpenAI-compatible server, e.g. "http://localhost:1234/v1"
    pub fn with_base_url(mut self, base_url: String) -> Self {
        self.base_url = base_url.trim_end_matches('/').to_string();
        self
    }

    pub fn with_system_prompt(mut self, prompt: String) -> Self {
        self.system_prompt = Some(prompt);
        self
    }

    /// Local servers usually don't require auth — only send the header
    /// when a key is configured
    fn maybe_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.api_key.is_empty() {
            req
        } else {
            req.header("Authorization", format!("Bearer {}", self.api_key))
        }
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

        if let Some(ref context) = request.context {
            prompt.push_str(&format!("Context: {}\n\n", context));
        }

        prompt.push_str("Text to translate:\n");
        prompt.push_str(&request.text);
        prompt.push_str("\n\nTranslation:");

        prompt
    }
}

#[async_trait]
impl MtProvider for OpenAIProvider {
    fn name(&self) -> &'static str {
        "OpenAI"
    }

    async fn translate(&self, request: &TranslationRequest) -> MtResult<TranslationResponse> {
        let url = format!("{}/chat/completions", self.base_url);

        let system_message = self.system_prompt.clone().unwrap_or_else(|| {
            format!(
                "You are a professional translator. Translate accurately from {} to {}. \
                 Only output the translation, no explanations or notes.",
                request.source_lang, request.target_lang
            )
        });

        let body = OpenAIRequest {
            model: self.model.clone(),
            messages: vec![
                Message {
                    role: "system".to_string(),
                    content: system_message,
                },
                Message {
                    role: "user".to_string(),
                    content: self.build_prompt(request),
                },
            ],
            temperature: 0.3,
            max_tokens: 4096,
        };

        let response = self
            .maybe_auth(self.client.post(&url))
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await?;

        if response.status() == 401 {
            return Err(MtError::AuthFailed);
        }

        if response.status() == 429 {
            return Err(MtError::RateLimit);
        }

        if !response.status().is_success() {
            let error_text = response.text().await.unwrap_or_default();
            return Err(MtError::Api(error_text));
        }

        let result: OpenAIResponse = response.json().await?;

        if let Some(choice) = result.choices.first() {
            Ok(TranslationResponse {
                translation: choice.message.content.trim().to_string(),
                detected_source_lang: None,
                confidence: None,
                alternatives: Vec::new(),
            })
        } else {
            Err(MtError::Api("No response from OpenAI".to_string()))
        }
    }

    fn supports_language(&self, _source: &str, _target: &str) -> bool {
        // GPT supports virtually all languages
        true
    }

    fn is_configured(&self) -> bool {
        // Local OpenAI-compatible servers don't need a key
        !self.api_key.is_empty() || self.base_url != OPENAI_BASE_URL
    }

    async fn test_connection(&self) -> MtResult<bool> {
        let url = format!("{}/models", self.base_url);

        let response = self.maybe_auth(self.client.get(&url)).send().await?;

        Ok(response.status().is_success())
    }
}

#[derive(Debug, Serialize)]
struct OpenAIRequest {
    model: String,
    messages: Vec<Message>,
    temperature: f32,
    max_tokens: u32,
}

#[derive(Debug, Serialize, Deserialize)]
struct Message {
    role: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct OpenAIResponse {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: Message,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prompt_building() {
        let provider = OpenAIProvider::new("test".to_string(), None);
        let request = TranslationRequest {
            text: "Hello World".to_string(),
            source_lang: "en".to_string(),
            target_lang: "ja".to_string(),
            formality: None,
            context: None,
            glossary_hints: vec![],
        };
        
        let prompt = provider.build_prompt(&request);
        assert!(prompt.contains("Hello World"));
        assert!(prompt.contains("en"));
        assert!(prompt.contains("ja"));
    }
}
