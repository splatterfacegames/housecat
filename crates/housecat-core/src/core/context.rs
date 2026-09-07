//! Context matching for 101%/102% matches

use crate::models::{TranslationUnit, TmMatch, TmMatchType};
use super::fuzzy::normalize_for_matching;

/// Context matcher for 101% and 102% matches
pub struct ContextMatcher {
    /// Whether to use normalized text for context comparison
    pub normalize: bool,
}

impl Default for ContextMatcher {
    fn default() -> Self {
        Self { normalize: true }
    }
}

impl ContextMatcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Check for 102% match (both preceding and following context match)
    pub fn check_102_match(
        &self,
        tu: &TranslationUnit,
        source: &str,
        context_prev: Option<&str>,
        context_next: Option<&str>,
    ) -> bool {
        // Must have exact source match
        if !self.sources_match(&tu.source, source) {
            return false;
        }

        // Must have both context segments
        let (Some(prev), Some(next)) = (context_prev, context_next) else {
            return false;
        };

        let (Some(tu_prev), Some(tu_next)) = (&tu.context_prev, &tu.context_next) else {
            return false;
        };

        // Both contexts must match
        self.contexts_match(tu_prev, prev) && self.contexts_match(tu_next, next)
    }

    /// Check for 101% match (preceding context matches)
    pub fn check_101_match(
        &self,
        tu: &TranslationUnit,
        source: &str,
        context_prev: Option<&str>,
    ) -> bool {
        // Must have exact source match
        if !self.sources_match(&tu.source, source) {
            return false;
        }

        // Must have preceding context
        let Some(prev) = context_prev else {
            return false;
        };

        let Some(tu_prev) = &tu.context_prev else {
            return false;
        };

        // Preceding context must match
        self.contexts_match(tu_prev, prev)
    }

    /// Compare source texts
    fn sources_match(&self, tu_source: &str, query_source: &str) -> bool {
        if self.normalize {
            normalize_for_matching(tu_source) == normalize_for_matching(query_source)
        } else {
            tu_source == query_source
        }
    }

    /// Compare context texts
    fn contexts_match(&self, tu_context: &str, query_context: &str) -> bool {
        if self.normalize {
            normalize_for_matching(tu_context) == normalize_for_matching(query_context)
        } else {
            tu_context == query_context
        }
    }

    /// Find context matches from a list of TUs
    pub fn find_context_matches(
        &self,
        tus: &[TranslationUnit],
        source: &str,
        context_prev: Option<&str>,
        context_next: Option<&str>,
        from_project_tm: bool,
    ) -> Vec<TmMatch> {
        let mut matches = Vec::new();

        for tu in tus {
            // Check 102% first
            if self.check_102_match(tu, source, context_prev, context_next) {
                matches.push(TmMatch {
                    tu: tu.clone(),
                    score: 102,
                    match_type: TmMatchType::ContextDouble,
                    differences: None,
                    from_project_tm,
                    original_score: None,
                    penalty_applied: None,
                    tm_source: None,
                });
                continue;
            }

            // Check 101%
            if self.check_101_match(tu, source, context_prev) {
                matches.push(TmMatch {
                    tu: tu.clone(),
                    score: 101,
                    match_type: TmMatchType::ContextSingle,
                    differences: None,
                    from_project_tm,
                    original_score: None,
                    penalty_applied: None,
                    tm_source: None,
                });
            }
        }

        // Sort by score descending
        matches.sort_by_key(|a| std::cmp::Reverse(a.score));
        matches
    }
}

/// Context hash calculator for fast 101% lookup
pub struct ContextHasher;

impl ContextHasher {
    /// Calculate hash for context matching
    pub fn hash(text: &str) -> u64 {
        use xxhash_rust::xxh3::xxh3_64;
        let normalized = normalize_for_matching(text);
        xxh3_64(normalized.as_bytes())
    }

    /// Calculate combined hash for 102% matching (source + prev + next)
    pub fn hash_with_double_context(source: &str, prev: &str, next: &str) -> u64 {
        use xxhash_rust::xxh3::xxh3_64;
        let combined = format!(
            "{}|{}|{}",
            normalize_for_matching(source),
            normalize_for_matching(prev),
            normalize_for_matching(next)
        );
        xxh3_64(combined.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LanguageCode;
    use uuid::Uuid;

    fn make_tu(source: &str, target: &str, prev: Option<&str>, next: Option<&str>) -> TranslationUnit {
        let mut tu = TranslationUnit::new(
            Uuid::new_v4(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            source.to_string(),
            target.to_string(),
        );
        tu.context_prev = prev.map(|s| s.to_string());
        tu.context_next = next.map(|s| s.to_string());
        tu
    }

    #[test]
    fn test_102_match() {
        let matcher = ContextMatcher::new();
        let tu = make_tu("Hello", "こんにちは", Some("Previous"), Some("Next"));
        
        assert!(matcher.check_102_match(&tu, "Hello", Some("Previous"), Some("Next")));
        assert!(!matcher.check_102_match(&tu, "Hello", Some("Previous"), None));
        assert!(!matcher.check_102_match(&tu, "Hello", Some("Different"), Some("Next")));
    }

    #[test]
    fn test_101_match() {
        let matcher = ContextMatcher::new();
        let tu = make_tu("Hello", "こんにちは", Some("Previous"), Some("Next"));
        
        assert!(matcher.check_101_match(&tu, "Hello", Some("Previous")));
        assert!(!matcher.check_101_match(&tu, "Hello", Some("Different")));
        assert!(!matcher.check_101_match(&tu, "Hello", None));
    }

    #[test]
    fn test_normalized_context_match() {
        let matcher = ContextMatcher::new();
        let tu = make_tu("Hello", "こんにちは", Some("Previous  sentence"), None);
        
        // Should match even with different whitespace
        assert!(matcher.check_101_match(&tu, "Hello", Some("previous sentence")));
    }

    #[test]
    fn test_context_hasher() {
        let hash1 = ContextHasher::hash("Hello World");
        let hash2 = ContextHasher::hash("hello  world");
        assert_eq!(hash1, hash2); // Should be same after normalization
        
        let hash3 = ContextHasher::hash("Different");
        assert_ne!(hash1, hash3);
    }
}
