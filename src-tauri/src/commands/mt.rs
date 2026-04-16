//! Machine Translation commands

use crate::mt::{
    DeepLProvider, OllamaProvider, OpenAIProvider,
    Formality, GlossaryHint, MtProvider, TranslationRequest, TranslationResponse,
    ollama::{detect_ollama, list_ollama_models, OllamaDetectionResult, OllamaModel},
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

/// Translate text using Ollama with a custom prompt
#[tauri::command]
pub async fn translate_with_ollama_prompt(
    _text: String,
    _source_lang: String,
    _target_lang: String,
    endpoint: String,
    model: String,
    prompt: String,
) -> Result<serde_json::Value, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    let body = serde_json::json!({
        "model": model,
        "prompt": prompt,
        "stream": false,
        "options": {
            "temperature": 0.3,
            "num_predict": 2048
        }
    });

    let response = client
        .post(format!("{}/api/generate", endpoint))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Failed to connect to Ollama: {}", e))?;

    if !response.status().is_success() {
        let error_text = response.text().await.unwrap_or_default();
        return Err(format!("Ollama error: {}", error_text));
    }

    #[derive(serde::Deserialize)]
    struct OllamaResponse {
        response: String,
    }

    let result: OllamaResponse = response.json().await.map_err(|e| e.to_string())?;

    // Return the translated text
    Ok(serde_json::json!({
        "translated_text": result.response.trim()
    }))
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

/// Detect Ollama running on localhost and list available models
#[tauri::command]
pub async fn detect_ollama_server() -> Result<OllamaDetectionResult, String> {
    Ok(detect_ollama().await)
}

/// List models from a specific Ollama endpoint
#[tauri::command]
pub async fn list_ollama_server_models(endpoint: String) -> Result<Vec<OllamaModel>, String> {
    list_ollama_models(&endpoint).await.map_err(|e| e.to_string())
}

/// Generate a commit message for translation changes using Ollama
#[tauri::command]
pub async fn generate_commit_message(
    endpoint: Option<String>,
    model: Option<String>,
    changes_summary: String,
) -> Result<String, String> {
    let endpoint = endpoint.unwrap_or_else(|| "http://localhost:11434".to_string());
    let model = model.unwrap_or_else(|| "gemma4:e4b".to_string());

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let prompt = format!(
        r#"You are a helpful assistant that generates concise git commit messages for translation work.

Based on the following translation changes, generate a brief, professional commit message (1-2 sentences max).
Focus on what was translated, not technical details. Use present tense.

Changes:
{}

Generate only the commit message, nothing else:"#,
        changes_summary
    );

    let body = serde_json::json!({
        "model": model,
        "prompt": prompt,
        "stream": false,
        "options": {
            "temperature": 0.7,
            "num_predict": 100
        }
    });

    let response = client
        .post(format!("{}/api/generate", endpoint))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Failed to connect to Ollama: {}", e))?;

    if !response.status().is_success() {
        let error_text = response.text().await.unwrap_or_default();
        return Err(format!("Ollama error: {}", error_text));
    }

    #[derive(serde::Deserialize)]
    struct OllamaResponse {
        response: String,
    }

    let result: OllamaResponse = response.json().await.map_err(|e| e.to_string())?;

    // Clean up the response - trim whitespace and remove quotes if present
    let message = result.response.trim();
    let message = message.trim_matches('"').trim_matches('\'').trim();

    Ok(message.to_string())
}
