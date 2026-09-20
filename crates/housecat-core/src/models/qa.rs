//! QA (Quality Assurance) models and rules

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// QA profile containing enabled rules and settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaProfile {
    /// Profile name
    pub name: String,
    /// Enabled QA rules
    #[serde(default)]
    pub rules: Vec<QaRule>,
    /// Whether to run QA automatically
    pub auto_check: bool,
    /// Block confirmation on errors
    pub block_on_error: bool,
    /// Block confirmation on warnings
    pub block_on_warning: bool,
}

impl Default for QaProfile {
    fn default() -> Self {
        Self {
            name: "Default".to_string(),
            rules: default_qa_rules(),
            auto_check: true,
            block_on_error: true,
            block_on_warning: false,
        }
    }
}

/// A QA rule definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaRule {
    /// Rule ID
    pub id: String,
    /// Rule name
    pub name: String,
    /// Rule category
    pub category: QaCategory,
    /// Severity level
    pub severity: QaSeverity,
    /// Whether enabled
    pub enabled: bool,
    /// Rule-specific settings
    #[serde(default)]
    pub settings: QaRuleSettings,
}

/// QA rule categories
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QaCategory {
    /// Consistency checks
    Consistency,
    /// Terminology checks
    Terminology,
    /// Number/date formatting
    Formatting,
    /// Punctuation
    Punctuation,
    /// Tag/placeholder handling
    Tags,
    /// Spelling
    Spelling,
    /// Length constraints
    Length,
    /// Completeness
    Completeness,
    /// Custom regex patterns
    CustomPattern,
}

impl QaCategory {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Consistency => "Consistency",
            Self::Terminology => "Terminology",
            Self::Formatting => "Formatting",
            Self::Punctuation => "Punctuation",
            Self::Tags => "Tags & Placeholders",
            Self::Spelling => "Spelling",
            Self::Length => "Length",
            Self::Completeness => "Completeness",
            Self::CustomPattern => "Custom Pattern",
        }
    }
}

/// QA severity levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum QaSeverity {
    /// Informational note
    Note,
    /// Warning - should fix
    Warning,
    /// Error - must fix
    Error,
}

impl QaSeverity {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Warning => "Warning",
            Self::Error => "Error",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Self::Note => "ℹ️",
            Self::Warning => "⚠️",
            Self::Error => "❌",
        }
    }
}

/// Rule-specific settings
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QaRuleSettings {
    /// For length rules: max length
    pub max_length: Option<u32>,
    /// For length rules: min length
    pub min_length: Option<u32>,
    /// For length rules: max length ratio (target/source)
    pub max_length_ratio: Option<f32>,
    /// For regex rules: pattern
    pub pattern: Option<String>,
    /// For regex rules: pattern description
    pub pattern_description: Option<String>,
    /// For number rules: check format matching
    pub check_number_format: Option<bool>,
    /// For punctuation rules: pairs to check
    pub punctuation_pairs: Option<Vec<(char, char)>>,
    /// Ignored patterns (regex)
    #[serde(default)]
    pub ignore_patterns: Vec<String>,
    /// Case-sensitive
    pub case_sensitive: Option<bool>,
}

/// Result of QA check on a segment
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QaResult {
    /// Segment ID
    pub segment_id: Uuid,
    /// List of issues found
    #[serde(default)]
    pub issues: Vec<QaIssue>,
    /// Whether segment passes QA
    pub passed: bool,
    /// Highest severity found
    pub max_severity: Option<QaSeverity>,
}

impl QaResult {
    pub fn passed(segment_id: Uuid) -> Self {
        Self {
            segment_id,
            issues: Vec::new(),
            passed: true,
            max_severity: None,
        }
    }

    pub fn with_issues(segment_id: Uuid, issues: Vec<QaIssue>) -> Self {
        let max_severity = issues.iter().map(|i| i.severity).max();
        let passed = !issues.iter().any(|i| i.severity == QaSeverity::Error);
        
        Self {
            segment_id,
            issues,
            passed,
            max_severity,
        }
    }

    pub fn has_errors(&self) -> bool {
        self.issues.iter().any(|i| i.severity == QaSeverity::Error)
    }

    pub fn has_warnings(&self) -> bool {
        self.issues.iter().any(|i| i.severity == QaSeverity::Warning)
    }
}

/// A specific QA issue
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QaIssue {
    /// Rule ID that triggered this
    pub rule_id: String,
    /// Rule name
    pub rule_name: String,
    /// Category
    pub category: QaCategory,
    /// Severity
    pub severity: QaSeverity,
    /// Issue description
    pub message: String,
    /// Position in source text (if applicable)
    pub source_span: Option<TextSpan>,
    /// Position in target text (if applicable)
    pub target_span: Option<TextSpan>,
    /// Suggested fix
    pub suggestion: Option<String>,
    /// Can be auto-fixed
    pub auto_fixable: bool,
}

/// Text span for highlighting
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
}

/// Default QA rules
pub fn default_qa_rules() -> Vec<QaRule> {
    vec![
        // Completeness
        QaRule {
            id: "empty_target".to_string(),
            name: "Empty Translation".to_string(),
            category: QaCategory::Completeness,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "untranslated".to_string(),
            name: "Untranslated (Source = Target)".to_string(),
            category: QaCategory::Completeness,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        
        // Consistency
        QaRule {
            id: "inconsistent_translation".to_string(),
            name: "Inconsistent Translation".to_string(),
            category: QaCategory::Consistency,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "leading_trailing_spaces".to_string(),
            name: "Leading/Trailing Spaces".to_string(),
            category: QaCategory::Consistency,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "double_spaces".to_string(),
            name: "Double Spaces".to_string(),
            category: QaCategory::Consistency,
            severity: QaSeverity::Note,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        
        // Punctuation
        QaRule {
            id: "ending_punctuation".to_string(),
            name: "Ending Punctuation Mismatch".to_string(),
            category: QaCategory::Punctuation,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "bracket_balance".to_string(),
            name: "Unbalanced Brackets".to_string(),
            category: QaCategory::Punctuation,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings {
                punctuation_pairs: Some(vec![
                    ('(', ')'),
                    ('[', ']'),
                    ('{', '}'),
                    ('<', '>'),
                    ('「', '」'),
                    ('『', '』'),
                    ('（', '）'),
                    ('【', '】'),
                ]),
                ..Default::default()
            },
        },
        
        // Tags
        QaRule {
            id: "missing_tags".to_string(),
            name: "Missing Tags".to_string(),
            category: QaCategory::Tags,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "extra_tags".to_string(),
            name: "Extra Tags".to_string(),
            category: QaCategory::Tags,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "tag_order".to_string(),
            name: "Tag Order Changed".to_string(),
            category: QaCategory::Tags,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "placeholder_mismatch".to_string(),
            name: "Placeholder Mismatch".to_string(),
            category: QaCategory::Tags,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        
        // Formatting
        QaRule {
            id: "number_mismatch".to_string(),
            name: "Number Mismatch".to_string(),
            category: QaCategory::Formatting,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "date_format".to_string(),
            name: "Date Format Check".to_string(),
            category: QaCategory::Formatting,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        
        // Length
        QaRule {
            id: "max_length".to_string(),
            name: "Maximum Length Exceeded".to_string(),
            category: QaCategory::Length,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings {
                max_length_ratio: Some(2.0), // Target can be max 2x source
                ..Default::default()
            },
        },
        
        // Terminology
        QaRule {
            id: "missing_terminology".to_string(),
            name: "Missing Terminology".to_string(),
            category: QaCategory::Terminology,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "forbidden_terminology".to_string(),
            name: "Forbidden Terminology".to_string(),
            category: QaCategory::Terminology,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        
        // Consistency - additional checks
        QaRule {
            id: "capitalization".to_string(),
            name: "Capitalization Mismatch".to_string(),
            category: QaCategory::Consistency,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "url_preservation".to_string(),
            name: "URL Preservation".to_string(),
            category: QaCategory::Formatting,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "email_preservation".to_string(),
            name: "Email Preservation".to_string(),
            category: QaCategory::Formatting,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "double_word".to_string(),
            name: "Double Word Detection".to_string(),
            category: QaCategory::Consistency,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "printf_placeholders".to_string(),
            name: "Printf Placeholder Check".to_string(),
            category: QaCategory::Tags,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "messageformat_placeholders".to_string(),
            name: "MessageFormat Placeholder Check".to_string(),
            category: QaCategory::Tags,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "currency".to_string(),
            name: "Currency Consistency".to_string(),
            category: QaCategory::Formatting,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "measurement".to_string(),
            name: "Measurement Unit Consistency".to_string(),
            category: QaCategory::Formatting,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "repeated_punctuation".to_string(),
            name: "Repeated Punctuation".to_string(),
            category: QaCategory::Punctuation,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
        QaRule {
            id: "suspicious_characters".to_string(),
            name: "Suspicious Characters".to_string(),
            category: QaCategory::Consistency,
            severity: QaSeverity::Warning,
            enabled: true,
            settings: QaRuleSettings::default(),
        },
    ]
}

/// Batch QA result for multiple segments
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BatchQaResult {
    /// Total segments checked
    pub total_segments: u32,
    /// Segments with errors
    pub segments_with_errors: u32,
    /// Segments with warnings
    pub segments_with_warnings: u32,
    /// Segments that passed
    pub segments_passed: u32,
    /// Individual results
    #[serde(default)]
    pub results: Vec<QaResult>,
    /// Summary by category
    #[serde(default)]
    pub category_summary: std::collections::HashMap<String, u32>,
}

impl BatchQaResult {
    pub fn new() -> Self {
        Self {
            total_segments: 0,
            segments_with_errors: 0,
            segments_with_warnings: 0,
            segments_passed: 0,
            results: Vec::new(),
            category_summary: std::collections::HashMap::new(),
        }
    }

    pub fn add(&mut self, result: QaResult) {
        self.total_segments += 1;
        
        if result.has_errors() {
            self.segments_with_errors += 1;
        } else if result.has_warnings() {
            self.segments_with_warnings += 1;
        } else {
            self.segments_passed += 1;
        }

        for issue in &result.issues {
            let category = issue.category.display_name().to_string();
            *self.category_summary.entry(category).or_insert(0) += 1;
        }

        self.results.push(result);
    }

    pub fn pass_rate(&self) -> f32 {
        if self.total_segments == 0 {
            100.0
        } else {
            (self.segments_passed as f32 / self.total_segments as f32) * 100.0
        }
    }
}

impl Default for BatchQaResult {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_qa_profile() {
        let profile = QaProfile::default();
        assert!(!profile.rules.is_empty());
        assert!(profile.auto_check);
    }

    #[test]
    fn test_qa_result() {
        let segment_id = Uuid::new_v4();
        let issues = vec![
            QaIssue {
                rule_id: "empty_target".to_string(),
                rule_name: "Empty Translation".to_string(),
                category: QaCategory::Completeness,
                severity: QaSeverity::Error,
                message: "Translation is empty".to_string(),
                source_span: None,
                target_span: None,
                suggestion: None,
                auto_fixable: false,
            },
        ];

        let result = QaResult::with_issues(segment_id, issues);
        assert!(!result.passed);
        assert!(result.has_errors());
        assert_eq!(result.max_severity, Some(QaSeverity::Error));
    }

    #[test]
    fn test_batch_qa_result() {
        let mut batch = BatchQaResult::new();
        
        batch.add(QaResult::passed(Uuid::new_v4()));
        batch.add(QaResult::with_issues(Uuid::new_v4(), vec![
            QaIssue {
                rule_id: "test".to_string(),
                rule_name: "Test".to_string(),
                category: QaCategory::Consistency,
                severity: QaSeverity::Warning,
                message: "Test warning".to_string(),
                source_span: None,
                target_span: None,
                suggestion: None,
                auto_fixable: false,
            },
        ]));

        assert_eq!(batch.total_segments, 2);
        assert_eq!(batch.segments_passed, 1);
        assert_eq!(batch.segments_with_warnings, 1);
        assert_eq!(batch.pass_rate(), 50.0);
    }
}
