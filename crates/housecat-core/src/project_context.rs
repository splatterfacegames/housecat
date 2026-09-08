//! Project Context Module
//!
//! Manages project-level context information for translation projects.
//! This includes game/project metadata, target audience, style guidelines,
//! and other contextual information useful for translators and LLMs.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Project context information
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectContext {
    /// Project/game title
    pub title: String,
    /// Brief description of the project
    pub description: String,
    /// Genre (e.g., "RPG", "Visual Novel", "Action", "Comedy")
    pub genre: String,
    /// Target audience description
    pub target_audience: String,
    /// Setting/world description (e.g., "Medieval fantasy", "Modern Japan", "Sci-fi")
    pub setting: String,
    /// Tone and style guidelines
    pub tone: String,
    /// Special terminology or in-world terms
    pub terminology_notes: String,
    /// Localization-specific guidelines
    pub localization_notes: String,
    /// Any additional context
    pub additional_notes: String,
    /// Last updated timestamp
    pub updated_at: String,
}

impl Default for ProjectContext {
    fn default() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            genre: String::new(),
            target_audience: String::new(),
            setting: String::new(),
            tone: String::new(),
            terminology_notes: String::new(),
            localization_notes: String::new(),
            additional_notes: String::new(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

impl ProjectContext {
    /// Format the context for injection into prompts
    pub fn to_prompt_context(&self) -> String {
        let mut parts = Vec::new();

        if !self.title.is_empty() {
            parts.push(format!("Project: {}", self.title));
        }
        if !self.description.is_empty() {
            parts.push(format!("Description: {}", self.description));
        }
        if !self.genre.is_empty() {
            parts.push(format!("Genre: {}", self.genre));
        }
        if !self.target_audience.is_empty() {
            parts.push(format!("Target Audience: {}", self.target_audience));
        }
        if !self.setting.is_empty() {
            parts.push(format!("Setting: {}", self.setting));
        }
        if !self.tone.is_empty() {
            parts.push(format!("Tone/Style: {}", self.tone));
        }
        if !self.terminology_notes.is_empty() {
            parts.push(format!("Terminology: {}", self.terminology_notes));
        }
        if !self.localization_notes.is_empty() {
            parts.push(format!("Localization Guidelines: {}", self.localization_notes));
        }
        if !self.additional_notes.is_empty() {
            parts.push(format!("Additional Notes: {}", self.additional_notes));
        }

        parts.join("\n")
    }
}

/// Manager for project context files
pub struct ProjectContextManager {
    context_path: PathBuf,
}

impl ProjectContextManager {
    /// Create a new manager for a project
    pub fn new(project_path: &Path) -> Self {
        let context_path = project_path.join(".housecat").join("context.json");
        Self { context_path }
    }

    /// Get the project context, returning default if none exists
    pub fn get_context(&self) -> Result<ProjectContext, String> {
        if !self.context_path.exists() {
            return Ok(ProjectContext::default());
        }

        let content = fs::read_to_string(&self.context_path)
            .map_err(|e| format!("Failed to read context file: {}", e))?;

        serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse context file: {}", e))
    }

    /// Save the project context
    pub fn save_context(&self, context: &ProjectContext) -> Result<(), String> {
        // Ensure directory exists
        if let Some(parent) = self.context_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create context directory: {}", e))?;
        }

        let content = serde_json::to_string_pretty(context)
            .map_err(|e| format!("Failed to serialize context: {}", e))?;

        fs::write(&self.context_path, content)
            .map_err(|e| format!("Failed to write context file: {}", e))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_prompt_context() {
        let ctx = ProjectContext {
            title: "Dark Knights Chronicle".to_string(),
            description: "A fantasy RPG about half-demon knights".to_string(),
            genre: "Dark Fantasy RPG".to_string(),
            target_audience: "Mature (17+)".to_string(),
            setting: "Medieval dark fantasy world".to_string(),
            tone: "Serious with occasional dark humor".to_string(),
            terminology_notes: "Demon Lord's Army, Dark Knights".to_string(),
            localization_notes: String::new(),
            additional_notes: String::new(),
            updated_at: String::new(),
        };

        let prompt = ctx.to_prompt_context();
        assert!(prompt.contains("Dark Knights Chronicle"));
        assert!(prompt.contains("Dark Fantasy RPG"));
    }
}
