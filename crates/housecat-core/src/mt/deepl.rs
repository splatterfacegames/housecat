//! DeepL API integration

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use crate::models::LanguageCode;

use super::{
    Formality, MtError, MtProvider, MtResult, TranslationRequest, TranslationResponse,
    provider_http_error, validated_language_pair,
};

fn map_language_code_for_deepl(lang: &str, source: bool) -> String {
    let base = lang.split('-').next().unwrap_or(lang).to_ascii_uppercase();
    match (base.as_str(), source, lang.to_ascii_uppercase().as_str()) {
        ("EN", true, _) => "EN".to_string(),
        ("EN", false, "EN-GB") => "EN-GB".to_string(),
        ("EN", false, "EN-US") => "EN-US".to_string(),
        ("EN", false, _) => "EN-US".to_string(),
        ("PT", false, "PT-BR") => "PT-BR".to_string(),
        ("PT", true, _) => "PT".to_string(),
        ("PT", false, _) => "PT-PT".to_string(),
        ("ZH", _, _) => "ZH".to_string(),
        ("ES", _, _) => "ES".to_string(),
        _ => base,
    }
}

/// DeepL MT provider
pub struct DeepLProvider {
    api_key: String,
    client: Client,
    is_free_api: bool,
    /// Set only by [`DeepLProvider::with_base_url`]; `None` means DeepL's own
    /// free or pro host, chosen from the key.
    base_url_override: Option<String>,
}

impl DeepLProvider {
    pub fn new(api_key: String) -> Self {
        let is_free_api = api_key.ends_with(":fx");
        Self {
            api_key,
            client: Client::new(),
            is_free_api,
            base_url_override: None,
        }
    }

    /// Send requests to `base_url` instead of DeepL's own host. For a
    /// DeepL-compatible proxy, and for tests that check what goes on the wire.
    pub fn with_base_url(mut self, base_url: String) -> Self {
        self.base_url_override = Some(base_url.trim_end_matches('/').to_string());
        self
    }

    fn base_url(&self) -> &str {
        if let Some(base_url) = &self.base_url_override {
            return base_url;
        }
        if self.is_free_api {
            "https://api-free.deepl.com/v2"
        } else {
            "https://api.deepl.com/v2"
        }
    }

    fn translate_form(&self, request: &TranslationRequest) -> Vec<(&'static str, String)> {
        let source_lang = map_language_code_for_deepl(&request.source_lang, true);
        let target_lang = map_language_code_for_deepl(&request.target_lang, false);
        let mut form = vec![("text", request.text.clone()), ("target_lang", target_lang)];
        if !source_lang.is_empty() && source_lang != "AUTO" { form.push(("source_lang", source_lang)); }
        if let Some(formality) = request.formality {
            let value = match formality { Formality::Formal => "more", Formality::Informal => "less", Formality::Default => "default" };
            form.push(("formality", value.to_string()));
        }
        if let Some(context) = &request.context { form.push(("context", context.clone())); }
        form
    }
}

#[async_trait]
impl MtProvider for DeepLProvider {
    fn name(&self) -> &'static str {
        "DeepL"
    }

    async fn translate(&self, request: &TranslationRequest) -> MtResult<TranslationResponse> {
        validated_language_pair(request)?;
        let url = format!("{}/translate", self.base_url());
        
        let form = self.translate_form(request);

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
            return Err(provider_http_error("DeepL", response.status().as_u16()));
        }

        let result: DeepLResponse = response.json().await?;
        
        if let Some(translation) = result.translations.first() {
            Ok(TranslationResponse {
                translation: translation.text.clone(),
                detected_source_lang: translation.detected_source_language.clone(),
                confidence: None,
                alternatives: Vec::new(),
                flags: Vec::new(),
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
        validated_language_pair(first)?;
        for request in requests.iter().skip(1) {
            validated_language_pair(request)?;
        }
        let url = format!("{}/translate", self.base_url());
        
        let source_lang = map_language_code_for_deepl(&first.source_lang, true);
        let target_lang = map_language_code_for_deepl(&first.target_lang, false);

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
            return Err(provider_http_error("DeepL", response.status().as_u16()));
        }

        let result: DeepLResponse = response.json().await?;
        
        Ok(result.translations.into_iter().map(|t| TranslationResponse {
            translation: t.text,
            detected_source_lang: t.detected_source_language,
            confidence: None,
            alternatives: Vec::new(),
                flags: Vec::new(),
        }).collect())
    }

    fn supports_language(&self, source: &str, target: &str) -> bool {
        if LanguageCode::new(source).is_err() || LanguageCode::new(target).is_err() {
            return false;
        }
        let supported_source = [
            "BG", "CS", "DA", "DE", "EL", "EN", "ES", "ET", "FI", "FR",
            "HU", "ID", "IT", "JA", "KO", "LT", "LV", "NB", "NL", "PL",
            "PT", "RO", "RU", "SK", "SL", "SV", "TR", "UK", "ZH",
        ];
        let supported_target = [
            "BG", "CS", "DA", "DE", "EL", "EN-GB", "EN-US", "ES", "ET", "FI", "FR",
            "HU", "ID", "IT", "JA", "KO", "LT", "LV", "NB", "NL", "PL", "PT-BR", "PT-PT",
            "RO", "RU", "SK", "SL", "SV", "TR", "UK", "ZH",
        ];
        let mapped_source = map_language_code_for_deepl(source, true);
        let mapped_target = map_language_code_for_deepl(target, false);
        supported_source.contains(&mapped_source.as_str()) && supported_target.contains(&mapped_target.as_str())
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
    fn maps_deepl_languages_by_direction_without_dropping_valid_variants() {
        let provider = DeepLProvider::new("test:fx".to_string());
        let source_form = provider.translate_form(&TranslationRequest {
            text: "x".to_string(), source_lang: "en-US".to_string(), target_lang: "ja".to_string(),
            formality: None, context: None, glossary_hints: vec![],
        });
        assert!(source_form.iter().any(|(key, value)| *key == "source_lang" && value == "EN"));

        let target_form = provider.translate_form(&TranslationRequest {
            text: "x".to_string(), source_lang: "en".to_string(), target_lang: "en-US".to_string(),
            formality: None, context: None, glossary_hints: vec![],
        });
        assert!(target_form.iter().any(|(key, value)| *key == "target_lang" && value == "EN-US"));
        assert_eq!(map_language_code_for_deepl("zh-Hant", false), "ZH");
        assert_eq!(map_language_code_for_deepl("es-419", false), "ES");
    }

    #[test]
    fn rejects_unsupported_directional_deepl_pairs() {
        let provider = DeepLProvider::new("test:fx".to_string());
        assert!(provider.supports_language("en", "ja"));
        assert!(provider.supports_language("en", "en-US"));
        assert!(!provider.supports_language("qaa", "ja"));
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
        assert!(form.iter().any(|(key, value)| *key == "context" && value == "A calm, terse character voice"));
    }

}
