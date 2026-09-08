//! Text segmentation for splitting documents into translation units
use regex::Regex;

use unicode_segmentation::UnicodeSegmentation;

/// Segmentation rules configuration
#[derive(Debug, Clone)]
pub struct SegmentationConfig {
    /// Language code for language-specific rules
    pub language: String,
    /// Segment at sentence boundaries
    pub segment_at_sentences: bool,
    /// Custom abbreviations that should not end sentences
    pub abbreviations: Vec<String>,
    /// Advisory minimum size; the legacy API never drops source text to meet it.
    pub min_segment_length: usize,
    /// Advisory maximum size; the legacy API never chops text arbitrarily to meet it.
    pub max_segment_length: usize,
}

impl Default for SegmentationConfig {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            segment_at_sentences: true,
            abbreviations: default_abbreviations(),
            min_segment_length: 1,
            max_segment_length: 10000,
        }
    }
}

/// Text segmenter
pub struct Segmenter {
    config: SegmentationConfig,
    abbreviation_pattern: Option<Regex>,
}

impl Segmenter {
    pub fn new(config: SegmentationConfig) -> Self {
        let abbreviation_pattern = if !config.abbreviations.is_empty() {
            let pattern = config
                .abbreviations
                .iter()
                .map(|a| regex::escape(a))
                .collect::<Vec<_>>()
                .join("|");
            // The abbreviation must be a whole word, otherwise "a test." matches "St".
            Regex::new(&format!(
                r"(?i)(?:^|[\s\p{{Ps}}\p{{Pi}}\x22'])(?:{pattern})\.\s*$"
            ))
            .ok()
        } else {
            None
        };

        Self {
            config,
            abbreviation_pattern,
        }
    }

    /// Segment text into translation units.
    ///
    /// Boundary whitespace is trimmed for compatibility. Every non-whitespace
    /// Unicode scalar survives in source order; size preferences are advisory.
    pub fn segment(&self, text: &str) -> Vec<String> {
        if !self.config.segment_at_sentences {
            return vec![text.to_string()];
        }

        paragraph_separator()
            .split(text)
            .filter(|paragraph| !paragraph.trim().is_empty())
            .flat_map(|paragraph| self.segment_paragraph(paragraph))
            .collect()
    }

    fn segment_paragraph(&self, text: &str) -> Vec<String> {
        let mut segments = Vec::new();
        let mut current = String::new();
        let chars: Vec<char> = text.chars().collect();
        let mut index = 0;
        while index < chars.len() {
            let character = chars[index];
            current.push(character);
            if is_terminal(character) {
                let mut has_cjk_terminal = is_cjk_terminal(character);
                let mut cluster = String::from(character);
                loop {
                    while index + 1 < chars.len() && is_terminal(chars[index + 1]) {
                        index += 1;
                        let next = chars[index];
                        has_cjk_terminal |= is_cjk_terminal(next);
                        cluster.push(next);
                        current.push(next);
                    }
                    while index + 1 < chars.len() && is_closer(chars[index + 1]) {
                        index += 1;
                        current.push(chars[index]);
                    }
                    if !matches!(chars.get(index + 1), Some(next) if is_terminal(*next)) {
                        break;
                    }
                }
                let following = chars.get(index + 1).copied();
                let ascii_boundary = following.is_none()
                    || following.map(char::is_whitespace).unwrap_or(false)
                    || (is_cjk_language(&self.config.language)
                        && following.map(is_cjk_sentence_start).unwrap_or(false));
                let abbreviated = cluster == "."
                    && !has_cjk_terminal
                    && self
                        .abbreviation_pattern
                        .as_ref()
                        .map(|pattern| pattern.is_match(&current.trim_end_matches(is_closer)))
                        .unwrap_or(false);
                if (has_cjk_terminal || ascii_boundary) && !abbreviated {
                    push_trimmed(&mut segments, &mut current);
                    while index + 1 < chars.len() && chars[index + 1].is_whitespace() {
                        index += 1;
                    }
                }
            }
            index += 1;
        }
        push_trimmed(&mut segments, &mut current);
        segments
    }
}

fn paragraph_separator() -> Regex {
    Regex::new(r"\r?\n[\t ]*\r?\n").expect("literal paragraph separator regex is valid")
}

fn push_trimmed(segments: &mut Vec<String>, current: &mut String) {
    let segment = current.trim().to_string();
    if !segment.is_empty() {
        segments.push(segment);
    }
    current.clear();
}

fn is_terminal(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | '．')
}
fn is_cjk_terminal(c: char) -> bool {
    matches!(c, '。' | '！' | '？' | '．')
}
fn is_closer(c: char) -> bool {
    matches!(
        c,
        '"' | '\''
            | '”'
            | '’'
            | '»'
            | ')'
            | ']'
            | '}'
            | '）'
            | '］'
            | '｝'
            | '」'
            | '』'
            | '】'
            | '》'
            | '〉'
            | '〕'
    )
}
fn is_cjk_sentence_start(c: char) -> bool {
    is_cjk_char(c) || matches!(c, '「' | '『' | '【' | '〔' | '（' | '［' | '｛')
}
fn is_cjk_language(language: &str) -> bool {
    matches!(
        language
            .split('-')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "ja" | "zh" | "ko"
    )
}

/// Check if character is CJK
fn is_cjk_char(c: char) -> bool {
    matches!(c,
        '\u{4E00}'..='\u{9FFF}' |  // CJK Unified Ideographs
        '\u{3400}'..='\u{4DBF}' |  // CJK Unified Ideographs Extension A
        '\u{3040}'..='\u{309F}' |  // Hiragana
        '\u{30A0}'..='\u{30FF}' |  // Katakana
        '\u{AC00}'..='\u{D7AF}'    // Hangul Syllables
    )
}

/// Default abbreviations for English
fn default_abbreviations() -> Vec<String> {
    vec![
        // Titles
        "Mr", "Mrs", "Ms", "Dr", "Prof", "Sr", "Jr", // Common abbreviations
        "etc", "vs", "e.g", "i.e", "cf", "al", "et", // Months
        "Jan", "Feb", "Mar", "Apr", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        // Others
        "Inc", "Ltd", "Corp", "Co", "No", "Vol", "pp", "ed", "eds", "Fig", "fig", "Eq", "eq", "Ch",
        "ch", "Sec", "sec", "St", "Ave", "Blvd", "Rd",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect()
}

/// Count words in text
pub fn word_count(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }

    // Check for CJK
    let has_cjk = text.chars().any(is_cjk_char);

    if has_cjk {
        // For CJK, count non-whitespace, non-punctuation characters
        text.chars()
            .filter(|c| {
                !c.is_whitespace()
                    && !c.is_ascii_punctuation()
                    && !matches!(
                        c,
                        '。' | '、' | '！' | '？' | '：' | '；' | '「' | '」' | '『' | '』'
                    )
            })
            .count()
    } else {
        // For other languages, split by whitespace
        text.unicode_words().count()
    }
}

/// Count characters (excluding spaces)
pub fn char_count(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn segment(language: &str, text: &str) -> Vec<String> {
        Segmenter::new(SegmentationConfig {
            language: language.into(),
            ..Default::default()
        })
        .segment(text)
    }

    fn non_whitespace(text: &str) -> String {
        text.chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    }

    #[test]
    fn competitive_bilingual_corpus_matches_independent_expectations() {
        let corpus: Value = serde_json::from_str(include_str!(
            "../../../../tests/acceptance/competitive/segmentation/corpus.json"
        ))
        .unwrap();
        for case in corpus["cases"].as_array().unwrap() {
            for side in ["source", "target"] {
                let fixture = &case[side];
                let expected = fixture["expected"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_str().unwrap().to_string())
                    .collect::<Vec<_>>();
                assert_eq!(
                    segment(
                        fixture["locale"].as_str().unwrap(),
                        fixture["text"].as_str().unwrap()
                    ),
                    expected,
                    "{} {side}",
                    case["id"].as_str().unwrap()
                );
            }
        }
    }

    #[test]
    fn retains_quotes_brackets_clusters_and_sparse_cjk_boundaries() {
        assert_eq!(
            segment("en", "\"Ready?!\" [Yes.] (Done.)"),
            ["\"Ready?!\"", "[Yes.]", "(Done.)"]
        );
        assert_eq!(
            segment("ja", "「準備はいい？」「はい！」【終わり。】"),
            ["「準備はいい？」", "「はい！」", "【終わり。】"]
        );
        assert_eq!(
            segment("ja", "Latin introduction. 次です。"),
            ["Latin introduction.", "次です。"]
        );
    }

    #[test]
    fn reviewer_quote_and_bracket_boundary_regressions() {
        assert_eq!(segment("ja", "〔終わり。〕次。"), ["〔終わり。〕", "次。"]);
        assert_eq!(segment("ja", "「本当？」。次。"), ["「本当？」。", "次。"]);
        assert_eq!(
            segment("en", "“Dr. Smith left.” Next."),
            ["“Dr. Smith left.”", "Next."]
        );
        assert_eq!(
            segment("ja", "「Ready?」「Yes!」"),
            ["「Ready?」", "「Yes!」"]
        );
        for (opening, closing) in [('‘', '’'), ('「', '」'), ('（', '）'), ('〔', '〕')] {
            let quoted = format!("{opening}Dr. Smith left.{closing}");
            assert_eq!(
                segment("en", &format!("{quoted} Next.")),
                [quoted, "Next.".to_string()],
            );
        }
    }

    #[test]
    fn preserves_decimals_configured_abbreviations_crlf_and_advisory_sizes() {
        assert_eq!(
            segment("en", "Version 3.14 is stable. Price is 2.50."),
            ["Version 3.14 is stable.", "Price is 2.50."]
        );
        let configured = Segmenter::new(SegmentationConfig {
            abbreviations: vec!["Acme".into()],
            ..Default::default()
        });
        assert_eq!(
            configured.segment("Acme. ships today. Next."),
            ["Acme. ships today.", "Next."]
        );
        assert_eq!(
            segment("en", "One.\r\n\r\nTwo.\n\nThree."),
            ["One.", "Two.", "Three."]
        );
        let constrained = Segmenter::new(SegmentationConfig {
            min_segment_length: 20,
            max_segment_length: 3,
            ..Default::default()
        });
        assert_eq!(
            constrained.segment("Tiny. This unit is deliberately long."),
            ["Tiny.", "This unit is deliberately long."]
        );
    }

    #[test]
    fn disabled_empty_and_unicode_inputs_are_safe() {
        assert!(segment("en", "\r\n \t").is_empty());
        let disabled = Segmenter::new(SegmentationConfig {
            segment_at_sentences: false,
            ..Default::default()
        });
        assert_eq!(
            disabled.segment("  One.\r\n\r\nTwo.  "),
            ["  One.\r\n\r\nTwo.  "]
        );
        assert_eq!(
            segment("en", "😀. e\u{301} is composed."),
            ["😀.", "e\u{301} is composed."]
        );
    }

    #[test]
    fn conserves_non_whitespace_scalars_over_a_deterministic_corpus() {
        let atoms = [
            "Alpha.",
            "3.14",
            "「日本語。」",
            "😀!",
            "e\u{301}?",
            "<ph id=\"1\"/>",
        ];
        for number in 0..64 {
            let mut input = String::new();
            for offset in 0..8 {
                if offset > 0 {
                    input.push_str(if (number + offset) % 3 == 0 {
                        "\r\n\r\n"
                    } else {
                        " "
                    });
                }
                input.push_str(atoms[(number + offset) % atoms.len()]);
            }
            assert_eq!(
                non_whitespace(
                    &segment(if number % 2 == 0 { "en" } else { "ja" }, &input).join("")
                ),
                non_whitespace(&input),
                "generated input {number}: {input:?}"
            );
        }
    }

    #[test]
    fn test_basic_segmentation() {
        let segmenter = Segmenter::new(SegmentationConfig::default());
        let text = "Hello world. This is a test. Another sentence.";
        let segments = segmenter.segment(text);

        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0], "Hello world.");
        assert_eq!(segments[1], "This is a test.");
        assert_eq!(segments[2], "Another sentence.");
    }

    #[test]
    fn test_abbreviation_handling() {
        let segmenter = Segmenter::new(SegmentationConfig::default());
        let text = "Dr. Smith went home. He was tired.";
        let segments = segmenter.segment(text);

        assert_eq!(segments.len(), 2);
        assert!(segments[0].starts_with("Dr."));
    }

    #[test]
    fn test_cjk_segmentation() {
        let segmenter = Segmenter::new(SegmentationConfig::default());
        let text = "これは日本語です。もう一つの文章。";
        let segments = segmenter.segment(text);

        assert_eq!(segments.len(), 2);
    }

    #[test]
    fn test_word_count_english() {
        assert_eq!(word_count("Hello world"), 2);
        assert_eq!(word_count("The quick brown fox"), 4);
        assert_eq!(word_count(""), 0);
    }

    #[test]
    fn test_word_count_cjk() {
        // CJK counts characters
        assert_eq!(word_count("こんにちは"), 5);
        assert_eq!(word_count("你好世界"), 4);
    }

    #[test]
    fn test_char_count() {
        assert_eq!(char_count("Hello world"), 10); // Excludes space
        assert_eq!(char_count("こんにちは"), 5);
    }
}
