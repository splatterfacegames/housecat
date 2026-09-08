use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::PromptRepository;
use housecat_core::models::{PromptContext, TranslationPrompt};

use super::Runtime;

#[derive(Args)]
pub struct PromptArgs {
    #[command(subcommand)]
    cmd: PromptCommand,
}

#[derive(Subcommand)]
enum PromptCommand {
    /// List all prompts
    List,
    /// Get a specific prompt version
    Get { id: String },
    /// Get the latest version of a prompt by name
    Latest { name: String },
    /// List all versions of a prompt
    Versions { name: String },
    /// Create a new prompt
    Create {
        name: String,
        system_prompt: String,
        user_template: String,
        #[arg(long)]
        model: Option<String>,
        /// Comma-separated character card IDs
        #[arg(long)]
        character_cards: Option<String>,
    },
    /// Delete a prompt (soft delete)
    Delete { id: String },
    /// Render a prompt with context
    Render {
        id: String,
        /// Source text
        source: String,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        character: Option<String>,
        #[arg(long)]
        context_before: Option<String>,
        #[arg(long)]
        context_after: Option<String>,
    },
}

impl PromptArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let repo = PromptRepository::new(&rt.db);
        match &self.cmd {
            PromptCommand::List => {
                let prompts = repo.list_prompts().map_err(|e| anyhow::anyhow!("{}", e))?;
                // Only show latest versions
                let mut latest: std::collections::HashMap<String, &TranslationPrompt> = std::collections::HashMap::new();
                for p in &prompts {
                    if !p.is_deleted {
                        let entry = latest.entry(p.name.clone()).or_insert(p);
                        if p.version > entry.version {
                            *entry = p;
                        }
                    }
                }
                let summaries: Vec<_> = latest.values().map(|p| serde_json::json!({
                    "id": p.id,
                    "name": p.name,
                    "version": p.version,
                    "model_target": p.model_target,
                    "updated_at": p.updated_at,
                })).collect();
                println!("{}", serde_json::to_string_pretty(&summaries)?);
            }
            PromptCommand::Get { id } => {
                let uuid = Uuid::parse_str(id)?;
                let prompt = repo.get_prompt(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&prompt)?);
            }
            PromptCommand::Latest { name } => {
                let prompt = repo.get_latest_by_name(name).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&prompt)?);
            }
            PromptCommand::Versions { name } => {
                let versions = repo.get_prompt_versions(name).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&versions)?);
            }
            PromptCommand::Create { name, system_prompt, user_template, model, character_cards } => {
                let card_ids = character_cards.as_ref()
                    .map(|s| s.split(',').filter_map(|id| Uuid::parse_str(id.trim()).ok()).collect())
                    .unwrap_or_default();
                let prompt = repo.create_prompt(
                    name.clone(), model.clone(),
                    system_prompt.clone(), user_template.clone(), card_ids,
                ).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&prompt)?);
            }
            PromptCommand::Delete { id } => {
                let uuid = Uuid::parse_str(id)?;
                repo.delete_prompt(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "deleted": id }));
            }
            PromptCommand::Render { id, source, target, character, context_before, context_after } => {
                let uuid = Uuid::parse_str(id)?;
                let prompt = repo.get_prompt(&uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Prompt not found"))?;

                let ctx = PromptContext::new(source.clone())
                    .with_target(target.clone().unwrap_or_default())
                    .with_character(character.clone().unwrap_or_default())
                    .with_context(context_before.clone(), context_after.clone());

                let rendered = prompt.render_template(&ctx);
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "system_prompt": prompt.system_prompt,
                    "rendered_prompt": rendered,
                }))?);
            }
        }
        Ok(())
    }
}
