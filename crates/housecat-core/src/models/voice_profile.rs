//! Voice profile and tone assessment models

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A voice profile for tone consistency
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceProfile {
    /// Unique identifier
    pub id: Uuid,
    /// Profile name (e.g., "Marketing Copy", "Technical Docs", "Character: Yuki")
    pub name: String,
    /// Detailed description
    pub description: Option<String>,
    /// Tone keywords (e.g., "formal", "friendly", "professional")
    #[serde(default)]
    pub tone_keywords: Vec<String>,
    /// Formality level (1-5, where 1 is casual and 5 is very formal)
    pub formality: u8,
    /// Target audience description
    pub audience: Option<String>,
    /// Style guidelines (free text)
    pub style_guidelines: Option<String>,
    /// Example translations that exemplify this voice
    #[serde(default)]
    pub examples: Vec<VoiceExample>,
    /// Words/phrases to prefer
    #[serde(default)]
    pub preferred_terms: Vec<PreferredTerm>,
    /// Words/phrases to avoid
    #[serde(default)]
    pub avoided_terms: Vec<String>,
    /// Person (first, second, third)
    pub grammatical_person: Option<GrammaticalPerson>,
    /// Active vs passive voice preference
    pub voice_preference: Option<VoicePreference>,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub modified_at: DateTime<Utc>,
}

impl VoiceProfile {
    pub fn new(name: String) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name,
            description: None,
            tone_keywords: Vec::new(),
            formality: 3,
            audience: None,
            style_guidelines: None,
            examples: Vec::new(),
            preferred_terms: Vec::new(),
            avoided_terms: Vec::new(),
            grammatical_person: None,
            voice_preference: None,
            created_at: now,
            modified_at: now,
        }
    }

    /// Create a prompt for AI tone assessment
    pub fn to_assessment_prompt(&self) -> String {
        let mut prompt = String::new();
        
        prompt.push_str(&format!("Voice Profile: {}\n\n", self.name));
        
        if let Some(ref desc) = self.description {
            prompt.push_str(&format!("Description: {}\n\n", desc));
        }
        
        if !self.tone_keywords.is_empty() {
            prompt.push_str(&format!("Tone: {}\n", self.tone_keywords.join(", ")));
        }
        
        prompt.push_str(&format!("Formality: {}/5\n", self.formality));
        
        if let Some(ref audience) = self.audience {
            prompt.push_str(&format!("Target Audience: {}\n", audience));
        }
        
        if let Some(ref guidelines) = self.style_guidelines {
            prompt.push_str(&format!("\nStyle Guidelines:\n{}\n", guidelines));
        }
        
        if let Some(person) = &self.grammatical_person {
            prompt.push_str(&format!("Grammatical Person: {}\n", person.display_name()));
        }
        
        if let Some(voice) = &self.voice_preference {
            prompt.push_str(&format!("Voice: {}\n", voice.display_name()));
        }
        
        if !self.preferred_terms.is_empty() {
            prompt.push_str("\nPreferred Terms:\n");
            for term in &self.preferred_terms {
                if let Some(ref instead_of) = term.instead_of {
                    prompt.push_str(&format!("- Use \"{}\" instead of \"{}\"\n", term.term, instead_of));
                } else {
                    prompt.push_str(&format!("- Prefer \"{}\"\n", term.term));
                }
            }
        }
        
        if !self.avoided_terms.is_empty() {
            prompt.push_str(&format!("\nAvoid: {}\n", self.avoided_terms.join(", ")));
        }
        
        if !self.examples.is_empty() {
            prompt.push_str("\nExample Translations:\n");
            for (i, example) in self.examples.iter().enumerate().take(3) {
                prompt.push_str(&format!(
                    "{}. Source: \"{}\"\n   Target: \"{}\"\n",
                    i + 1, example.source, example.target
                ));
                if let Some(ref note) = example.note {
                    prompt.push_str(&format!("   Note: {}\n", note));
                }
            }
        }
        
        prompt
    }
}

/// An example translation for a voice profile
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceExample {
    /// Source text
    pub source: String,
    /// Target text (translation)
    pub target: String,
    /// Optional note explaining why this is a good example
    pub note: Option<String>,
}

/// A preferred term with optional "instead of"
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreferredTerm {
    /// The preferred term
    pub term: String,
    /// What to use instead of (optional)
    pub instead_of: Option<String>,
}

/// Grammatical person preference
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GrammaticalPerson {
    First,
    Second,
    Third,
}

impl GrammaticalPerson {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::First => "First person (I/we)",
            Self::Second => "Second person (you)",
            Self::Third => "Third person (they/it)",
        }
    }
}

/// Voice (active/passive) preference
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoicePreference {
    Active,
    Passive,
    Mixed,
}

impl VoicePreference {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Active => "Prefer active voice",
            Self::Passive => "Prefer passive voice",
            Self::Mixed => "No preference",
        }
    }
}

/// Result of tone assessment
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToneAssessment {
    /// Overall score (1-5)
    pub score: u8,
    /// Confidence level (0.0-1.0)
    pub confidence: f32,
    /// Specific issues found
    #[serde(default)]
    pub issues: Vec<ToneIssue>,
    /// Improvement suggestions
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// Alternative translation suggestion
    pub alternative: Option<String>,
    /// Detailed explanation
    pub explanation: Option<String>,
}

impl ToneAssessment {
    pub fn excellent(explanation: Option<String>) -> Self {
        Self {
            score: 5,
            confidence: 1.0,
            issues: Vec::new(),
            suggestions: Vec::new(),
            alternative: None,
            explanation,
        }
    }

    pub fn is_acceptable(&self) -> bool {
        self.score >= 3
    }
}

/// A specific tone issue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToneIssue {
    /// Issue type
    pub issue_type: ToneIssueType,
    /// Description of the issue
    pub description: String,
    /// Severity (1-3, where 3 is most severe)
    pub severity: u8,
    /// Problematic text span (if applicable)
    pub text_span: Option<String>,
    /// Suggested fix
    pub suggested_fix: Option<String>,
}

/// Types of tone issues
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneIssueType {
    /// Too formal or too casual
    FormalityMismatch,
    /// Wrong grammatical person
    PersonMismatch,
    /// Used avoided term
    AvoidedTerm,
    /// Not using preferred term
    MissingPreferredTerm,
    /// Voice (active/passive) doesn't match
    VoiceMismatch,
    /// General tone mismatch
    ToneMismatch,
    /// Inconsistent with examples
    StyleInconsistency,
}

impl ToneIssueType {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::FormalityMismatch => "Formality Mismatch",
            Self::PersonMismatch => "Person Mismatch",
            Self::AvoidedTerm => "Avoided Term Used",
            Self::MissingPreferredTerm => "Missing Preferred Term",
            Self::VoiceMismatch => "Voice Mismatch",
            Self::ToneMismatch => "Tone Mismatch",
            Self::StyleInconsistency => "Style Inconsistency",
        }
    }
}

/// Style reference - link to previous translations for consistency
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StyleReference {
    /// Unique identifier
    pub id: Uuid,
    /// Reference name
    pub name: String,
    /// Description
    pub description: Option<String>,
    /// Project IDs that serve as style references
    #[serde(default)]
    pub project_ids: Vec<Uuid>,
    /// TM IDs to pull examples from
    #[serde(default)]
    pub tm_ids: Vec<Uuid>,
    /// Maximum number of examples to include in context
    pub max_examples: u8,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
}

impl StyleReference {
    pub fn new(name: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            name,
            description: None,
            project_ids: Vec::new(),
            tm_ids: Vec::new(),
            max_examples: 5,
            created_at: Utc::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_voice_profile_creation() {
        let mut profile = VoiceProfile::new("Marketing".to_string());
        profile.tone_keywords = vec!["friendly".to_string(), "professional".to_string()];
        profile.formality = 3;
        profile.audience = Some("Business professionals".to_string());
        
        let prompt = profile.to_assessment_prompt();
        assert!(prompt.contains("Marketing"));
        assert!(prompt.contains("friendly"));
        assert!(prompt.contains("Formality: 3/5"));
    }

    #[test]
    fn test_tone_assessment() {
        let assessment = ToneAssessment::excellent(Some("Perfect match".to_string()));
        assert!(assessment.is_acceptable());
        assert_eq!(assessment.score, 5);
    }
}
