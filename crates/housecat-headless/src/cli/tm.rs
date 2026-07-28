use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::TmRepository;
use housecat_core::models::{LanguageCode, TmType, TranslationMemory, TranslationUnit};
use housecat_core::services::tm_match::{self, ConcordanceQuery, TmMatchQuery};

use super::Runtime;

/// Split a comma-separated `--tm-ids` value into individual IDs.
///
/// Blank entries are dropped so a trailing comma is not an error; anything
/// else is left for the service to parse, which rejects malformed UUIDs rather
/// than silently searching fewer TMs than the user asked for.
fn split_tm_ids(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

#[derive(Args)]
pub struct TmArgs {
    #[command(subcommand)]
    cmd: TmCommand,
}

#[derive(Subcommand)]
enum TmCommand {
    /// List all translation memories
    List {
        #[arg(long)]
        tm_type: Option<String>,
    },
    /// Get a TM by ID
    Get { id: String },
    /// Create a new translation memory
    Create {
        name: String,
        source_lang: String,
        target_lang: String,
        #[arg(long, default_value = "master")]
        tm_type: String,
    },
    /// Delete a translation memory
    Delete { id: String },
    /// Find TM matches for source text
    Matches {
        /// Source text to match
        text: String,
        source_lang: String,
        target_lang: String,
        /// Comma-separated TM IDs
        tm_ids: String,
        project_id: String,
        #[arg(long)]
        preceding: Option<String>,
        #[arg(long)]
        following: Option<String>,
        #[arg(long, default_value = "75")]
        threshold: u8,
    },
    /// Add a translation unit to a TM
    AddTu {
        tm_id: String,
        source: String,
        target: String,
        source_lang: String,
        target_lang: String,
        #[arg(long)]
        context_prev: Option<String>,
        #[arg(long)]
        context_next: Option<String>,
    },
    /// Concordance search across TMs
    Concordance {
        /// Search query
        query: String,
        source_lang: String,
        target_lang: String,
        /// Comma-separated TM IDs
        tm_ids: String,
        #[arg(long, default_value = "50")]
        limit: usize,
    },
}

impl TmArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let repo = TmRepository::new(&rt.db);
        match &self.cmd {
            TmCommand::List { tm_type } => {
                let tms = if let Some(tt) = tm_type {
                    let tm_type = match tt.as_str() {
                        "master" => TmType::Master,
                        "project" => TmType::Project,
                        "reference" => TmType::Reference,
                        _ => return Err(anyhow::anyhow!("Unknown TM type: {}", tt)),
                    };
                    repo.list_tms_by_type(tm_type).map_err(|e| anyhow::anyhow!("{}", e))?
                } else {
                    repo.list_tms().map_err(|e| anyhow::anyhow!("{}", e))?
                };
                println!("{}", serde_json::to_string_pretty(&tms)?);
            }
            TmCommand::Get { id } => {
                let uuid = Uuid::parse_str(id)?;
                let tm = repo.get_tm(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&tm)?);
            }
            TmCommand::Create { name, source_lang, target_lang, tm_type } => {
                let source = LanguageCode::new(source_lang)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let target = LanguageCode::new(target_lang)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let tm = match tm_type.as_str() {
                    "master" => TranslationMemory::new_master(name.clone(), source, target),
                    _ => {
                        let mut tm = TranslationMemory::new_master(name.clone(), source, target);
                        tm.tm_type = TmType::Project;
                        tm
                    }
                };
                repo.create_tm(&tm).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&tm)?);
            }
            TmCommand::Delete { id } => {
                let uuid = Uuid::parse_str(id)?;
                repo.delete_tm(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "deleted": id }));
            }
            TmCommand::Matches { text, source_lang, target_lang, tm_ids, project_id, preceding, following, threshold } => {
                let query = TmMatchQuery {
                    source_text: text.clone(),
                    source_lang: source_lang.clone(),
                    target_lang: target_lang.clone(),
                    tm_ids: split_tm_ids(tm_ids),
                    project_id: project_id.clone(),
                    preceding_source: preceding.clone(),
                    following_source: following.clone(),
                    fuzzy_threshold: Some(*threshold),
                    // No CLI flags for voice scoping yet; step B13 adds them.
                    segment_id: None,
                    voice_scope: None,
                };
                let matches = tm_match::find_matches(&rt.db, &query)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&matches)?);
            }
            TmCommand::AddTu { tm_id, source, target, source_lang, target_lang, context_prev, context_next } => {
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let src_lang = LanguageCode::new(source_lang).map_err(|e| anyhow::anyhow!("{}", e))?;
                let tgt_lang = LanguageCode::new(target_lang).map_err(|e| anyhow::anyhow!("{}", e))?;
                let tu = TranslationUnit::with_context(
                    tm_uuid, src_lang, tgt_lang,
                    source.clone(), target.clone(),
                    context_prev.clone(), context_next.clone(),
                );
                repo.add_tu(&tu).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&tu)?);
            }
            TmCommand::Concordance { query, source_lang, target_lang, tm_ids, limit } => {
                let search = ConcordanceQuery {
                    query: query.clone(),
                    source_lang: source_lang.clone(),
                    target_lang: target_lang.clone(),
                    tm_ids: split_tm_ids(tm_ids),
                    limit: Some(*limit),
                };
                let results = tm_match::concordance_search(&rt.db, &search)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&results)?);
            }
        }
        Ok(())
    }
}
