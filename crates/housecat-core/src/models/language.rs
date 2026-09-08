//! Language code handling with BCP 47 validation

use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum LanguageError {
    #[error("Invalid language code: {0}")]
    InvalidCode(String),
}

/// BCP 47 language code (e.g., "en-US", "ja-JP", "zh-Hans")
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LanguageCode(String);

impl LanguageCode {
    /// Create a new language code with validation
    pub fn new(code: &str) -> Result<Self, LanguageError> {
        let normalized = code.trim();
        if Self::is_valid(normalized) {
            Ok(Self(normalized.to_string()))
        } else {
            Err(LanguageError::InvalidCode(code.to_string()))
        }
    }

    /// Create without validation (for internal use)
    pub fn new_unchecked(code: &str) -> Self {
        Self(code.to_string())
    }

    /// Validate a BCP 47 language code
    pub fn is_valid(code: &str) -> bool {
        // Basic BCP 47 validation
        // Format: language[-script][-region][-variant]
        // Examples: en, en-US, zh-Hans, zh-Hans-CN, sr-Latn-RS
        
        if code.is_empty() || code.len() > 35 {
            return false;
        }

        let parts: Vec<&str> = code.split('-').collect();
        if parts.is_empty() {
            return false;
        }

        // Primary language subtag: 2-3 letters
        let primary = parts[0];
        if primary.len() < 2 || primary.len() > 3 || !primary.chars().all(|c| c.is_ascii_alphabetic()) {
            return false;
        }

        // Validate remaining subtags
        for (i, part) in parts.iter().enumerate().skip(1) {
            if part.is_empty() {
                return false;
            }
            
            // Script subtag: exactly 4 letters
            if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            
            // Region subtag: 2 letters or 3 digits
            if part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            if part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            
            // Variant subtag: 5-8 alphanumeric, or 4 chars starting with digit
            if (part.len() >= 5 && part.len() <= 8 && part.chars().all(|c| c.is_ascii_alphanumeric()))
                || (part.len() == 4 && part.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
            {
                continue;
            }

            // Extension/private use: single char followed by subtags
            if i > 0 && part.len() == 1 && part.chars().all(|c| c.is_ascii_alphanumeric()) {
                continue;
            }

            return false;
        }

        true
    }

    /// Get the primary language subtag (e.g., "en" from "en-US")
    pub fn primary(&self) -> &str {
        self.0.split('-').next().unwrap_or(&self.0)
    }

    /// Get the region subtag if present (e.g., "US" from "en-US")
    pub fn region(&self) -> Option<&str> {
        self.0.split('-').find(|part| {
            part.len() == 2 && part.chars().all(|c| c.is_ascii_uppercase())
        })
    }

    /// Get the script subtag if present (e.g., "Hans" from "zh-Hans")
    pub fn script(&self) -> Option<&str> {
        self.0.split('-').find(|part| {
            part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic())
        })
    }

    /// Check if this language is CJK (Chinese, Japanese, Korean)
    pub fn is_cjk(&self) -> bool {
        matches!(self.primary(), "zh" | "ja" | "ko")
    }

    /// Check if this language is RTL (right-to-left)
    pub fn is_rtl(&self) -> bool {
        matches!(self.primary(), "ar" | "he" | "fa" | "ur" | "yi" | "ps" | "sd" | "ug")
    }

    /// Get the inner string value
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LanguageCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl AsRef<str> for LanguageCode {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for LanguageCode {
    type Error = LanguageError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl TryFrom<String> for LanguageCode {
    type Error = LanguageError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(&value)
    }
}

/// Language pair for translation projects
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LanguagePair {
    pub source: LanguageCode,
    pub target: LanguageCode,
}

impl LanguagePair {
    pub fn new(source: LanguageCode, target: LanguageCode) -> Self {
        Self { source, target }
    }

    /// Create a key string for indexing (e.g., "en-US|ja-JP")
    pub fn key(&self) -> String {
        format!("{}|{}", self.source, self.target)
    }
}

impl fmt::Display for LanguagePair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} → {}", self.source, self.target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_language_codes() {
        assert!(LanguageCode::is_valid("en"));
        assert!(LanguageCode::is_valid("en-US"));
        assert!(LanguageCode::is_valid("zh-Hans"));
        assert!(LanguageCode::is_valid("zh-Hans-CN"));
        assert!(LanguageCode::is_valid("sr-Latn-RS"));
        assert!(LanguageCode::is_valid("ja-JP"));
    }

    #[test]
    fn test_invalid_language_codes() {
        assert!(!LanguageCode::is_valid(""));
        assert!(!LanguageCode::is_valid("e"));
        assert!(!LanguageCode::is_valid("english"));
        assert!(!LanguageCode::is_valid("en_US"));
        assert!(!LanguageCode::is_valid("123"));
    }

    #[test]
    fn test_language_parts() {
        let code = LanguageCode::new("zh-Hans-CN").unwrap();
        assert_eq!(code.primary(), "zh");
        assert_eq!(code.script(), Some("Hans"));
        assert_eq!(code.region(), Some("CN"));
    }

    #[test]
    fn test_cjk_detection() {
        assert!(LanguageCode::new("ja-JP").unwrap().is_cjk());
        assert!(LanguageCode::new("zh-Hans").unwrap().is_cjk());
        assert!(LanguageCode::new("ko-KR").unwrap().is_cjk());
        assert!(!LanguageCode::new("en-US").unwrap().is_cjk());
    }

    #[test]
    fn test_rtl_detection() {
        assert!(LanguageCode::new("ar-SA").unwrap().is_rtl());
        assert!(LanguageCode::new("he-IL").unwrap().is_rtl());
        assert!(!LanguageCode::new("en-US").unwrap().is_rtl());
    }
}
