use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::TmRepository;
use housecat_core::models::{LanguageCode, TmType, TranslationMemory, TranslationUnit, VoiceScope};
use housecat_core::services::bilingual_import;
use housecat_core::services::project_resources;
use housecat_core::services::tm_match::{self, ConcordanceQuery, TmMatchQuery};
use housecat_core::services::tm_write;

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
        /// Voice this unit belongs to (`characters.key`). Omit for a
        /// voice-neutral unit, which is what every unit was before.
        #[arg(long)]
        voice_character_key: Option<String>,
        /// Narrative phase this unit belongs to (`character_phases.key`).
        /// Ignored without `--voice-character-key`: a phase with no character
        /// can never match anything.
        #[arg(long)]
        voice_phase_key: Option<String>,
    },
    /// File a translated segment in a TM, carrying its voice scope
    ///
    /// The unit's language pair, surrounding context and voice scope are all
    /// derived from the segment, so a scoped line cannot be filed as a
    /// voice-neutral unit by a caller that forgot to say whose voice it was.
    AddSegment {
        /// Segment to file.
        segment_id: String,
        /// TM to file it in.
        tm_id: String,
    },
    /// Import a bilingual document (XLIFF, CSV, PO, XLSX, ...) into a TM
    ///
    /// One transaction: a failure anywhere leaves the memory exactly as it
    /// was. Units carry their neighbours' source, so an imported document can
    /// contribute 101%/102% context matches later.
    ImportBilingual {
        /// TM to import into.
        tm_id: String,
        /// Path to the bilingual document.
        file_path: std::path::PathBuf,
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
    /// List the memories linked to a project, in priority order
    Links {
        /// Project whose memories to list.
        project_id: String,
    },
    /// Link a memory to a project
    ///
    /// `project_tm_links` is the authority for which memories a project has;
    /// `settings.tm_ids` is a mirror this rewrites in the same transaction.
    Link {
        project_id: String,
        tm_id: String,
        /// Search priority, lower first. Defaults to one past the highest
        /// priority already linked, i.e. appended.
        #[arg(long)]
        priority: Option<i32>,
        /// The project may search this memory but must never write to it.
        #[arg(long)]
        read_only: bool,
    },
    /// Unlink a memory from a project (the memory itself is untouched)
    Unlink { project_id: String, tm_id: String },
    /// Change a link's priority or its read-only flag
    Relink {
        project_id: String,
        tm_id: String,
        #[arg(long)]
        priority: Option<i32>,
        #[arg(long)]
        read_only: Option<bool>,
    },
}

impl TmArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let repo = TmRepository::new(&rt.db);
        match &self.cmd {
            TmCommand::List { tm_type } => {
                let tms = if let Some(tt) = tm_type {
                    let tm_type = TmType::parse(tt.as_str())
                        .ok_or_else(|| anyhow::anyhow!("Unknown TM type: {}", tt))?;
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
                    "client" => {
                        let mut tm = TranslationMemory::new_master(name.clone(), source, target);
                        tm.tm_type = TmType::Client;
                        tm
                    }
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
            TmCommand::AddTu { tm_id, source, target, source_lang, target_lang, context_prev, context_next, voice_character_key, voice_phase_key } => {
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let src_lang = LanguageCode::new(source_lang).map_err(|e| anyhow::anyhow!("{}", e))?;
                let tgt_lang = LanguageCode::new(target_lang).map_err(|e| anyhow::anyhow!("{}", e))?;
                let mut tu = TranslationUnit::with_context(
                    tm_uuid, src_lang, tgt_lang,
                    source.clone(), target.clone(),
                    context_prev.clone(), context_next.clone(),
                );
                // Additive and optional: with neither flag the unit is stored
                // voice-neutral, exactly as before.
                let scope = tm_write::normalize_scope(VoiceScope {
                    character_key: voice_character_key.clone(),
                    phase_key: voice_phase_key.clone(),
                });
                tu.voice_character_key = scope.character_key;
                tu.voice_phase_key = scope.phase_key;
                repo.add_tu(&tu).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&tu)?);
            }
            TmCommand::AddSegment { segment_id, tm_id } => {
                let segment_uuid = Uuid::parse_str(segment_id)?;
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let tu = tm_write::add_segment_to_tm(&rt.db, &segment_uuid, &tm_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&tu)?);
            }
            TmCommand::ImportBilingual { tm_id, file_path } => {
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let imported = bilingual_import::import_bilingual_to_tm(
                    &rt.db, tm_uuid, file_path, None,
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "tm_id": tm_id,
                    "file_path": file_path,
                    "imported": imported,
                }))?);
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
            TmCommand::Links { project_id } => {
                let links = project_resources::list_tm_links(&rt.db, &Uuid::parse_str(project_id)?)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&links)?);
            }
            TmCommand::Link { project_id, tm_id, priority, read_only } => {
                let links = project_resources::link_tm(
                    &rt.db,
                    &Uuid::parse_str(project_id)?,
                    &Uuid::parse_str(tm_id)?,
                    *priority,
                    *read_only,
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&links)?);
            }
            TmCommand::Unlink { project_id, tm_id } => {
                let links = project_resources::unlink_tm(
                    &rt.db,
                    &Uuid::parse_str(project_id)?,
                    &Uuid::parse_str(tm_id)?,
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&links)?);
            }
            TmCommand::Relink { project_id, tm_id, priority, read_only } => {
                let links = project_resources::set_tm_link(
                    &rt.db,
                    &Uuid::parse_str(project_id)?,
                    &Uuid::parse_str(tm_id)?,
                    *priority,
                    *read_only,
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&links)?);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! L04-06 item 2: link, unlink and reflag are reachable from the CLI, and
    //! produce the same rows the desktop command and the MCP tool produce.
    //!
    //! The shared script — link A appended, link B read-only at priority 0,
    //! move A to priority 5, unlink B — is run identically in
    //! `src-tauri/src/commands/tm.rs` and in `mcp/server.rs`, and all three
    //! assert the same final rows and the same mirror.

    use super::*;
    use crate::cli::Runtime;
    use housecat_core::db::{Database, ProjectRepository};
    use housecat_core::models::Project;

    fn insert_test_project(db: &Database) -> Uuid {
        let project = Project::new(
            "Links".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            ".".into(),
        );
        ProjectRepository::new(db).create_project(&project).unwrap();
        project.id
    }

    fn memory(db: &Database, name: &str) -> Uuid {
        let mut tm = TranslationMemory::new_master(
            name.to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        tm.tm_type = TmType::Project;
        TmRepository::new(db).create_tm(&tm).unwrap();
        tm.id
    }

    fn rows(db: &Database, project: &Uuid) -> Vec<(String, i32, i64)> {
        let conn = db.get().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT tm_id, priority, read_only FROM project_tm_links
                 WHERE project_id = ? ORDER BY priority, tm_id",
            )
            .unwrap();
        let out = stmt
            .query_map([project.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        out
    }

    fn mirror(db: &Database, project: &Uuid) -> Vec<String> {
        let conn = db.get().unwrap();
        let raw: String = conn
            .query_row(
                "SELECT settings FROM projects WHERE id = ?",
                [project.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&raw).unwrap()["tm_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_string())
            .collect()
    }

    async fn run(rt: &Runtime, cmd: TmCommand) {
        TmArgs { cmd }.run(rt).await.unwrap();
    }

    #[tokio::test]
    async fn cli_link_unlink_and_relink_write_the_links_and_the_mirror() {
        let rt = Runtime::in_memory();
        let project = insert_test_project(&rt.db);
        let a = memory(&rt.db, "A");
        let b = memory(&rt.db, "B");

        run(&rt, TmCommand::Link {
            project_id: project.to_string(),
            tm_id: a.to_string(),
            priority: None,
            read_only: false,
        })
        .await;
        run(&rt, TmCommand::Link {
            project_id: project.to_string(),
            tm_id: b.to_string(),
            priority: Some(0),
            read_only: true,
        })
        .await;
        run(&rt, TmCommand::Relink {
            project_id: project.to_string(),
            tm_id: a.to_string(),
            priority: Some(5),
            read_only: None,
        })
        .await;
        run(&rt, TmCommand::Unlink {
            project_id: project.to_string(),
            tm_id: b.to_string(),
        })
        .await;

        assert_eq!(rows(&rt.db, &project), vec![(a.to_string(), 5, 0)]);
        assert_eq!(mirror(&rt.db, &project), vec![a.to_string()]);
    }

    #[tokio::test]
    async fn cli_double_linking_fails_by_name() {
        let rt = Runtime::in_memory();
        let project = insert_test_project(&rt.db);
        let a = memory(&rt.db, "A");
        run(&rt, TmCommand::Link {
            project_id: project.to_string(),
            tm_id: a.to_string(),
            priority: None,
            read_only: false,
        })
        .await;

        let error = TmArgs {
            cmd: TmCommand::Link {
                project_id: project.to_string(),
                tm_id: a.to_string(),
                priority: None,
                read_only: false,
            },
        }
        .run(&rt)
        .await
        .unwrap_err();

        assert!(error.to_string().contains("already linked"), "{error}");
    }

    #[tokio::test]
    async fn cli_linking_a_memory_that_does_not_exist_fails_by_name() {
        let rt = Runtime::in_memory();
        let project = insert_test_project(&rt.db);

        let error = TmArgs {
            cmd: TmCommand::Link {
                project_id: project.to_string(),
                tm_id: Uuid::new_v4().to_string(),
                priority: None,
                read_only: false,
            },
        }
        .run(&rt)
        .await
        .unwrap_err();

        assert!(error.to_string().contains("not found"), "{error}");
    }
}
