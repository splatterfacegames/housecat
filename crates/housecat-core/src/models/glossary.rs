//! Glossary and terminology models

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::LanguageCode;

/// A glossary/termbase
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Glossary {
    /// Unique identifier
    pub id: Uuid,
    /// Human-readable name
    pub name: String,
    /// Description
    pub description: Option<String>,
    /// Source language
    pub source_lang: LanguageCode,
    /// Target language
    pub target_lang: LanguageCode,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub modified_at: DateTime<Utc>,
    /// Entry count
    pub entry_count: u32,
    /// Subject/domain
    pub subject: Option<String>,
    /// Client ID (for client-specific glossaries)
    pub client_id: Option<Uuid>,
}

impl Glossary {
    pub fn new(name: String, source_lang: LanguageCode, target_lang: LanguageCode) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name,
            description: None,
            source_lang,
            target_lang,
            created_at: now,
            modified_at: now,
            entry_count: 0,
            subject: None,
            client_id: None,
        }
    }
}

/// A glossary entry (term pair)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlossaryEntry {
    /// Unique identifier
    pub id: Uuid,
    /// Parent glossary ID
    pub glossary_id: Uuid,
    /// Source term
    pub source_term: String,
    /// Target term (preferred translation)
    pub target_term: String,
    /// Part of speech
    pub pos: Option<PartOfSpeech>,
    /// Term status
    pub status: TermStatus,
    /// Definition in source language
    pub source_definition: Option<String>,
    /// Definition in target language
    pub target_definition: Option<String>,
    /// Usage example in source
    pub source_example: Option<String>,
    /// Usage example in target
    pub target_example: Option<String>,
    /// Forbidden translations (do not use)
    #[serde(default)]
    pub forbidden_terms: Vec<String>,
    /// Synonyms in source language
    #[serde(default)]
    pub source_synonyms: Vec<String>,
    /// Synonyms in target language
    #[serde(default)]
    pub target_synonyms: Vec<String>,
    /// Subject/domain
    pub subject: Option<String>,
    /// Notes
    pub notes: Option<String>,
    /// Case-sensitive matching
    pub case_sensitive: bool,
    /// Exact match only (no partial matches)
    pub exact_match: bool,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub modified_at: DateTime<Utc>,
}

impl GlossaryEntry {
    pub fn new(glossary_id: Uuid, source_term: String, target_term: String) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            glossary_id,
            source_term,
            target_term,
            pos: None,
            status: TermStatus::Approved,
            source_definition: None,
            target_definition: None,
            source_example: None,
            target_example: None,
            forbidden_terms: Vec::new(),
            source_synonyms: Vec::new(),
            target_synonyms: Vec::new(),
            subject: None,
            notes: None,
            case_sensitive: false,
            exact_match: true,
            created_at: now,
            modified_at: now,
        }
    }

    /// Check if a text contains this term or one of its source synonyms.
    /// The returned match keeps the canonical `source_term` — that is the
    /// identity QA and the editor show the translator — while `start`/`end`
    /// cover whichever surface form actually matched.
    pub fn matches_in(&self, text: &str) -> Option<TermMatch> {
        let search_text = if self.case_sensitive {
            text.to_string()
        } else {
            text.to_lowercase()
        };

        for surface in std::iter::once(&self.source_term).chain(&self.source_synonyms) {
            let search_term = if self.case_sensitive {
                surface.clone()
            } else {
                surface.to_lowercase()
            };

            let pos = if self.exact_match {
                find_unicode_bounded_match(&search_text, &search_term)
            } else {
                search_text.find(&search_term)
            };
            if let Some(pos) = pos {
                return Some(TermMatch {
                    entry_id: self.id,
                    source_term: self.source_term.clone(),
                    target_term: self.target_term.clone(),
                    start: pos,
                    end: pos + search_term.len(),
                    is_forbidden: false,
                });
            }
        }

        None
    }

    /// Check if target uses a forbidden term
    pub fn check_forbidden(&self, target_text: &str) -> Option<TermMatch> {
        let search_text = target_text.to_lowercase();
        
        for forbidden in &self.forbidden_terms {
            let forbidden_lower = forbidden.to_lowercase();
            if let Some(pos) = search_text.find(&forbidden_lower) {
                return Some(TermMatch {
                    entry_id: self.id,
                    source_term: self.source_term.clone(),
                    target_term: forbidden.clone(),
                    start: pos,
                    end: pos + forbidden.len(),
                    is_forbidden: true,
                });
            }
        }

        None
    }
}

fn find_unicode_bounded_match(text: &str, term: &str) -> Option<usize> {
    if term.is_empty() { return None; }
    text.match_indices(term).find_map(|(start, _)| {
        let before = text[..start].chars().next_back();
        let end = start + term.len();
        let after = text[end..].chars().next();
        let is_word = |ch: Option<char>| ch.is_some_and(|value| value.is_alphanumeric() || value == '_');
        (!is_word(before) && !is_word(after)).then_some(start)
    })
}

/// Part of speech
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PartOfSpeech {
    Noun,
    Verb,
    Adjective,
    Adverb,
    Pronoun,
    Preposition,
    Conjunction,
    Interjection,
    Article,
    Determiner,
    Abbreviation,
    Phrase,
    Other,
}

impl PartOfSpeech {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Noun => "Noun",
            Self::Verb => "Verb",
            Self::Adjective => "Adjective",
            Self::Adverb => "Adverb",
            Self::Pronoun => "Pronoun",
            Self::Preposition => "Preposition",
            Self::Conjunction => "Conjunction",
            Self::Interjection => "Interjection",
            Self::Article => "Article",
            Self::Determiner => "Determiner",
            Self::Abbreviation => "Abbreviation",
            Self::Phrase => "Phrase",
            Self::Other => "Other",
        }
    }

    pub fn abbreviation(&self) -> &'static str {
        match self {
            Self::Noun => "n.",
            Self::Verb => "v.",
            Self::Adjective => "adj.",
            Self::Adverb => "adv.",
            Self::Pronoun => "pron.",
            Self::Preposition => "prep.",
            Self::Conjunction => "conj.",
            Self::Interjection => "interj.",
            Self::Article => "art.",
            Self::Determiner => "det.",
            Self::Abbreviation => "abbr.",
            Self::Phrase => "phr.",
            Self::Other => "",
        }
    }
}

/// Term status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum TermStatus {
    /// Term is approved for use
    #[default]
    Approved,
    /// Term is pending approval
    Pending,
    /// Term is deprecated (use alternative)
    Deprecated,
    /// Term is forbidden (do not use)
    Forbidden,
}


/// Result of term matching
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TermMatch {
    /// Entry ID
    pub entry_id: Uuid,
    /// Matched source term
    pub source_term: String,
    /// Expected target term
    pub target_term: String,
    /// Start position in text
    pub start: usize,
    /// End position in text
    pub end: usize,
    /// Whether this is a forbidden term match
    pub is_forbidden: bool,
}

/// QA result for terminology check
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminologyQaResult {
    /// Missing terms (found in source but not in target)
    pub missing_terms: Vec<TermMatch>,
    /// Forbidden terms (found in target)
    pub forbidden_terms: Vec<TermMatch>,
    /// Inconsistent translations (same source, different target)
    pub inconsistencies: Vec<TermInconsistency>,
}

/// Terminology inconsistency
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TermInconsistency {
    pub source_term: String,
    pub expected_target: String,
    pub actual_target: String,
    pub entry_id: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_term_matching() {
        let entry = GlossaryEntry::new(
            Uuid::new_v4(),
            "cloud computing".to_string(),
            "クラウドコンピューティング".to_string(),
        );

        let result = entry.matches_in("This is about cloud computing services.");
        assert!(result.is_some());
        
        let m = result.unwrap();
        assert_eq!(m.source_term, "cloud computing");
    }

    #[test]
    fn test_case_insensitive_matching() {
        let entry = GlossaryEntry::new(
            Uuid::new_v4(),
            "API".to_string(),
            "API".to_string(),
        );

        let result = entry.matches_in("The api is documented here.");
        assert!(result.is_some());
    }

    #[test]
    fn source_synonyms_also_match() {
        let mut entry = GlossaryEntry::new(
            Uuid::new_v4(),
            "server".to_string(),
            "サーバー".to_string(),
        );
        entry.source_synonyms = vec!["host".to_string(), "backend".to_string()];

        let result = entry.matches_in("Restart the host tonight");
        assert!(result.is_some());
        let m = result.unwrap();
        // The matched surface is reported by span, the entry by canonical term.
        assert_eq!(m.source_term, "server");
        assert_eq!(&"Restart the host tonight"[m.start..m.end], "host");

        assert!(entry.matches_in("No backend configured").is_some());
        assert!(entry.matches_in("No candidate here").is_none());
    }

    #[test]
    fn exact_matching_uses_unicode_boundaries() {
        let mut entry = GlossaryEntry::new(Uuid::new_v4(), "猫".to_string(), "cat".to_string());
        entry.exact_match = true;
        assert!(entry.matches_in("猫").is_some());
        assert!(entry.matches_in("黒猫").is_none());
        assert!(entry.matches_in("猫です").is_none());
    }

    #[test]
    fn test_forbidden_term_check() {
        let mut entry = GlossaryEntry::new(
            Uuid::new_v4(),
            "server".to_string(),
            "サーバー".to_string(),
        );
        entry.forbidden_terms = vec!["サーバ".to_string()]; // Without prolonged sound mark

        let result = entry.check_forbidden("これはサーバです");
        assert!(result.is_some());
        assert!(result.unwrap().is_forbidden);
    }
}
