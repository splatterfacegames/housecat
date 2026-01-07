//! Machine Translation commands

use crate::mt::{
    DeepLProvider, OllamaProvider, OpenAIProvider,
    Formality, GlossaryHint, MtProvider, TranslationRequest, TranslationResponse,
};

#[tauri::command]
pub async fn translate_with_deepl(
    api_key: String,
    text: String,
    source_lang: String,
    target_lang: String,
    formality: Option<String>,
) -> Result<TranslationResponse, String> {
    let provider = DeepLProvider::new(api_key);
    
    let formality_enum = formality.map(|f| match f.as_str() {
        "formal" => Formality::Formal,
        "informal" => Formality::Informal,
        _ => Formality::Default,
    });
    
    let request = TranslationRequest {
        text,
        source_lang,
        target_lang,
        formality: formality_enum,
        context: None,
        glossary_hints: vec![],
    };
    
    provider.translate(&request).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn translate_with_openai(
    api_key: String,
    text: String,
    source_lang: String,
    target_lang: String,
    model: Option<String>,
    glossary_hints: Option<Vec<GlossaryHint>>,
) -> Result<TranslationResponse, String> {
    let provider = OpenAIProvider::new(api_key, model);
    
    let request = TranslationRequest {
        text,
        source_lang,
        target_lang,
        formality: None,
        context: None,
        glossary_hints: glossary_hints.unwrap_or_default(),
    };
    
    provider.translate(&request).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn translate_with_ollama(
    text: String,
    source_lang: String,
    target_lang: String,
    endpoint: Option<String>,
    model: Option<String>,
) -> Result<TranslationResponse, String> {
    let provider = OllamaProvider::new(endpoint, model);
    
    let request = TranslationRequest {
        text,
        source_lang,
        target_lang,
        formality: None,
        context: None,
        glossary_hints: vec![],
    };
    
    provider.translate(&request).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn test_deepl_connection(api_key: String) -> Result<bool, String> {
    let provider = DeepLProvider::new(api_key);
    provider.test_connection().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn test_openai_connection(api_key: String) -> Result<bool, String> {
    let provider = OpenAIProvider::new(api_key, None);
    provider.test_connection().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn test_ollama_connection(endpoint: Option<String>) -> Result<bool, String> {
    let provider = OllamaProvider::new(endpoint, None);
    provider.test_connection().await.map_err(|e| e.to_string())
}
