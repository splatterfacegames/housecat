//! Fuzzy matching algorithms for TM

use rayon::prelude::*;
use strsim::{jaro_winkler, levenshtein};
use unicode_normalization::UnicodeNormalization;

/// Result of fuzzy matching
#[derive(Debug, Clone)]
pub struct FuzzyMatch {
    /// Match score (0-100)
    pub score: u8,
    /// Index of matched item
    pub index: usize,
    /// Word-level diff (optional)
    pub diff: Option<Vec<DiffToken>>,
}

/// Diff token for word-level differences
#[derive(Debug, Clone)]
pub struct DiffToken {
    pub text: String,
    pub diff_type: DiffType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffType {
    Equal,
    Insert,
    Delete,
}

/// Fuzzy matcher configuration
#[derive(Debug, Clone)]
pub struct FuzzyConfig {
    /// Minimum score threshold (0-100)
    pub threshold: u8,
    /// Maximum number of results
    pub max_results: usize,
    /// Enable word-level diff
    pub compute_diff: bool,
    /// Weight for Levenshtein distance (0.0-1.0)
    pub levenshtein_weight: f64,
    /// Weight for Dice coefficient (0.0-1.0)
    pub dice_weight: f64,
    /// Weight for Jaro-Winkler (0.0-1.0)
    pub jaro_winkler_weight: f64,
    /// Weight for word order (0.0-1.0)
    pub word_order_weight: f64,
}

impl Default for FuzzyConfig {
    fn default() -> Self {
        Self {
            threshold: 75,
            max_results: 10,
            compute_diff: true,
            levenshtein_weight: 0.3,
            dice_weight: 0.3,
            jaro_winkler_weight: 0.2,
            word_order_weight: 0.2,
        }
    }
}

/// Fuzzy matcher
pub struct FuzzyMatcher {
    config: FuzzyConfig,
}

impl FuzzyMatcher {
    pub fn new(config: FuzzyConfig) -> Self {
        Self { config }
    }

    pub fn with_threshold(threshold: u8) -> Self {
        Self {
            config: FuzzyConfig {
                threshold,
                ..Default::default()
            },
        }
    }

    /// Find fuzzy matches for a query against a list of candidates
    pub fn find_matches(&self, query: &str, candidates: &[String]) -> Vec<FuzzyMatch> {
        let query_normalized = normalize_for_matching(query);
        
        if query_normalized.is_empty() {
            return Vec::new();
        }

        // Parallel scoring
        let mut matches: Vec<FuzzyMatch> = candidates
            .par_iter()
            .enumerate()
            .filter_map(|(idx, candidate)| {
                let candidate_normalized = normalize_for_matching(candidate);
                if candidate_normalized.is_empty() {
                    return None;
                }
                
                let score = self.calculate_score(&query_normalized, &candidate_normalized);
                
                if score >= self.config.threshold {
                    Some(FuzzyMatch {
                        score,
                        index: idx,
                        diff: if self.config.compute_diff {
                            Some(compute_word_diff(&query_normalized, &candidate_normalized))
                        } else {
                            None
                        },
                    })
                } else {
                    None
                }
            })
            .collect();

        // Sort by score descending
        matches.sort_by_key(|a| std::cmp::Reverse(a.score));
        
        // Limit results
        matches.truncate(self.config.max_results);
        
        matches
    }

    /// Calculate combined fuzzy score
    fn calculate_score(&self, query: &str, candidate: &str) -> u8 {
        // Exact match
        if query == candidate {
            return 100;
        }

        let mut total_score = 0.0;
        let mut total_weight = 0.0;

        // Levenshtein-based similarity
        if self.config.levenshtein_weight > 0.0 {
            let lev_score = levenshtein_similarity(query, candidate);
            total_score += lev_score * self.config.levenshtein_weight;
            total_weight += self.config.levenshtein_weight;
        }

        // Dice coefficient (word-based)
        if self.config.dice_weight > 0.0 {
            let dice_score = sorensen_dice_chars(query, candidate);
            total_score += dice_score * self.config.dice_weight;
            total_weight += self.config.dice_weight;
        }

        // Jaro-Winkler
        if self.config.jaro_winkler_weight > 0.0 {
            let jw_score = jaro_winkler(query, candidate);
            total_score += jw_score * self.config.jaro_winkler_weight;
            total_weight += self.config.jaro_winkler_weight;
        }

        // Word order similarity
        if self.config.word_order_weight > 0.0 {
            let word_order_score = word_order_similarity(query, candidate);
            total_score += word_order_score * self.config.word_order_weight;
            total_weight += self.config.word_order_weight;
        }

        if total_weight > 0.0 {
            ((total_score / total_weight) * 100.0) as u8
        } else {
            0
        }
    }

    /// Quick check if a candidate could potentially match (optimization)
    pub fn could_match(&self, query: &str, candidate: &str) -> bool {
        let query_len = query.chars().count();
        let candidate_len = candidate.chars().count();
        
        // If lengths are too different, unlikely to match
        let max_diff = ((100 - self.config.threshold) as f64 / 100.0 * query_len as f64) as usize;
        
        query_len.abs_diff(candidate_len) <= max_diff + 5
    }
}

/// Normalize text for fuzzy matching
pub fn normalize_for_matching(text: &str) -> String {
    text.nfc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Calculate Levenshtein-based similarity (0.0 - 1.0)
fn levenshtein_similarity(s1: &str, s2: &str) -> f64 {
    let max_len = s1.chars().count().max(s2.chars().count());
    if max_len == 0 {
        return 1.0;
    }
    
    let distance = levenshtein(s1, s2);
    1.0 - (distance as f64 / max_len as f64)
}

/// The Sørensen-Dice coefficient over character bigrams, whitespace removed.
///
/// `strsim::sorensen_dice` (0.11) counts bigrams by character but divides by
/// the strings' length in *bytes*, which is the same thing for ASCII and
/// about a third of the right answer for kana and kanji (three bytes each in
/// UTF-8). This is that function with the lengths counted in characters, so
/// English scores exactly as before.
fn sorensen_dice_chars(a: &str, b: &str) -> f64 {
    use std::collections::HashMap;
    let a: Vec<char> = a.chars().filter(|c| !c.is_whitespace()).collect();
    let b: Vec<char> = b.chars().filter(|c| !c.is_whitespace()).collect();
    if a == b {
        return 1.0;
    }
    if a.len() < 2 || b.len() < 2 {
        return 0.0;
    }
    let mut a_bigrams: HashMap<(char, char), usize> = HashMap::new();
    for pair in a.windows(2) {
        *a_bigrams.entry((pair[0], pair[1])).or_insert(0) += 1;
    }
    let mut intersection = 0_usize;
    for pair in b.windows(2) {
        if let Some(count) = a_bigrams.get_mut(&(pair[0], pair[1])) {
            if *count > 0 {
                *count -= 1;
                intersection += 1;
            }
        }
    }
    (2 * intersection) as f64 / (a.len() + b.len() - 2) as f64
}

/// Whether `c` is written without spaces between words: kana, Han, CJK
/// punctuation and fullwidth forms. Each such character is a token of its
/// own when comparing word order, since splitting on whitespace would make a
/// whole Japanese or Chinese sentence one "word", and any one-character
/// difference would then score zero.
fn is_unspaced_script(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x303F   // CJK symbols and punctuation
        | 0x3040..=0x309F // Hiragana
        | 0x30A0..=0x30FF // Katakana
        | 0x31F0..=0x31FF // Katakana phonetic extensions
        | 0x3400..=0x4DBF // CJK unified ideographs extension A
        | 0x4E00..=0x9FFF // CJK unified ideographs
        | 0xF900..=0xFAFF // CJK compatibility ideographs
        | 0xFF00..=0xFFEF // Halfwidth and fullwidth forms
        | 0x20000..=0x2FFFF)
}

/// The tokens word order is compared on: whitespace-separated words, with
/// every character of an unspaced script as a token of its own. Text with no
/// such character gives exactly `split_whitespace`.
fn order_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start: Option<usize> = None;
    for (index, c) in text.char_indices() {
        if c.is_whitespace() || is_unspaced_script(c) {
            if let Some(begin) = start.take() {
                tokens.push(&text[begin..index]);
            }
            if is_unspaced_script(c) {
                tokens.push(&text[index..index + c.len_utf8()]);
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start {
        tokens.push(&text[begin..]);
    }
    tokens
}

/// Calculate word order similarity (0.0 - 1.0)
fn word_order_similarity(s1: &str, s2: &str) -> f64 {
    let words1: Vec<&str> = order_tokens(s1);
    let words2: Vec<&str> = order_tokens(s2);
    
    if words1.is_empty() || words2.is_empty() {
        return if words1.is_empty() && words2.is_empty() { 1.0 } else { 0.0 };
    }

    // Find common words and their positions
    let mut common_count = 0;
    let mut order_matches = 0;
    
    for (i, w1) in words1.iter().enumerate() {
        if let Some(j) = words2.iter().position(|w2| w1 == w2) {
            common_count += 1;
            // Check if relative order is preserved
            if (i as i32 - j as i32).abs() <= 2 {
                order_matches += 1;
            }
        }
    }

    if common_count == 0 {
        return 0.0;
    }

    // Combine word overlap and order preservation
    let overlap = common_count as f64 / words1.len().max(words2.len()) as f64;
    let order_score = order_matches as f64 / common_count as f64;
    
    (overlap + order_score) / 2.0
}

/// Compute word-level diff between two strings
pub fn compute_word_diff(source: &str, target: &str) -> Vec<DiffToken> {
    let source_words: Vec<&str> = source.split_whitespace().collect();
    let target_words: Vec<&str> = target.split_whitespace().collect();
    
    // LCS-based diff
    let lcs = longest_common_subsequence(&source_words, &target_words);
    
    let mut result = Vec::new();
    let mut source_idx = 0;
    let mut target_idx = 0;
    let mut lcs_idx = 0;
    
    while source_idx < source_words.len() || target_idx < target_words.len() {
        if lcs_idx < lcs.len() {
            // Add deletions (words in source but not in LCS)
            while source_idx < source_words.len() && source_words[source_idx] != lcs[lcs_idx] {
                result.push(DiffToken {
                    text: source_words[source_idx].to_string(),
                    diff_type: DiffType::Delete,
                });
                source_idx += 1;
            }
            
            // Add insertions (words in target but not in LCS)
            while target_idx < target_words.len() && target_words[target_idx] != lcs[lcs_idx] {
                result.push(DiffToken {
                    text: target_words[target_idx].to_string(),
                    diff_type: DiffType::Insert,
                });
                target_idx += 1;
            }
            
            // Add equal word
            if source_idx < source_words.len() && target_idx < target_words.len() {
                result.push(DiffToken {
                    text: source_words[source_idx].to_string(),
                    diff_type: DiffType::Equal,
                });
                source_idx += 1;
                target_idx += 1;
                lcs_idx += 1;
            }
        } else {
            // Add remaining deletions
            while source_idx < source_words.len() {
                result.push(DiffToken {
                    text: source_words[source_idx].to_string(),
                    diff_type: DiffType::Delete,
                });
                source_idx += 1;
            }
            
            // Add remaining insertions
            while target_idx < target_words.len() {
                result.push(DiffToken {
                    text: target_words[target_idx].to_string(),
                    diff_type: DiffType::Insert,
                });
                target_idx += 1;
            }
        }
    }
    
    result
}

/// Find longest common subsequence of words
fn longest_common_subsequence<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<&'a str> {
    let m = a.len();
    let n = b.len();
    
    if m == 0 || n == 0 {
        return Vec::new();
    }
    
    // DP table
    let mut dp = vec![vec![0; n + 1]; m + 1];
    
    for i in 1..=m {
        for j in 1..=n {
            if a[i - 1] == b[j - 1] {
                dp[i][j] = dp[i - 1][j - 1] + 1;
            } else {
                dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
            }
        }
    }
    
    // Backtrack to find LCS
    let mut result = Vec::new();
    let mut i = m;
    let mut j = n;
    
    while i > 0 && j > 0 {
        if a[i - 1] == b[j - 1] {
            result.push(a[i - 1]);
            i -= 1;
            j -= 1;
        } else if dp[i - 1][j] > dp[i][j - 1] {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    
    result.reverse();
    result
}

/// Generate HTML diff representation
pub fn diff_to_html(diff: &[DiffToken]) -> String {
    let mut html = String::new();
    
    for token in diff {
        match token.diff_type {
            DiffType::Equal => {
                html.push_str(&token.text);
                html.push(' ');
            }
            DiffType::Insert => {
                html.push_str("<ins>");
                html.push_str(&token.text);
                html.push_str("</ins> ");
            }
            DiffType::Delete => {
                html.push_str("<del>");
                html.push_str(&token.text);
                html.push_str("</del> ");
            }
        }
    }
    
    html.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exact_match() {
        let matcher = FuzzyMatcher::with_threshold(75);
        let candidates = vec!["Hello World".to_string()];
        
        let matches = matcher.find_matches("Hello World", &candidates);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].score, 100);
    }

    #[test]
    fn test_fuzzy_match() {
        let matcher = FuzzyMatcher::with_threshold(50);
        let candidates = vec![
            "Hello World".to_string(),
            "Hello Everyone".to_string(),
            "Goodbye World".to_string(),
        ];
        
        let matches = matcher.find_matches("Hello World", &candidates);
        assert!(!matches.is_empty());
        assert_eq!(matches[0].score, 100); // Exact match first
    }

    #[test]
    fn test_no_match_below_threshold() {
        let matcher = FuzzyMatcher::with_threshold(90);
        let candidates = vec!["Something completely different".to_string()];
        
        let matches = matcher.find_matches("Hello World", &candidates);
        assert!(matches.is_empty());
    }

    #[test]
    fn word_order_tokens_are_words_or_unspaced_characters() {
        assert_eq!(order_tokens("the  quick fox"), vec!["the", "quick", "fox"]);
        assert_eq!(order_tokens("ありがとう。"), vec!["あ", "り", "が", "と", "う", "。"]);
        assert_eq!(order_tokens("Halcyon号は出航"), vec!["Halcyon", "号", "は", "出", "航"]);
        assert_eq!(order_tokens(""), Vec::<&str>::new());
    }

    /// A Japanese line one inflection away from a stored one is a fuzzy
    /// match. Splitting on whitespace made each sentence one word, so the
    /// word-order part scored zero and pulled the match under the threshold.
    #[test]
    fn a_close_japanese_line_is_a_fuzzy_match() {
        let matcher = FuzzyMatcher::new(FuzzyConfig::default());
        let (a, b) = ("ありがとうございます。", "ありがとうございました。");
        let score = matcher.calculate_score(a, b);
        assert!((80..100).contains(&score), "score {score}");
        // An unrelated line still is not.
        let unrelated = matcher.calculate_score("ありがとうございます。", "ブリッジは静かだった。");
        assert!(unrelated < 75, "score {unrelated}");
        // English is scored exactly as before, by both parts that changed.
        for (x, y) in [("The bridge was quiet.", "The bridge is quiet."), ("night", "nacht"), ("a", "ab")] {
            assert_eq!(sorensen_dice_chars(x, y), strsim::sorensen_dice(x, y), "{x} / {y}");
        }
        assert_eq!(order_tokens("The bridge was quiet."), "The bridge was quiet.".split_whitespace().collect::<Vec<_>>());
    }

    #[test]
    fn test_word_diff() {
        let diff = compute_word_diff("Hello World", "Hello Everyone");
        assert!(diff.iter().any(|t| t.diff_type == DiffType::Delete && t.text == "World"));
        assert!(diff.iter().any(|t| t.diff_type == DiffType::Insert && t.text == "Everyone"));
    }

    #[test]
    fn test_levenshtein_similarity() {
        assert!((levenshtein_similarity("hello", "hello") - 1.0).abs() < 0.001);
        assert!(levenshtein_similarity("hello", "hallo") > 0.7);
        assert!(levenshtein_similarity("hello", "world") < 0.5);
    }

    #[test]
    fn test_diff_to_html() {
        let diff = vec![
            DiffToken { text: "Hello".to_string(), diff_type: DiffType::Equal },
            DiffToken { text: "World".to_string(), diff_type: DiffType::Delete },
            DiffToken { text: "Everyone".to_string(), diff_type: DiffType::Insert },
        ];
        
        let html = diff_to_html(&diff);
        assert!(html.contains("Hello"));
        assert!(html.contains("<del>World</del>"));
        assert!(html.contains("<ins>Everyone</ins>"));
    }
}
