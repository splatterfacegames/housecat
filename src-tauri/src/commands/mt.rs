//! Machine Translation commands

use housecat_core::mt::{
    DeepLProvider, OllamaProvider, OpenAIProvider,
    Formality, GlossaryHint, MtProvider, TranslationRequest, TranslationResponse,
    ollama::{detect_ollama, list_ollama_models, OllamaDetectionResult, OllamaModel},
    openai_compat::{
        detect_lm_studio, list_openai_compat_models,
        OpenAICompatDetectionResult, OpenAICompatModel,
    },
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

/// Translate using any OpenAI-compatible server (LM Studio, vLLM, ...)
#[tauri::command]
pub async fn translate_with_openai_compatible(
    endpoint: String,
    api_key: Option<String>,
    model: String,
    text: String,
    source_lang: String,
    target_lang: String,
    glossary_hints: Option<Vec<GlossaryHint>>,
) -> Result<TranslationResponse, String> {
    let provider = OpenAIProvider::new(api_key.unwrap_or_default(), Some(model))
        .with_base_url(endpoint);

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

/// Translate using an OpenAI-compatible server with a fully custom prompt.
/// Mirror of translate_with_ollama_prompt for the batch translation flow.
#[tauri::command]
pub async fn translate_with_openai_compatible_prompt(
    endpoint: String,
    api_key: Option<String>,
    model: String,
    prompt: String,
) -> Result<serde_json::Value, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    let body = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "user", "content": prompt }
        ],
        "temperature": 0.3,
        "max_tokens": 2048
    });

    let url = format!("{}/chat/completions", endpoint.trim_end_matches('/'));
    let mut req = client.post(&url).json(&body);
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        req = req.header("Authorization", format!("Bearer {}", key));
    }

    let response = req
        .send()
        .await
        .map_err(|e| format!("Failed to connect to server: {}", e))?;

    if !response.status().is_success() {
        let error_text = response.text().await.unwrap_or_default();
        return Err(format!("Server error: {}", error_text));
    }

    #[derive(serde::Deserialize)]
    struct ChatResponse {
        choices: Vec<ChatChoice>,
    }
    #[derive(serde::Deserialize)]
    struct ChatChoice {
        message: ChatMessage,
    }
    #[derive(serde::Deserialize)]
    struct ChatMessage {
        content: String,
    }

    let result: ChatResponse = response.json().await.map_err(|e| e.to_string())?;
    let content = result
        .choices
        .first()
        .map(|c| c.message.content.trim().to_string())
        .ok_or_else(|| "No response from server".to_string())?;

    Ok(serde_json::json!({
        "translated_text": content
    }))
}

/// Detect LM Studio running on localhost and list available models
#[tauri::command]
pub async fn detect_lm_studio_server() -> Result<OpenAICompatDetectionResult, String> {
    Ok(detect_lm_studio().await)
}

/// List models from any OpenAI-compatible endpoint
#[tauri::command]
pub async fn list_openai_compatible_models(
    endpoint: String,
    api_key: Option<String>,
) -> Result<Vec<OpenAICompatModel>, String> {
    list_openai_compat_models(&endpoint, api_key.as_deref())
        .await
        .map_err(|e| e.to_string())
}

/// Test connection to an OpenAI-compatible endpoint
#[tauri::command]
pub async fn test_openai_compatible_connection(
    endpoint: String,
    api_key: Option<String>,
) -> Result<bool, String> {
    Ok(list_openai_compat_models(&endpoint, api_key.as_deref())
        .await
        .is_ok())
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

/// Generate a commit message with any OpenAI-compatible chat-completions API.
#[tauri::command]
pub async fn generate_commit_message_openai_compatible(
    endpoint: String,
    api_key: Option<String>,
    model: String,
    changes_summary: String,
) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let prompt = format!(
        "Generate a concise, professional git commit message for the translation changes below. \
Use present tense, focus on what was translated, and return only the message (one or two sentences).\n\n{}",
        changes_summary
    );
    let body = serde_json::json!({
        "model": model,
        "messages": [{ "role": "user", "content": prompt }],
        "temperature": 0.7,
        "max_tokens": 100,
        "stream": false
    });

    let url = format!("{}/chat/completions", endpoint.trim_end_matches('/'));
    let mut request = client.post(url).json(&body);
    if let Some(key) = api_key.filter(|key| !key.is_empty()) {
        request = request.bearer_auth(key);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("Failed to connect to OpenAI-compatible endpoint: {}", e))?;

    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        return Err(format!("OpenAI-compatible endpoint returned {}: {}", status, detail));
    }

    let result: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    let message = result["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "Endpoint response did not contain choices[0].message.content".to_string())?
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string();
    Ok(message)
}
