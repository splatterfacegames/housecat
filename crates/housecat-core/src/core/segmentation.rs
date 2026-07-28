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
    /// Minimum segment length (characters)
    pub min_segment_length: usize,
    /// Maximum segment length (characters)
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
    sentence_end_pattern: Regex,
    abbreviation_pattern: Option<Regex>,
}

impl Segmenter {
    pub fn new(config: SegmentationConfig) -> Self {
        let sentence_end_pattern = Regex::new(r"[.!?。！？]+\s*").unwrap();
        
        let abbreviation_pattern = if !config.abbreviations.is_empty() {
            let pattern = config.abbreviations
                .iter()
                .map(|a| regex::escape(a))
                .collect::<Vec<_>>()
                .join("|");
            // \b keeps abbreviations from matching word suffixes
            // (e.g. "test." must not match the abbreviation "St.")
            Regex::new(&format!(r"(?i)\b(?:{})\.\s*$", pattern)).ok()
        } else {
            None
        };

        Self {
            config,
            sentence_end_pattern,
            abbreviation_pattern,
        }
    }

    /// Segment text into translation units
    pub fn segment(&self, text: &str) -> Vec<String> {
        if !self.config.segment_at_sentences {
            return vec![text.to_string()];
        }

        let mut segments = Vec::new();
        let _current_segment = String::new();
        
        // First, split by paragraph (double newlines)
        let paragraphs: Vec<&str> = text.split("\n\n").collect();
        
        for paragraph in paragraphs {
            if paragraph.trim().is_empty() {
                continue;
            }

            // Check if this is a CJK text (different segmentation rules)
            if self.is_cjk_text(paragraph) {
                segments.extend(self.segment_cjk(paragraph));
            } else {
                segments.extend(self.segment_western(paragraph));
            }
        }

        // Filter by length constraints
        segments
            .into_iter()
            .filter(|s| {
                let len = s.chars().count();
                len >= self.config.min_segment_length && len <= self.config.max_segment_length
            })
            .collect()
    }

    /// Segment Western text (sentence-based)
    fn segment_western(&self, text: &str) -> Vec<String> {
        let mut segments = Vec::new();
        let mut current = String::new();
        let mut chars = text.chars().peekable();
        
        while let Some(c) = chars.next() {
            current.push(c);
            
            // Check for sentence-ending punctuation
            if matches!(c, '.' | '!' | '?') {
                // Look ahead for whitespace or end
                let next = chars.peek();
                let is_end = next.is_none() || next.map(|c| c.is_whitespace()).unwrap_or(false);
                
                if is_end {
                    // Check if this is an abbreviation
                    let is_abbrev = self.abbreviation_pattern
                        .as_ref()
                        .map(|re| re.is_match(&current))
                        .unwrap_or(false);
                    
                    if !is_abbrev {
                        // This is a sentence boundary
                        let segment = current.trim().to_string();
                        if !segment.is_empty() {
                            segments.push(segment);
                        }
                        current.clear();
                        
                        // Skip whitespace
                        while chars.peek().map(|c| c.is_whitespace()).unwrap_or(false) {
                            chars.next();
                        }
                    }
                }
            }
        }
        
        // Add remaining text
        let segment = current.trim().to_string();
        if !segment.is_empty() {
            segments.push(segment);
        }
        
        segments
    }

    /// Segment CJK text
    fn segment_cjk(&self, text: &str) -> Vec<String> {
        let mut segments = Vec::new();
        let mut current = String::new();
        
        for c in text.chars() {
            current.push(c);
            
            // CJK sentence-ending punctuation
            if matches!(c, '。' | '！' | '？' | '．') {
                let segment = current.trim().to_string();
                if !segment.is_empty() {
                    segments.push(segment);
                }
                current.clear();
            }
        }
        
        // Add remaining text
        let segment = current.trim().to_string();
        if !segment.is_empty() {
            segments.push(segment);
        }
        
        segments
    }

    /// Check if text is primarily CJK
    fn is_cjk_text(&self, text: &str) -> bool {
        let cjk_count = text.chars().filter(|c| is_cjk_char(*c)).count();
        let total = text.chars().count();
        
        if total == 0 {
            return false;
        }
        
        // If more than 30% CJK characters, treat as CJK text
        (cjk_count as f64 / total as f64) > 0.3
    }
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
        "Mr", "Mrs", "Ms", "Dr", "Prof", "Sr", "Jr",
        // Common abbreviations
        "etc", "vs", "e.g", "i.e", "cf", "al", "et",
        // Months
        "Jan", "Feb", "Mar", "Apr", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        // Others
        "Inc", "Ltd", "Corp", "Co", "No", "Vol", "pp", "ed", "eds",
        "Fig", "fig", "Eq", "eq", "Ch", "ch", "Sec", "sec",
        "St", "Ave", "Blvd", "Rd",
    ].into_iter().map(|s| s.to_string()).collect()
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
                    && !matches!(c, '。' | '、' | '！' | '？' | '：' | '；' | '「' | '」' | '『' | '』')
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
