//! Detection and model listing for OpenAI-compatible servers
//! (LM Studio, vLLM, llama.cpp server, LiteLLM, ...)
//!
//! These servers expose `GET {base_url}/models` returning
//! `{ "data": [ { "id": "..." }, ... ] }`. LM Studio listens on
//! port 1234 by default.

use reqwest::Client;
use serde::{Deserialize, Serialize};

use super::{MtError, MtResult};

/// Default LM Studio endpoint (OpenAI-compatible API root)
pub const LM_STUDIO_BASE_URL: &str = "http://localhost:1234/v1";

/// A model exposed by an OpenAI-compatible server
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAICompatModel {
    pub id: String,
    #[serde(default)]
    pub owned_by: Option<String>,
}

/// Detection result for an OpenAI-compatible server
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAICompatDetectionResult {
    pub running: bool,
    pub endpoint: String,
    pub models: Vec<OpenAICompatModel>,
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    data: Vec<OpenAICompatModel>,
}

fn short_timeout_client(secs: u64) -> Client {
    Client::builder()
        .timeout(std::time::Duration::from_secs(secs))
        .build()
        .unwrap_or_default()
}

/// Detect LM Studio running on localhost
pub async fn detect_lm_studio() -> OpenAICompatDetectionResult {
    let endpoints = [
        "http://localhost:1234/v1",
        "http://127.0.0.1:1234/v1",
    ];

    let client = short_timeout_client(2);

    for endpoint in endpoints {
        if let Ok(models) = fetch_models(&client, endpoint, None).await {
            return OpenAICompatDetectionResult {
                running: true,
                endpoint: endpoint.to_string(),
                models,
            };
        }
    }

    OpenAICompatDetectionResult {
        running: false,
        endpoint: LM_STUDIO_BASE_URL.to_string(),
        models: Vec::new(),
    }
}

/// List models from an OpenAI-compatible endpoint
pub async fn list_openai_compat_models(
    endpoint: &str,
    api_key: Option<&str>,
) -> MtResult<Vec<OpenAICompatModel>> {
    let client = short_timeout_client(5);
    fetch_models(&client, endpoint, api_key).await
}

async fn fetch_models(
    client: &Client,
    endpoint: &str,
    api_key: Option<&str>,
) -> MtResult<Vec<OpenAICompatModel>> {
    let url = format!("{}/models", endpoint.trim_end_matches('/'));

    let mut req = client.get(&url);
    if let Some(key) = api_key {
        if !key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", key));
        }
    }

    let response = req.send().await?;

    if response.status() == 401 {
        return Err(MtError::AuthFailed);
    }
    if !response.status().is_success() {
        return Err(MtError::Api(format!(
            "Server returned {} for {}",
            response.status(),
            url
        )));
    }

    let models: ModelsResponse = response.json().await?;
    Ok(models.data)
}
