use clap::{Args, Subcommand};
use std::path::Path;
use housecat_core::character::{CharacterCardManager, CharacterVoiceProfile};

use super::Runtime;

#[derive(Args)]
pub struct CharacterArgs {
    #[command(subcommand)]
    cmd: CharacterCommand,
}

#[derive(Subcommand)]
enum CharacterCommand {
    /// List character card groups
    ListGroups {
        /// Project path
        project_path: String,
    },
    /// List character cards
    ListCards {
        project_path: String,
        #[arg(long)]
        group: Option<String>,
    },
    /// Get a character card
    Get {
        project_path: String,
        id: String,
    },
    /// Create a character card group
    CreateGroup {
        project_path: String,
        name: String,
        #[arg(long)]
        description: Option<String>,
    },
    /// Create a character card
    CreateCard {
        project_path: String,
        name: String,
        #[arg(long)]
        group: Option<String>,
        #[arg(long, default_value = "default")]
        formality: String,
        #[arg(long, default_value = "")]
        speech_patterns: String,
        #[arg(long, default_value = "")]
        pronouns: String,
        #[arg(long, default_value = "")]
        sentence_endings: String,
        #[arg(long, default_value = "")]
        notes: String,
        #[arg(long, default_value = "")]
        vocabulary_notes: String,
    },
    /// Delete a character card
    DeleteCard {
        project_path: String,
        id: String,
    },
    /// Import a card from another project
    ImportCard {
        project_path: String,
        from: String,
        id: String,
        #[arg(long)]
        group: Option<String>,
    },
    /// Export a card (returns JSON)
    ExportCard {
        project_path: String,
        id: String,
    },
}

impl CharacterArgs {
    pub async fn run(&self, _rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            CharacterCommand::ListGroups { project_path } => {
                let manager = CharacterCardManager::new(Path::new(project_path));
                let groups = manager.list_groups().map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&groups)?);
            }
            CharacterCommand::ListCards { project_path, group } => {
                let manager = CharacterCardManager::new(Path::new(project_path));
                let cards = manager.list_cards(group.as_deref())
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&cards)?);
            }
            CharacterCommand::Get { project_path, id } => {
                let manager = CharacterCardManager::new(Path::new(project_path));
                let card = manager.get_card(id).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&card)?);
            }
            CharacterCommand::CreateGroup { project_path, name, description } => {
                let manager = CharacterCardManager::new(Path::new(project_path));
                let group = manager.create_group(name.clone(), description.clone().unwrap_or_default())
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&group)?);
            }
            CharacterCommand::CreateCard {
                project_path, name, group, formality,
                speech_patterns, pronouns, sentence_endings,
                notes: vp_notes, vocabulary_notes,
            } => {
                let manager = CharacterCardManager::new(Path::new(project_path));
                let vp = CharacterVoiceProfile {
                    formality: formality.clone(),
                    speech_patterns: speech_patterns.clone(),
                    pronouns: pronouns.clone(),
                    sentence_endings: sentence_endings.clone(),
                    notes: vp_notes.clone(),
                };
                let card = manager.create_card(
                    group.as_deref(),
                    name.clone(),
                    vp,
                    vocabulary_notes.clone(),
                    Vec::new(),
                ).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&card)?);
            }
            CharacterCommand::DeleteCard { project_path, id } => {
                let manager = CharacterCardManager::new(Path::new(project_path));
                manager.delete_card(id).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "deleted": id }));
            }
            CharacterCommand::ImportCard { project_path, from, id, group } => {
                let source_manager = CharacterCardManager::new(Path::new(from));
                let card = source_manager.export_card(id)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let dest_manager = CharacterCardManager::new(Path::new(project_path));
                let imported = dest_manager.import_card(&card, group.as_deref())
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&imported)?);
            }
            CharacterCommand::ExportCard { project_path, id } => {
                let manager = CharacterCardManager::new(Path::new(project_path));
                let card = manager.export_card(id)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&card)?);
            }
        }
        Ok(())
    }
}
