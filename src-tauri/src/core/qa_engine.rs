//! QA (Quality Assurance) Engine

use std::collections::HashMap;
use regex::Regex;
use uuid::Uuid;

use crate::models::{
    BatchQaResult, QaCategory, QaIssue, QaProfile, QaResult, QaRule, QaSeverity, Segment, TextSpan,
};

/// QA Engine for running quality checks
pub struct QaEngine {
    profile: QaProfile,
    number_pattern: Regex,
    placeholder_pattern: Regex,
    tag_pattern: Regex,
}

impl QaEngine {
    pub fn new(profile: QaProfile) -> Self {
        Self {
            profile,
            number_pattern: Regex::new(r"\d+(?:[.,]\d+)?").unwrap(),
            placeholder_pattern: Regex::new(r"\{[^}]+\}|%[sd@]|%\d+\$[sd@]|\$\{[^}]+\}").unwrap(),
            tag_pattern: Regex::new(r"<[^>]+>").unwrap(),
        }
    }

    /// Run QA checks on a segment
    pub fn check_segment(&self, segment: &Segment) -> QaResult {
        let mut issues = Vec::new();

        for rule in &self.profile.rules {
            if !rule.enabled {
                continue;
            }

            if let Some(issue) = self.check_rule(rule, segment) {
                issues.push(issue);
            }
        }

        QaResult::with_issues(segment.id, issues)
    }

    /// Run QA checks on multiple segments
    pub fn check_batch(&self, segments: &[Segment]) -> BatchQaResult {
        let mut batch = BatchQaResult::new();

        for segment in segments {
            let result = self.check_segment(segment);
            batch.add(result);
        }

        batch
    }

    /// Check a single rule
    fn check_rule(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        match rule.id.as_str() {
            "empty_target" => self.check_empty_target(rule, segment),
            "untranslated" => self.check_untranslated(rule, segment),
            "leading_trailing_spaces" => self.check_leading_trailing_spaces(rule, segment),
            "double_spaces" => self.check_double_spaces(rule, segment),
            "ending_punctuation" => self.check_ending_punctuation(rule, segment),
            "bracket_balance" => self.check_bracket_balance(rule, segment),
            "missing_tags" => self.check_missing_tags(rule, segment),
            "extra_tags" => self.check_extra_tags(rule, segment),
            "placeholder_mismatch" => self.check_placeholder_mismatch(rule, segment),
            "number_mismatch" => self.check_number_mismatch(rule, segment),
            "max_length" => self.check_max_length(rule, segment),
            "inconsistent_translation" => None, // Requires batch context
            "missing_terminology" => None, // Requires glossary context
            "forbidden_terminology" => None, // Requires glossary context
            _ => None,
        }
    }

    // =========================================================
    // Individual checks
    // =========================================================

    fn check_empty_target(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        if segment.target.trim().is_empty() && !segment.source.trim().is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Translation is empty".to_string(),
                source_span: None,
                target_span: None,
                suggestion: None,
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_untranslated(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        if !segment.target.is_empty() && segment.source.trim() == segment.target.trim() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Target is identical to source (untranslated)".to_string(),
                source_span: None,
                target_span: None,
                suggestion: None,
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_leading_trailing_spaces(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_leading = segment.source.len() - segment.source.trim_start().len();
        let source_trailing = segment.source.len() - segment.source.trim_end().len();
        let target_leading = segment.target.len() - segment.target.trim_start().len();
        let target_trailing = segment.target.len() - segment.target.trim_end().len();

        if source_leading != target_leading || source_trailing != target_trailing {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Leading/trailing space mismatch".to_string(),
                source_span: None,
                target_span: None,
                suggestion: Some("Match source spacing".to_string()),
                auto_fixable: true,
            })
        } else {
            None
        }
    }

    fn check_double_spaces(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        if segment.target.contains("  ") && !segment.source.contains("  ") {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Double space found in translation".to_string(),
                source_span: None,
                target_span: segment.target.find("  ").map(|i| TextSpan {
                    start: i,
                    end: i + 2,
                }),
                suggestion: Some("Replace with single space".to_string()),
                auto_fixable: true,
            })
        } else {
            None
        }
    }

    fn check_ending_punctuation(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_end = segment.source.trim().chars().last();
        let target_end = segment.target.trim().chars().last();

        let is_sentence_end = |c: char| matches!(c, '.' | '!' | '?' | '。' | '！' | '？');
        let is_colon = |c: char| matches!(c, ':' | '：');

        match (source_end, target_end) {
            (Some(s), Some(t)) => {
                // Check if punctuation type matches
                let source_is_end = is_sentence_end(s);
                let target_is_end = is_sentence_end(t);
                let source_is_colon = is_colon(s);
                let target_is_colon = is_colon(t);

                if (source_is_end && !target_is_end) || (!source_is_end && target_is_end) ||
                   (source_is_colon && !target_is_colon) || (!source_is_colon && target_is_colon) {
                    Some(QaIssue {
                        rule_id: rule.id.clone(),
                        rule_name: rule.name.clone(),
                        category: rule.category,
                        severity: rule.severity,
                        message: format!("Ending punctuation mismatch: source '{}', target '{}'", s, t),
                        source_span: None,
                        target_span: None,
                        suggestion: Some(format!("Consider ending with '{}'", s)),
                        auto_fixable: false,
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn check_bracket_balance(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let pairs = rule.settings.punctuation_pairs.as_ref().unwrap_or(&vec![
            ('(', ')'),
            ('[', ']'),
            ('{', '}'),
        ]);

        for (open, close) in pairs {
            let source_open = segment.source.matches(*open).count();
            let source_close = segment.source.matches(*close).count();
            let target_open = segment.target.matches(*open).count();
            let target_close = segment.target.matches(*close).count();

            // Check if brackets are balanced in source but not in target
            if source_open == source_close && target_open != target_close {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!("Unbalanced brackets '{}{}': {} open, {} close", 
                        open, close, target_open, target_close),
                    source_span: None,
                    target_span: None,
                    suggestion: Some("Check bracket pairing".to_string()),
                    auto_fixable: false,
                });
            }

            // Check if bracket count matches source
            if source_open != target_open || source_close != target_close {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: QaSeverity::Warning, // Less severe than unbalanced
                    message: format!("Bracket count mismatch for '{}{}'", open, close),
                    source_span: None,
                    target_span: None,
                    suggestion: None,
                    auto_fixable: false,
                });
            }
        }

        None
    }

    fn check_missing_tags(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_tags: Vec<&str> = self.tag_pattern.find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();
        
        let target_tags: Vec<&str> = self.tag_pattern.find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        let missing: Vec<&str> = source_tags.iter()
            .filter(|t| !target_tags.contains(t))
            .copied()
            .collect();

        if !missing.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Missing tags: {}", missing.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Add missing tags to translation".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_extra_tags(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_tags: Vec<&str> = self.tag_pattern.find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();
        
        let target_tags: Vec<&str> = self.tag_pattern.find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        let extra: Vec<&str> = target_tags.iter()
            .filter(|t| !source_tags.contains(t))
            .copied()
            .collect();

        if !extra.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Extra tags: {}", extra.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Remove extra tags from translation".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_placeholder_mismatch(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_ph: Vec<&str> = self.placeholder_pattern.find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();
        
        let target_ph: Vec<&str> = self.placeholder_pattern.find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        // Sort for comparison
        let mut source_sorted = source_ph.clone();
        let mut target_sorted = target_ph.clone();
        source_sorted.sort();
        target_sorted.sort();

        if source_sorted != target_sorted {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!(
                    "Placeholder mismatch. Source: {:?}, Target: {:?}",
                    source_ph, target_ph
                ),
                source_span: None,
                target_span: None,
                suggestion: Some("Ensure all placeholders are preserved".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_number_mismatch(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_nums: Vec<&str> = self.number_pattern.find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();
        
        let target_nums: Vec<&str> = self.number_pattern.find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        // Normalize numbers for comparison (remove formatting)
        let normalize = |n: &str| n.replace(',', "").replace('.', "");
        
        let source_normalized: Vec<String> = source_nums.iter().map(|n| normalize(n)).collect();
        let target_normalized: Vec<String> = target_nums.iter().map(|n| normalize(n)).collect();

        let missing: Vec<&str> = source_nums.iter()
            .enumerate()
            .filter(|(i, _)| !target_normalized.contains(&source_normalized[*i]))
            .map(|(_, n)| *n)
            .collect();

        if !missing.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Number mismatch. Missing: {}", missing.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Check that all numbers are preserved".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_max_length(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Check against explicit max_length in metadata
        if let Some(max_len) = segment.metadata.max_length {
            let target_len = segment.target.chars().count() as u32;
            if target_len > max_len {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!("Translation exceeds maximum length ({}/{})", target_len, max_len),
                    source_span: None,
                    target_span: None,
                    suggestion: Some(format!("Shorten by {} characters", target_len - max_len)),
                    auto_fixable: false,
                });
            }
        }

        // Check against ratio
        if let Some(max_ratio) = rule.settings.max_length_ratio {
            let source_len = segment.source.chars().count() as f32;
            let target_len = segment.target.chars().count() as f32;
            
            if source_len > 0.0 && target_len / source_len > max_ratio {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: QaSeverity::Warning,
                    message: format!(
                        "Translation is {:.1}x longer than source (max {:.1}x)",
                        target_len / source_len,
                        max_ratio
                    ),
                    source_span: None,
                    target_span: None,
                    suggestion: None,
                    auto_fixable: false,
                });
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_segment(source: &str, target: &str) -> Segment {
        Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, source.to_string())
    }

    fn make_segment_with_target(source: &str, target: &str) -> Segment {
        let mut seg = Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, source.to_string());
        seg.target = target.to_string();
        seg
    }

    #[test]
    fn test_empty_target() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment("Hello", "");
        let result = engine.check_segment(&segment);
        assert!(result.has_errors());
    }

    #[test]
    fn test_untranslated() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello", "Hello");
        let result = engine.check_segment(&segment);
        assert!(result.has_warnings());
    }

    #[test]
    fn test_bracket_balance() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello (world)", "こんにちは（世界");
        let result = engine.check_segment(&segment);
        assert!(result.has_errors());
    }

    #[test]
    fn test_number_mismatch() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("There are 5 items", "5つのアイテムがあります");
        let result = engine.check_segment(&segment);
        assert!(!result.has_warnings()); // Should pass - number is present
        
        let segment2 = make_segment_with_target("There are 5 items", "アイテムがあります");
        let result2 = engine.check_segment(&segment2);
        assert!(result2.has_warnings()); // Should fail - number missing
    }

    #[test]
    fn test_placeholder_mismatch() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello {name}", "こんにちは");
        let result = engine.check_segment(&segment);
        assert!(result.has_errors());
    }
}
