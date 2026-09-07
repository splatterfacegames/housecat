//! Text analysis and phrase clustering for LLM-powered insights
//!
//! Provides phrase extraction, n-gram analysis, and character voice analysis
//! prompts for integration with local or hosted LLM endpoints.

use std::collections::HashMap;
use serde::{Deserialize, Serialize};

use crate::models::Segment;

/// A cluster of repeated phrases found in the source text
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhraseCluster {
    /// The repeated phrase
    pub phrase: String,
    /// Number of occurrences
    pub count: usize,
    /// IDs of segments containing this phrase
    pub segment_ids: Vec<String>,
}

/// A suggested TM entry based on phrase analysis
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestedTmEntry {
    /// Source phrase
    pub source: String,
    /// Number of occurrences in the project
    pub occurrences: usize,
    /// Segment IDs where this phrase appears
    pub segment_ids: Vec<String>,
    /// Suggested priority (based on frequency and length)
    pub priority: u8,
    /// Reason for suggestion
    pub reason: String,
}

/// Character voice analysis result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceAnalysisResult {
    /// Raw LLM response
    pub raw_response: String,
    /// Formality level detected
    pub formality: Option<String>,
    /// Speech patterns identified
    pub speech_patterns: Vec<String>,
    /// Vocabulary tendencies
    pub vocabulary_notes: Vec<String>,
    /// Gender/age markers (especially for Japanese)
    pub gender_age_markers: Vec<String>,
}

/// Extract n-grams from segments
///
/// Returns a vector of (phrase, count) tuples sorted by count descending.
///
/// # Arguments
/// * `segments` - The segments to analyze
/// * `min_n` - Minimum n-gram size (words)
/// * `max_n` - Maximum n-gram size (words)
pub fn extract_ngrams(segments: &[Segment], min_n: usize, max_n: usize) -> Vec<(String, usize)> {
    let mut ngram_counts: HashMap<String, usize> = HashMap::new();

    for segment in segments {
        let source = &segment.source;

        // Detect if text is CJK (different tokenization)
        let is_cjk = source.chars().any(|c| {
            matches!(c,
                '\u{4E00}'..='\u{9FFF}' |  // CJK Unified Ideographs
                '\u{3400}'..='\u{4DBF}' |  // CJK Unified Ideographs Extension A
                '\u{3040}'..='\u{309F}' |  // Hiragana
                '\u{30A0}'..='\u{30FF}' |  // Katakana
                '\u{AC00}'..='\u{D7AF}'    // Hangul Syllables
            )
        });

        if is_cjk {
            // For CJK, use character-based n-grams
            let chars: Vec<char> = source.chars()
                .filter(|c| !c.is_whitespace() && !is_cjk_punctuation(*c))
                .collect();

            for n in min_n..=max_n {
                if chars.len() >= n {
                    for i in 0..=(chars.len() - n) {
                        let ngram: String = chars[i..i + n].iter().collect();
                        *ngram_counts.entry(ngram).or_insert(0) += 1;
                    }
                }
            }
        } else {
            // For alphabetic languages, use word-based n-grams
            let words: Vec<&str> = source
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| c.is_ascii_punctuation()))
                .filter(|w| !w.is_empty())
                .collect();

            for n in min_n..=max_n {
                if words.len() >= n {
                    for i in 0..=(words.len() - n) {
                        let ngram = words[i..i + n].join(" ");
                        *ngram_counts.entry(ngram).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    // Sort by count descending
    let mut result: Vec<(String, usize)> = ngram_counts.into_iter().collect();
    result.sort_by(|a, b| b.1.cmp(&a.1));
    result
}

/// Check if a character is CJK punctuation
fn is_cjk_punctuation(c: char) -> bool {
    matches!(c,
        '\u{3000}'..='\u{303F}' |  // CJK Punctuation
        '\u{FF00}'..='\u{FFEF}'    // Fullwidth Forms (includes fullwidth punctuation)
    )
}

/// Find repeated phrases in segments
///
/// Returns phrase clusters with at least `min_occurrences` appearances.
///
/// # Arguments
/// * `segments` - The segments to analyze
/// * `min_occurrences` - Minimum number of occurrences to include
pub fn find_repeated_phrases(segments: &[Segment], min_occurrences: usize) -> Vec<PhraseCluster> {
    // Build a map of phrases to segment IDs
    let mut phrase_segments: HashMap<String, Vec<String>> = HashMap::new();

    // Detect language mode from first segment
    let is_cjk = segments.first().map_or(false, |s| {
        s.source.chars().any(|c| {
            matches!(c,
                '\u{4E00}'..='\u{9FFF}' |
                '\u{3400}'..='\u{4DBF}' |
                '\u{3040}'..='\u{309F}' |
                '\u{30A0}'..='\u{30FF}' |
                '\u{AC00}'..='\u{D7AF}'
            )
        })
    });

    // Extract phrases of varying lengths (2-6 words/chars for meaningful phrases)
    let min_n = if is_cjk { 2 } else { 2 };
    let max_n = if is_cjk { 8 } else { 6 };

    for segment in segments {
        let source = &segment.source;
        let segment_id = segment.id.to_string();

        if is_cjk {
            let chars: Vec<char> = source.chars()
                .filter(|c| !c.is_whitespace() && !is_cjk_punctuation(*c))
                .collect();

            for n in min_n..=max_n {
                if chars.len() >= n {
                    for i in 0..=(chars.len() - n) {
                        let ngram: String = chars[i..i + n].iter().collect();
                        phrase_segments
                            .entry(ngram)
                            .or_default()
                            .push(segment_id.clone());
                    }
                }
            }
        } else {
            let words: Vec<&str> = source
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| c.is_ascii_punctuation()))
                .filter(|w| !w.is_empty())
                .collect();

            for n in min_n..=max_n {
                if words.len() >= n {
                    for i in 0..=(words.len() - n) {
                        let ngram = words[i..i + n].join(" ");
                        phrase_segments
                            .entry(ngram)
                            .or_default()
                            .push(segment_id.clone());
                    }
                }
            }
        }
    }

    // Filter by minimum occurrences and deduplicate segment IDs
    let mut clusters: Vec<PhraseCluster> = phrase_segments
        .into_iter()
        .filter_map(|(phrase, mut segment_ids)| {
            // Deduplicate segment IDs (same phrase can appear multiple times in one segment)
            segment_ids.sort();
            segment_ids.dedup();

            let count = segment_ids.len();
            if count >= min_occurrences {
                Some(PhraseCluster {
                    phrase,
                    count,
                    segment_ids,
                })
            } else {
                None
            }
        })
        .collect();

    // Sort by count descending, then by phrase length descending (longer phrases are more valuable)
    clusters.sort_by(|a, b| {
        b.count.cmp(&a.count)
            .then_with(|| b.phrase.len().cmp(&a.phrase.len()))
    });

    // Remove subphrases that are contained in longer phrases with similar counts
    filter_subphrases(&mut clusters);

    clusters
}

/// Filter out subphrases that are contained in longer phrases
fn filter_subphrases(clusters: &mut Vec<PhraseCluster>) {
    let phrases: Vec<(String, usize)> = clusters.iter()
        .map(|c| (c.phrase.clone(), c.count))
        .collect();

    clusters.retain(|cluster| {
        // Keep if no longer phrase contains this one with similar count
        !phrases.iter().any(|(other_phrase, other_count)| {
            other_phrase.len() > cluster.phrase.len()
                && other_phrase.contains(&cluster.phrase)
                && (*other_count as f64 / cluster.count as f64) > 0.8
        })
    });
}

/// Build a prompt for character voice analysis
///
/// Creates a structured prompt for an LLM to analyze character voice patterns.
///
/// # Arguments
/// * `segments` - The segments to analyze (typically from a single character/speaker)
pub fn build_voice_analysis_prompt(segments: &[Segment]) -> String {
    // Collect source texts (limit to prevent overly long prompts)
    let sample_texts: Vec<&str> = segments
        .iter()
        .take(50) // Limit to 50 segments for reasonable context
        .map(|s| s.source.as_str())
        .collect();

    // Detect language for specialized analysis
    let has_japanese = sample_texts.iter().any(|t| {
        t.chars().any(|c| matches!(c,
            '\u{3040}'..='\u{309F}' |  // Hiragana
            '\u{30A0}'..='\u{30FF}'    // Katakana
        ))
    });

    let sample_block = sample_texts.join("\n---\n");

    let mut prompt = String::from(
r#"You are analyzing the speech patterns of a character in a text to help translators maintain consistent voice. Analyze the following text samples and provide insights about the character's voice.

## Text Samples

"#);

    prompt.push_str(&sample_block);

    prompt.push_str(r#"

## Analysis Required

Please analyze the above text samples and provide:

### 1. Formality Level
Classify the speech as one of: casual, polite, formal, archaic
Explain the markers that indicate this level.

### 2. Speech Patterns
Identify recurring patterns such as:
- Use of contractions or full forms
- Typical sentence endings
- Verbal tics or catchphrases
- Sentence length tendencies
- Question patterns

### 3. Vocabulary Tendencies
Note any patterns in:
- Word choice sophistication
- Technical or specialized terminology
- Emotional language
- Euphemisms or direct language

"#);

    if has_japanese {
        prompt.push_str(r#"### 4. Japanese-Specific Markers
Since this appears to be Japanese text, also analyze:
- First-person pronouns used (俺、私、僕、わたくし、あたし、etc.)
- Sentence-final particles (よ、ね、わ、ぞ、かしら、だ、です、etc.)
- Honorific usage patterns (-さん、-くん、-様、etc.)
- Masculine/feminine speech markers
- Age indicators in speech style

"#);
    }

    prompt.push_str(r#"## Output Format

Provide your analysis in a structured format with clear sections for each category above.
Be specific and cite examples from the text where relevant.
Focus on patterns that would help a translator maintain consistent character voice.
"#);

    prompt
}

/// Suggest TM entries based on phrase clusters
///
/// Analyzes phrase clusters to suggest which phrases would make good TM entries.
///
/// # Arguments
/// * `clusters` - Phrase clusters from `find_repeated_phrases`
/// * `translated_segments` - Segments that have been translated (to check for consistent translations)
pub fn suggest_tm_entries(
    clusters: &[PhraseCluster],
    translated_segments: &[Segment],
) -> Vec<SuggestedTmEntry> {
    let mut suggestions = Vec::new();

    // Build a map of source text to translations for consistency checking
    let mut source_translations: HashMap<&str, Vec<&str>> = HashMap::new();
    for segment in translated_segments {
        if !segment.target.is_empty() && segment.source.len() > 3 {
            source_translations
                .entry(segment.source.as_str())
                .or_default()
                .push(segment.target.as_str());
        }
    }

    for cluster in clusters {
        // Calculate priority based on:
        // 1. Frequency (more occurrences = higher priority)
        // 2. Length (longer phrases = higher priority, but not too long)
        // 3. Word count (2-6 words is ideal)

        let word_count = if cluster.phrase.contains(' ') {
            cluster.phrase.split_whitespace().count()
        } else {
            // For CJK, count characters
            cluster.phrase.chars().count()
        };

        let frequency_score = (cluster.count as f64).ln().min(5.0) * 20.0;
        let length_score = match word_count {
            2..=4 => 30.0,
            5..=6 => 20.0,
            7..=8 => 10.0,
            _ => 5.0,
        };

        let priority = ((frequency_score + length_score) as u8).min(100);

        // Only suggest if it appears multiple times
        if cluster.count >= 3 && word_count >= 2 {
            let reason = format!(
                "Appears {} times across {} segments. {} phrase with {} units.",
                cluster.count,
                cluster.segment_ids.len(),
                if word_count >= 4 { "Substantial" } else { "Short" },
                word_count
            );

            suggestions.push(SuggestedTmEntry {
                source: cluster.phrase.clone(),
                occurrences: cluster.count,
                segment_ids: cluster.segment_ids.clone(),
                priority,
                reason,
            });
        }
    }

    // Sort by priority descending
    suggestions.sort_by(|a, b| b.priority.cmp(&a.priority));

    // Limit to top suggestions
    suggestions.truncate(50);

    suggestions
}

/// Parse voice analysis response from LLM
///
/// Attempts to extract structured information from the LLM's response.
pub fn parse_voice_analysis_response(response: &str) -> VoiceAnalysisResult {
    let mut result = VoiceAnalysisResult {
        raw_response: response.to_string(),
        formality: None,
        speech_patterns: Vec::new(),
        vocabulary_notes: Vec::new(),
        gender_age_markers: Vec::new(),
    };

    // Try to extract formality level
    let formality_keywords = ["casual", "polite", "formal", "archaic"];
    for keyword in formality_keywords {
        if response.to_lowercase().contains(&format!("formality level: {}", keyword))
            || response.to_lowercase().contains(&format!("formality: {}", keyword))
            || response.to_lowercase().contains(&format!("classify the speech as {}", keyword))
        {
            result.formality = Some(keyword.to_string());
            break;
        }
    }

    // If no explicit match, try to infer from context
    if result.formality.is_none() {
        for keyword in formality_keywords {
            if response.to_lowercase().contains(keyword) {
                result.formality = Some(keyword.to_string());
                break;
            }
        }
    }

    // Extract bullet points as patterns/notes
    for line in response.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('-') || trimmed.starts_with('•') || trimmed.starts_with('*') {
            let content = trimmed.trim_start_matches(|c| c == '-' || c == '•' || c == '*').trim();
            if !content.is_empty() {
                // Categorize based on section context (simplified heuristic)
                if content.contains("pronoun") || content.contains("marker") ||
                   content.contains("俺") || content.contains("私") || content.contains("僕") {
                    result.gender_age_markers.push(content.to_string());
                } else if content.contains("pattern") || content.contains("ending") ||
                          content.contains("tic") || content.contains("catchphrase") {
                    result.speech_patterns.push(content.to_string());
                } else {
                    result.vocabulary_notes.push(content.to_string());
                }
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn create_test_segment(source: &str) -> Segment {
        Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, source.to_string())
    }

    #[test]
    fn test_extract_ngrams_english() {
        let segments = vec![
            create_test_segment("The quick brown fox"),
            create_test_segment("The quick brown dog"),
            create_test_segment("A slow brown fox"),
        ];

        let ngrams = extract_ngrams(&segments, 2, 3);

        // "brown fox" should appear twice
        let brown_fox = ngrams.iter().find(|(phrase, _)| phrase == "brown fox");
        assert!(brown_fox.is_some());
        assert_eq!(brown_fox.unwrap().1, 2);

        // "quick brown" should appear twice
        let quick_brown = ngrams.iter().find(|(phrase, _)| phrase == "quick brown");
        assert!(quick_brown.is_some());
        assert_eq!(quick_brown.unwrap().1, 2);
    }

    #[test]
    fn test_extract_ngrams_japanese() {
        let segments = vec![
            create_test_segment("今日はいい天気ですね"),
            create_test_segment("今日は寒いですね"),
        ];

        let ngrams = extract_ngrams(&segments, 2, 4);

        // "今日は" should appear twice
        let kyou_wa = ngrams.iter().find(|(phrase, _)| phrase == "今日は");
        assert!(kyou_wa.is_some());
        assert_eq!(kyou_wa.unwrap().1, 2);
    }

    #[test]
    fn test_find_repeated_phrases() {
        let segments = vec![
            create_test_segment("Click the button to continue"),
            create_test_segment("Click the button to save"),
            create_test_segment("Click the button to cancel"),
            create_test_segment("Press enter to submit"),
        ];

        let clusters = find_repeated_phrases(&segments, 2);

        // "Click the button" should be found
        let click_button = clusters.iter().find(|c| c.phrase.contains("Click the button"));
        assert!(click_button.is_some());
        assert_eq!(click_button.unwrap().count, 3);
    }

    #[test]
    fn test_build_voice_analysis_prompt_english() {
        let segments = vec![
            create_test_segment("I'm gonna head out now."),
            create_test_segment("Yeah, that sounds good to me."),
        ];

        let prompt = build_voice_analysis_prompt(&segments);

        assert!(prompt.contains("Formality Level"));
        assert!(prompt.contains("Speech Patterns"));
        assert!(prompt.contains("I'm gonna head out now"));
        // Should not contain Japanese-specific section
        assert!(!prompt.contains("First-person pronouns used"));
    }

    #[test]
    fn test_build_voice_analysis_prompt_japanese() {
        let segments = vec![
            create_test_segment("俺はそう思わないな。"),
            create_test_segment("まあ、いいんじゃないか。"),
        ];

        let prompt = build_voice_analysis_prompt(&segments);

        assert!(prompt.contains("Formality Level"));
        assert!(prompt.contains("Japanese-Specific Markers"));
        assert!(prompt.contains("First-person pronouns"));
    }

    #[test]
    fn test_suggest_tm_entries() {
        let clusters = vec![
            PhraseCluster {
                phrase: "Click the button".to_string(),
                count: 10,
                segment_ids: vec!["1".to_string(), "2".to_string(), "3".to_string()],
            },
            PhraseCluster {
                phrase: "to".to_string(),
                count: 50,
                segment_ids: vec!["1".to_string()],
            },
        ];

        let suggestions = suggest_tm_entries(&clusters, &[]);

        // Should suggest "Click the button" but not "to" (too short)
        assert!(!suggestions.is_empty());
        assert!(suggestions.iter().any(|s| s.source == "Click the button"));
    }
}
