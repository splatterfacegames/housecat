//! Text analysis commands for LLM-powered insights
//!
//! Provides Tauri commands for phrase extraction, character voice analysis,
//! and TM entry suggestions.

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use housecat_core::core::text_analysis::{
    build_voice_analysis_prompt, extract_ngrams, find_repeated_phrases,
    parse_voice_analysis_response, suggest_tm_entries as core_suggest_tm_entries,
    PhraseCluster, SuggestedTmEntry, VoiceAnalysisResult,
};
use housecat_core::db::SegmentRepository;
use housecat_core::models::Segment;

use super::AppState;

/// N-gram extraction result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NgramResult {
    pub phrase: String,
    pub count: usize,
}

/// Analyze phrases in a project's source text
///
/// Finds repeated phrases that appear at least `min_occurrences` times.
#[tauri::command]
pub async fn analyze_phrases(
    state: State<'_, AppState>,
    project_id: String,
    min_occurrences: Option<usize>,
) -> Result<Vec<PhraseCluster>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);

    let segments = repo
        .list_segments_by_project(&uuid)
        .map_err(|e| e.to_string())?;

    if segments.is_empty() {
        return Ok(Vec::new());
    }

    let min_occ = min_occurrences.unwrap_or(3);
    let clusters = find_repeated_phrases(&segments, min_occ);

    Ok(clusters)
}

/// Extract n-grams from project segments
///
/// Returns phrases of length between min_n and max_n words (or characters for CJK).
#[tauri::command]
pub async fn extract_project_ngrams(
    state: State<'_, AppState>,
    project_id: String,
    min_n: Option<usize>,
    max_n: Option<usize>,
    min_count: Option<usize>,
) -> Result<Vec<NgramResult>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);

    let segments = repo
        .list_segments_by_project(&uuid)
        .map_err(|e| e.to_string())?;

    if segments.is_empty() {
        return Ok(Vec::new());
    }

    let min = min_n.unwrap_or(2);
    let max = max_n.unwrap_or(5);
    let threshold = min_count.unwrap_or(2);

    let ngrams = extract_ngrams(&segments, min, max);

    // Filter by minimum count and convert to result type
    let results: Vec<NgramResult> = ngrams
        .into_iter()
        .filter(|(_, count)| *count >= threshold)
        .take(200) // Limit results
        .map(|(phrase, count)| NgramResult { phrase, count })
        .collect();

    Ok(results)
}

/// Analyze character voice using LLM
///
/// Sends selected segments to an LLM for voice analysis.
#[tauri::command]
pub async fn analyze_character_voice(
    state: State<'_, AppState>,
    segment_ids: Vec<String>,
    endpoint: Option<String>,
    model: Option<String>,
) -> Result<VoiceAnalysisResult, String> {
    if segment_ids.is_empty() {
        return Err("No segments provided for analysis".to_string());
    }

    // Fetch segments from database
    let repo = SegmentRepository::new(&state.db);
    let mut segments: Vec<Segment> = Vec::new();

    for id_str in &segment_ids {
        let uuid = Uuid::parse_str(id_str).map_err(|e| e.to_string())?;
        if let Some(segment) = repo.get_segment(&uuid).map_err(|e| e.to_string())? {
            segments.push(segment);
        }
    }

    if segments.is_empty() {
        return Err("No valid segments found".to_string());
    }

    // Build the analysis prompt
    let prompt = build_voice_analysis_prompt(&segments);

    // Send to Ollama
    let endpoint = endpoint.unwrap_or_else(|| "http://localhost:11434".to_string());
    let model = model.unwrap_or_else(|| "gemma3:12b".to_string());

    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    let body = serde_json::json!({
        "model": model,
        "prompt": prompt,
        "system": "You are an expert linguist and literary analyst specializing in character voice analysis for translation. Provide detailed, structured analysis that helps translators maintain consistent character voice.",
        "stream": false,
        "options": {
            "temperature": 0.7,
            "num_predict": 2048
        }
    });

    let response = client
        .post(format!("{}/api/generate", endpoint))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Failed to connect to Ollama: {}. Is Ollama running?", e))?;

    if !response.status().is_success() {
        let error_text = response.text().await.unwrap_or_default();
        return Err(format!("Ollama error: {}", error_text));
    }

    #[derive(Deserialize)]
    struct OllamaResponse {
        response: String,
    }

    let result: OllamaResponse = response.json().await.map_err(|e| e.to_string())?;

    // Parse the response into structured format
    let analysis = parse_voice_analysis_response(&result.response);

    Ok(analysis)
}

/// Get the raw voice analysis prompt without sending to LLM
///
/// Useful for debugging or manual analysis.
#[tauri::command]
pub async fn get_voice_analysis_prompt(
    state: State<'_, AppState>,
    segment_ids: Vec<String>,
) -> Result<String, String> {
    if segment_ids.is_empty() {
        return Err("No segments provided".to_string());
    }

    let repo = SegmentRepository::new(&state.db);
    let mut segments: Vec<Segment> = Vec::new();

    for id_str in &segment_ids {
        let uuid = Uuid::parse_str(id_str).map_err(|e| e.to_string())?;
        if let Some(segment) = repo.get_segment(&uuid).map_err(|e| e.to_string())? {
            segments.push(segment);
        }
    }

    if segments.is_empty() {
        return Err("No valid segments found".to_string());
    }

    let prompt = build_voice_analysis_prompt(&segments);
    Ok(prompt)
}

/// Suggest TM entries based on phrase analysis
///
/// Analyzes a project's repeated phrases and suggests which ones would make good TM entries.
#[tauri::command]
pub async fn suggest_tm_entries(
    state: State<'_, AppState>,
    project_id: String,
    min_occurrences: Option<usize>,
) -> Result<Vec<SuggestedTmEntry>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);

    let segments = repo
        .list_segments_by_project(&uuid)
        .map_err(|e| e.to_string())?;

    if segments.is_empty() {
        return Ok(Vec::new());
    }

    // Find repeated phrases
    let min_occ = min_occurrences.unwrap_or(3);
    let clusters = find_repeated_phrases(&segments, min_occ);

    // Filter to translated segments for consistency checking
    let translated_segments: Vec<Segment> = segments
        .into_iter()
        .filter(|s| !s.target.is_empty())
        .collect();

    // Generate suggestions
    let suggestions = core_suggest_tm_entries(&clusters, &translated_segments);

    Ok(suggestions)
}

/// Analyze phrase consistency across translations
///
/// Checks if the same source phrase has been translated consistently.
#[tauri::command]
pub async fn analyze_translation_consistency(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ConsistencyIssue>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);

    let segments = repo
        .list_segments_by_project(&uuid)
        .map_err(|e| e.to_string())?;

    // Group segments by source text
    let mut source_groups: std::collections::HashMap<String, Vec<&Segment>> =
        std::collections::HashMap::new();

    for segment in &segments {
        if !segment.target.is_empty() {
            source_groups
                .entry(segment.source.clone())
                .or_default()
                .push(segment);
        }
    }

    // Find inconsistencies
    let mut issues = Vec::new();

    for (source, group_segments) in source_groups {
        if group_segments.len() < 2 {
            continue;
        }

        // Collect unique translations
        let mut translations: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();

        for seg in &group_segments {
            translations
                .entry(seg.target.clone())
                .or_default()
                .push(seg.id.to_string());
        }

        // If there are multiple different translations, it's an inconsistency
        if translations.len() > 1 {
            let variants: Vec<TranslationVariant> = translations
                .into_iter()
                .map(|(target, segment_ids)| TranslationVariant {
                    target,
                    count: segment_ids.len(),
                    segment_ids,
                })
                .collect();

            issues.push(ConsistencyIssue {
                source,
                total_occurrences: group_segments.len(),
                variant_count: variants.len(),
                variants,
            });
        }
    }

    // Sort by number of occurrences descending
    issues.sort_by(|a, b| b.total_occurrences.cmp(&a.total_occurrences));

    Ok(issues)
}

/// A translation consistency issue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsistencyIssue {
    /// The source text that has inconsistent translations
    pub source: String,
    /// Total number of times this source appears
    pub total_occurrences: usize,
    /// Number of different translations
    pub variant_count: usize,
    /// The different translation variants
    pub variants: Vec<TranslationVariant>,
}

/// A translation variant
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationVariant {
    /// The target text
    pub target: String,
    /// Number of segments with this translation
    pub count: usize,
    /// IDs of segments with this translation
    pub segment_ids: Vec<String>,
}
