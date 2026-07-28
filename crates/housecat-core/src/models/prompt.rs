//! Translation Prompt model - for AI/MT translation prompts with versioning

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A Translation Prompt template for AI/MT translation
///
/// Supports versioning - when updated, a new version is created with the same name
/// but incremented version number. The parent_id links to the previous version.
///
/// Template placeholders supported in user_template:
/// - {source} - source text to translate
/// - {target} - current target (for refinement/editing)
/// - {character} - character card info (speaker context)
/// - {context_before} - previous segments for context
/// - {context_after} - following segments for context
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationPrompt {
    /// Unique identifier
    pub id: Uuid,
    /// Human-readable name (shared across versions)
    pub name: String,
    /// Version number (increments on updates)
    pub version: u32,
    /// Target model/provider (e.g., "gpt-4", "deepl", "ollama:llama3")
    pub model_target: Option<String>,
    /// System prompt (instructions for the AI)
    pub system_prompt: String,
    /// User template with placeholders
    pub user_template: String,
    /// Character card IDs (JSON array of UUIDs)
    pub character_card_ids: Vec<Uuid>,
    /// Parent version ID (for version chain)
    pub parent_id: Option<Uuid>,
    /// Whether this prompt is deleted (soft delete)
    pub is_deleted: bool,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub updated_at: DateTime<Utc>,
}

impl TranslationPrompt {
    /// Create a new translation prompt
    pub fn new(
        name: String,
        model_target: Option<String>,
        system_prompt: String,
        user_template: String,
        character_card_ids: Vec<Uuid>,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name,
            version: 1,
            model_target,
            system_prompt,
            user_template,
            character_card_ids,
            parent_id: None,
            is_deleted: false,
            created_at: now,
            updated_at: now,
        }
    }

    /// Create a new version of this prompt
    pub fn create_new_version(
        &self,
        model_target: Option<String>,
        system_prompt: String,
        user_template: String,
        character_card_ids: Vec<Uuid>,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name: self.name.clone(),
            version: self.version + 1,
            model_target,
            system_prompt,
            user_template,
            character_card_ids,
            parent_id: Some(self.id),
            is_deleted: false,
            created_at: now,
            updated_at: now,
        }
    }

    /// Duplicate this prompt with a new name
    pub fn duplicate(&self, new_name: String) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name: new_name,
            version: 1,
            model_target: self.model_target.clone(),
            system_prompt: self.system_prompt.clone(),
            user_template: self.user_template.clone(),
            character_card_ids: self.character_card_ids.clone(),
            parent_id: None, // Fresh prompt, no parent
            is_deleted: false,
            created_at: now,
            updated_at: now,
        }
    }

    /// Render the user template with the provided context
    pub fn render_template(&self, context: &PromptContext) -> String {
        let mut result = self.user_template.clone();

        result = result.replace("{source}", &context.source);
        result = result.replace("{target}", context.target.as_deref().unwrap_or(""));
        result = result.replace("{character}", context.character.as_deref().unwrap_or(""));
        result = result.replace("{context_before}", context.context_before.as_deref().unwrap_or(""));
        result = result.replace("{context_after}", context.context_after.as_deref().unwrap_or(""));

        result
    }
}

/// Context for rendering a translation prompt template
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptContext {
    /// Source text to translate
    pub source: String,
    /// Current target text (for refinement)
    pub target: Option<String>,
    /// Character/speaker information
    pub character: Option<String>,
    /// Previous segments for context
    pub context_before: Option<String>,
    /// Following segments for context
    pub context_after: Option<String>,
}

impl PromptContext {
    pub fn new(source: String) -> Self {
        Self {
            source,
            target: None,
            character: None,
            context_before: None,
            context_after: None,
        }
    }

    pub fn with_target(mut self, target: String) -> Self {
        self.target = Some(target);
        self
    }

    pub fn with_character(mut self, character: String) -> Self {
        self.character = Some(character);
        self
    }

    pub fn with_context(mut self, before: Option<String>, after: Option<String>) -> Self {
        self.context_before = before;
        self.context_after = after;
        self
    }
}

/// Summary of a prompt (for listing)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptSummary {
    pub id: Uuid,
    pub name: String,
    pub version: u32,
    pub model_target: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&TranslationPrompt> for PromptSummary {
    fn from(prompt: &TranslationPrompt) -> Self {
        Self {
            id: prompt.id,
            name: prompt.name.clone(),
            version: prompt.version,
            model_target: prompt.model_target.clone(),
            created_at: prompt.created_at,
            updated_at: prompt.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prompt_creation() {
        let prompt = TranslationPrompt::new(
            "Test Prompt".to_string(),
            Some("gpt-4".to_string()),
            "You are a translator.".to_string(),
            "Translate: {source}".to_string(),
            vec![],
        );

        assert_eq!(prompt.name, "Test Prompt");
        assert_eq!(prompt.version, 1);
        assert!(prompt.parent_id.is_none());
    }

    #[test]
    fn test_version_creation() {
        let prompt = TranslationPrompt::new(
            "Test Prompt".to_string(),
            Some("gpt-4".to_string()),
            "You are a translator.".to_string(),
            "Translate: {source}".to_string(),
            vec![],
        );

        let new_version = prompt.create_new_version(
            Some("gpt-4-turbo".to_string()),
            "You are an expert translator.".to_string(),
            "Please translate: {source}".to_string(),
            vec![],
        );

        assert_eq!(new_version.name, "Test Prompt");
        assert_eq!(new_version.version, 2);
        assert_eq!(new_version.parent_id, Some(prompt.id));
    }

    #[test]
    fn test_template_rendering() {
        let prompt = TranslationPrompt::new(
            "Test".to_string(),
            None,
            "System".to_string(),
            "Translate '{source}' to Japanese. Previous: {context_before}".to_string(),
            vec![],
        );

        let context = PromptContext::new("Hello".to_string())
            .with_context(Some("Hi there".to_string()), None);

        let rendered = prompt.render_template(&context);
        assert_eq!(rendered, "Translate 'Hello' to Japanese. Previous: Hi there");
    }

    #[test]
    fn test_duplicate() {
        let prompt = TranslationPrompt::new(
            "Original".to_string(),
            Some("gpt-4".to_string()),
            "System prompt".to_string(),
            "Template".to_string(),
            vec![],
        );

        let duplicate = prompt.duplicate("Copy of Original".to_string());

        assert_eq!(duplicate.name, "Copy of Original");
        assert_eq!(duplicate.version, 1);
        assert!(duplicate.parent_id.is_none());
        assert_eq!(duplicate.system_prompt, prompt.system_prompt);
    }
}
