use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::{Database, GlossaryRepository};
use housecat_core::models::{Glossary, GlossaryEntry, LanguageCode};
use housecat_core::services::terminology::{self, SegmentTerminology};

use super::Runtime;

#[derive(Args)]
pub struct GlossaryArgs {
    #[command(subcommand)]
    cmd: GlossaryCommand,
}

#[derive(Subcommand)]
enum GlossaryCommand {
    /// List all glossaries
    List {
        #[arg(long)]
        source_lang: Option<String>,
        #[arg(long)]
        target_lang: Option<String>,
    },
    /// Get a glossary by ID
    Get { id: String },
    /// Create a new glossary
    Create {
        name: String,
        source_lang: String,
        target_lang: String,
    },
    /// Delete a glossary
    Delete { id: String },
    /// List entries in a glossary
    Entries { glossary_id: String },
    /// Recognize the project's approved terminology in a text
    Match {
        /// Project UUID; its selected glossaries and locale pair are used
        project_id: String,
        /// Source text to recognize terms in
        text: String,
        /// Optional target text, for preferred/admitted/forbidden target hits
        #[arg(long)]
        target: Option<String>,
    },
    /// Add an entry to a glossary
    AddEntry {
        glossary_id: String,
        source_term: String,
        target_term: String,
    },
    /// Delete a glossary entry
    DeleteEntry { id: String },
}

/// The CLI reaches recognition through `services::terminology` and nothing
/// else, so `glossary match` cannot answer differently from the editor or QA.
pub fn recognize_terms(
    db: &Database,
    project_id: &Uuid,
    text: &str,
    target: Option<&str>,
) -> anyhow::Result<SegmentTerminology> {
    terminology::recognize_project_text(db, project_id, text, target)
        .map_err(|error| anyhow::anyhow!("{}", error))
}

impl GlossaryArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let repo = GlossaryRepository::new(&rt.db);
        match &self.cmd {
            GlossaryCommand::List { source_lang, target_lang } => {
                let glossaries = if let (Some(sl), Some(tl)) = (source_lang, target_lang) {
                    repo.list_glossaries_by_lang(sl, tl)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                } else {
                    repo.list_glossaries().map_err(|e| anyhow::anyhow!("{}", e))?
                };
                println!("{}", serde_json::to_string_pretty(&glossaries)?);
            }
            GlossaryCommand::Get { id } => {
                let uuid = Uuid::parse_str(id)?;
                let glossary = repo.get_glossary(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&glossary)?);
            }
            GlossaryCommand::Create { name, source_lang, target_lang } => {
                let source = LanguageCode::new(source_lang).map_err(|e| anyhow::anyhow!("{}", e))?;
                let target = LanguageCode::new(target_lang).map_err(|e| anyhow::anyhow!("{}", e))?;
                let glossary = Glossary::new(name.clone(), source, target);
                repo.create_glossary(&glossary).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&glossary)?);
            }
            GlossaryCommand::Delete { id } => {
                let uuid = Uuid::parse_str(id)?;
                repo.delete_glossary(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "deleted": id }));
            }
            GlossaryCommand::Entries { glossary_id } => {
                let uuid = Uuid::parse_str(glossary_id)?;
                let entries = repo.list_entries(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&entries)?);
            }
            GlossaryCommand::Match { project_id, text, target } => {
                let project_id = Uuid::parse_str(project_id)?;
                let recognized =
                    recognize_terms(&rt.db, &project_id, text, target.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&recognized)?);
            }
            GlossaryCommand::AddEntry { glossary_id, source_term, target_term } => {
                let g_uuid = Uuid::parse_str(glossary_id)?;
                let entry = GlossaryEntry::new(g_uuid, source_term.clone(), target_term.clone());
                repo.add_entry(&entry).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&entry)?);
            }
            GlossaryCommand::DeleteEntry { id } => {
                let uuid = Uuid::parse_str(id)?;
                repo.delete_entry(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "deleted": id }));
            }
        }
        Ok(())
    }
}
