//! `housecat-headless character ...`: a project's character cards.
//!
//! These subcommands used to read and write card files in the project folder
//! (`.housecat/characters`), a store nothing else looked at. They work on the
//! database cards now, through `services::cards`: the same cards the app's
//! Characters view and the `card_*` actions use. The first read of a
//! project's cards brings any files left in its folder into the database
//! (`card_migrate_files`); the files themselves are never changed.
//!
//! The file store had groups (a directory per group) and a voice profile.
//! A database card has neither as such: a card's group is its first tag, and
//! the voice profile's fields are written into the card's `personality` and
//! `creator_notes`. `<project_path>` is still the first argument, and names
//! the project whose folder it is.

use std::path::Path;

use clap::{Args, Subcommand};
use housecat_core::models::CharacterCard;
use housecat_core::services::cards::{self, CardEdit, ExportFormat, ExportMode, Store};
use housecat_core::services::project;
use serde_json::{json, Value};
use uuid::Uuid;

use super::Runtime;

#[derive(Args)]
pub struct CharacterArgs {
    #[command(subcommand)]
    cmd: CharacterCommand,
}

#[derive(Subcommand)]
enum CharacterCommand {
    /// List the groups cards are filed under (a card's first tag)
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
    /// Get a character card by its UUID, its old short id, or the first eight characters of its UUID
    Get {
        project_path: String,
        id: String,
    },
    /// Groups are a card's tags now: use `create-card --group`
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
    /// Copy a card from another project
    ImportCard {
        project_path: String,
        from: String,
        id: String,
        #[arg(long)]
        group: Option<String>,
    },
    /// Export a card (prints its SillyTavern JSON)
    ExportCard {
        project_path: String,
        id: String,
    },
    /// Bring card files left in the project folder into the database
    MigrateFiles {
        project_path: String,
        /// Say what would be imported without writing anything
        #[arg(long)]
        dry_run: bool,
    },
}

fn project_at(rt: &Runtime, project_path: &str) -> anyhow::Result<Uuid> {
    let folder = std::path::absolute(Path::new(project_path))?;
    project::find_by_folder(&rt.db, &folder)?
        .map(|project| project.id)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "{} is not the folder of exactly one project; `project list` shows each project's path",
                folder.display()
            )
        })
}

fn card_at(rt: &Runtime, project_id: &Uuid, id: &str) -> anyhow::Result<CharacterCard> {
    cards::find_card(&rt.db, project_id, id)?
        .ok_or_else(|| anyhow::anyhow!("no card of this project answers to `{id}`; `character list-cards` lists them"))
}

fn card_json(card: &CharacterCard) -> Value {
    json!({
        "id": card.id,
        "short_id": cards::legacy_file_id(&card.data)
            .map(str::to_string)
            .unwrap_or_else(|| card.id.to_string()[..8].to_string()),
        "name": card.data.name,
        "group": card.data.tags.first(),
        "revision": card.revision,
        "modified_at": card.modified_at,
        "fields": cards::portable_fields(&card.data),
    })
}

impl CharacterArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            CharacterCommand::ListGroups { project_path } => {
                let project_id = project_at(rt, project_path)?;
                let mut groups: Vec<(String, usize)> = Vec::new();
                for card in cards::list_cards(&rt.db, &project_id)? {
                    let Some(group) = card.data.tags.first() else { continue };
                    match groups.iter_mut().find(|(name, _)| name == group) {
                        Some((_, count)) => *count += 1,
                        None => groups.push((group.clone(), 1)),
                    }
                }
                let groups: Vec<Value> =
                    groups.into_iter().map(|(name, cards)| json!({ "name": name, "cards": cards })).collect();
                println!("{}", serde_json::to_string_pretty(&groups)?);
            }
            CharacterCommand::ListCards { project_path, group } => {
                let project_id = project_at(rt, project_path)?;
                let listed: Vec<Value> = cards::list_cards(&rt.db, &project_id)?
                    .iter()
                    .filter(|card| group.as_ref().is_none_or(|group| card.data.tags.first() == Some(group)))
                    .map(card_json)
                    .collect();
                println!("{}", serde_json::to_string_pretty(&listed)?);
            }
            CharacterCommand::Get { project_path, id } => {
                let project_id = project_at(rt, project_path)?;
                println!("{}", serde_json::to_string_pretty(&card_json(&card_at(rt, &project_id, id)?))?);
            }
            CharacterCommand::CreateGroup { name, .. } => {
                anyhow::bail!(
                    "groups are not made on their own any more: a card's group is its first tag. \
                     Create the card with `character create-card <project_path> <name> --group \"{name}\"`"
                );
            }
            CharacterCommand::CreateCard {
                project_path, name, group, formality,
                speech_patterns, pronouns, sentence_endings,
                notes, vocabulary_notes,
            } => {
                let project_id = project_at(rt, project_path)?;
                let created = cards::create_card(&rt.db, &project_id, name, false, Store::Write)?;
                let (personality, creator_notes) = cards::voice_profile_fields(
                    formality, speech_patterns, pronouns, sentence_endings, notes, vocabulary_notes,
                );
                let edit = CardEdit {
                    personality: Some(personality),
                    creator_notes: Some(creator_notes),
                    tags: group.clone().map(|group| vec![group]),
                    ..CardEdit::default()
                };
                let edited = cards::edit_card(
                    &rt.db, Some(&project_id), &created.card.id, &edit, Some("created from the command line"), Store::Write,
                )?;
                println!("{}", serde_json::to_string_pretty(&card_json(&edited.card))?);
            }
            CharacterCommand::DeleteCard { project_path, id } => {
                let project_id = project_at(rt, project_path)?;
                let card = card_at(rt, &project_id, id)?;
                cards::delete_card(&rt.db, &project_id, &card.id)?;
                println!("{}", json!({ "deleted": card.id }));
            }
            CharacterCommand::ImportCard { project_path, from, id, group } => {
                let source = card_at(rt, &project_at(rt, from)?, id)?;
                let project_id = project_at(rt, project_path)?;
                let copied = cards::copy_card(&rt.db, &project_id, &source, group.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&card_json(&copied))?);
            }
            CharacterCommand::ExportCard { project_path, id } => {
                let project_id = project_at(rt, project_path)?;
                let card = card_at(rt, &project_id, id)?;
                let rendered = cards::render_export(&card, ExportFormat::Json, ExportMode::AsImported)?;
                println!("{}", String::from_utf8_lossy(&rendered.bytes));
            }
            CharacterCommand::MigrateFiles { project_path, dry_run } => {
                let project_id = project_at(rt, project_path)?;
                let store = if *dry_run { Store::Preview } else { Store::Write };
                let report = cards::migrate_file_cards(&rt.db, &project_id, store)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
        }
        Ok(())
    }
}
