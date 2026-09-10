use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::GlossaryRepository;
use housecat_core::models::{Glossary, GlossaryEntry, LanguageCode};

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
    /// Find matching terms in text
    Match {
        /// Text to search for glossary terms
        text: String,
        /// Comma-separated glossary IDs
        glossary_ids: String,
    },
    /// Add an entry to a glossary
    AddEntry {
        glossary_id: String,
        source_term: String,
        target_term: String,
    },
    /// Delete a glossary entry
    DeleteEntry { id: String },
    /// Import a local TBX file into a glossary
    Import {
        glossary_id: String,
        file: String,
    },
    /// Export a glossary to a local TBX file
    Export {
        glossary_id: String,
        output: String,
    },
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
            GlossaryCommand::Match { text, glossary_ids } => {
                let uuids: Vec<Uuid> = glossary_ids.split(',')
                    .filter_map(|s| Uuid::parse_str(s.trim()).ok())
                    .collect();
                let entries = repo.find_matching_entries(&uuids, text)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&entries)?);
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
            GlossaryCommand::Import { glossary_id, file } => {
                let uuid = Uuid::parse_str(glossary_id)?;
                let imported = housecat_core::services::glossary_io::import_tbx(
                    &rt.db,
                    uuid,
                    std::path::Path::new(file),
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "glossary_id": glossary_id, "imported": imported }));
            }
            GlossaryCommand::Export { glossary_id, output } => {
                let uuid = Uuid::parse_str(glossary_id)?;
                housecat_core::services::glossary_io::export_tbx(
                    &rt.db,
                    uuid,
                    std::path::Path::new(output),
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "glossary_id": glossary_id, "exported": output }));
            }
        }
        Ok(())
    }
}
