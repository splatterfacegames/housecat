//! DeepL API integration

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;

use super::{
    Formality, MtError, MtProvider, MtResult, TranslationRequest, TranslationResponse,
    map_language_code,
};

/// DeepL MT provider
pub struct DeepLProvider {
    api_key: String,
    client: Client,
    is_free_api: bool,
}

impl DeepLProvider {
    pub fn new(api_key: String) -> Self {
        let is_free_api = api_key.ends_with(":fx");
        Self {
            api_key,
            client: Client::new(),
            is_free_api,
        }
    }

    fn base_url(&self) -> &str {
        if self.is_free_api {
            "https://api-free.deepl.com/v2"
        } else {
            "https://api.deepl.com/v2"
        }
    }

    fn translate_form(&self, request: &TranslationRequest) -> Vec<(&'static str, String)> {
        let source_lang = map_language_code(&request.source_lang, "deepl");
        let target_lang = map_language_code(&request.target_lang, "deepl");
        let mut form = vec![("text", request.text.clone()), ("target_lang", target_lang)];
        if !source_lang.is_empty() && source_lang != "AUTO" {
            form.push(("source_lang", source_lang));
        }
        if let Some(formality) = request.formality {
            let value = match formality { Formality::Formal => "more", Formality::Informal => "less", Formality::Default => "default" };
            form.push(("formality", value.to_string()));
        }
        if let Some(context) = &request.context {
            form.push(("context", context.clone()));
        }
        form
    }
}

#[async_trait]
impl MtProvider for DeepLProvider {
    fn name(&self) -> &'static str {
        "DeepL"
    }

    async fn translate(&self, request: &TranslationRequest) -> MtResult<TranslationResponse> {
        let url = format!("{}/translate", self.base_url());
        
        let source_lang = map_language_code(&request.source_lang, "deepl");
        let target_lang = map_language_code(&request.target_lang, "deepl");

        let mut form = vec![
            ("text", request.text.clone()),
            ("target_lang", target_lang),
        ];

        // Source lang is optional for auto-detect
        if !source_lang.is_empty() && source_lang != "AUTO" {
            form.push(("source_lang", source_lang));
        }

        // Formality
        if let Some(formality) = request.formality {
            let formality_str = match formality {
                Formality::Formal => "more",
                Formality::Informal => "less",
                Formality::Default => "default",
            };
            form.push(("formality", formality_str.to_string()));
        }

        // Context
        if let Some(ref context) = request.context {
            form.push(("context", context.clone()));
        }

        let response = self.client
            .post(&url)
            .header("Authorization", format!("DeepL-Auth-Key {}", self.api_key))
            .form(&form)
            .send()
            .await?;

        if response.status() == 403 {
            return Err(MtError::AuthFailed);
        }

        if response.status() == 429 {
            return Err(MtError::RateLimit);
        }

        if !response.status().is_success() {
            let error_text = response.text().await.unwrap_or_default();
            return Err(MtError::Api(error_text));
        }

        let result: DeepLResponse = response.json().await?;
        
        if let Some(translation) = result.translations.first() {
            Ok(TranslationResponse {
                translation: translation.text.clone(),
                detected_source_lang: translation.detected_source_language.clone(),
                confidence: None,
                alternatives: Vec::new(),
            })
        } else {
            Err(MtError::Api("No translation returned".to_string()))
        }
    }

    async fn translate_batch(&self, requests: &[TranslationRequest]) -> MtResult<Vec<TranslationResponse>> {
        // DeepL supports batch translation
        if requests.is_empty() {
            return Ok(Vec::new());
        }

        // Group by language pair
        let first = &requests[0];
        let url = format!("{}/translate", self.base_url());
        
        let source_lang = map_language_code(&first.source_lang, "deepl");
        let target_lang = map_language_code(&first.target_lang, "deepl");

        let texts: Vec<String> = requests.iter().map(|r| r.text.clone()).collect();

        let mut form: Vec<(&str, String)> = texts.iter()
            .map(|t| ("text", t.clone()))
            .collect();
        
        form.push(("target_lang", target_lang));
        if !source_lang.is_empty() && source_lang != "AUTO" {
            form.push(("source_lang", source_lang));
        }

        let response = self.client
            .post(&url)
            .header("Authorization", format!("DeepL-Auth-Key {}", self.api_key))
            .form(&form)
            .send()
            .await?;

        if response.status() == 403 {
            return Err(MtError::AuthFailed);
        }
        if response.status() == 429 {
            return Err(MtError::RateLimit);
        }
        if !response.status().is_success() {
            let error_text = response.text().await.unwrap_or_default();
            return Err(MtError::Api(error_text));
        }

        let result: DeepLResponse = response.json().await?;
        
        Ok(result.translations.into_iter().map(|t| TranslationResponse {
            translation: t.text,
            detected_source_lang: t.detected_source_language,
            confidence: None,
            alternatives: Vec::new(),
        }).collect())
    }

    fn supports_language(&self, source: &str, target: &str) -> bool {
        let supported = [
            "BG", "CS", "DA", "DE", "EL", "EN", "ES", "ET", "FI", "FR",
            "HU", "ID", "IT", "JA", "KO", "LT", "LV", "NB", "NL", "PL",
            "PT", "RO", "RU", "SK", "SL", "SV", "TR", "UK", "ZH",
        ];
        
        let src = source.split('-').next().unwrap_or(source).to_uppercase();
        let tgt = target.split('-').next().unwrap_or(target).to_uppercase();
        
        supported.contains(&src.as_str()) && supported.contains(&tgt.as_str())
    }

    fn is_configured(&self) -> bool {
        !self.api_key.is_empty()
    }

    async fn test_connection(&self) -> MtResult<bool> {
        let url = format!("{}/usage", self.base_url());
        
        let response = self.client
            .get(&url)
            .header("Authorization", format!("DeepL-Auth-Key {}", self.api_key))
            .send()
            .await?;

        Ok(response.status().is_success())
    }
}

#[derive(Debug, Deserialize)]
struct DeepLResponse {
    translations: Vec<DeepLTranslation>,
}

#[derive(Debug, Deserialize)]
struct DeepLTranslation {
    text: String,
    detected_source_language: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_language_support() {
        let provider = DeepLProvider::new("test:fx".to_string());
        assert!(provider.supports_language("en", "de"));
        assert!(provider.supports_language("ja", "en"));
        assert!(!provider.supports_language("xx", "yy"));
    }

    #[test]
    fn test_api_url_selection() {
        let free = DeepLProvider::new("test:fx".to_string());
        assert!(free.base_url().contains("api-free"));
        
        let pro = DeepLProvider::new("test".to_string());
        assert!(!pro.base_url().contains("api-free"));
    }

    #[test]
    fn character_context_is_sent_as_deepl_context() {
        let provider = DeepLProvider::new("test:fx".to_string());
        let request = TranslationRequest {
            text: "Line".to_string(),
            source_lang: "en".to_string(),
            target_lang: "ja".to_string(),
            formality: None,
            context: Some("A calm, terse character voice".to_string()),
            glossary_hints: vec![],
        };

        let form = provider.translate_form(&request);
        assert!(form.iter().any(|(key, value)| key == "context" && value == "A calm, terse character voice"));
    }

}
