use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::{Database, GlossaryRepository};
use housecat_core::models::{Glossary, GlossaryEntry, LanguageCode};
use housecat_core::services::project_resources;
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
    /// List the glossaries linked to a project, in priority order
    Links {
        /// Project whose glossaries to list.
        project_id: String,
    },
    /// Link a glossary to a project
    ///
    /// `project_glossary_links` is the authority for which glossaries a
    /// project has; `settings.glossary_ids` is a mirror this rewrites in the
    /// same transaction.
    Link {
        project_id: String,
        glossary_id: String,
        /// Precedence, lower first. Defaults to one past the highest priority
        /// already linked, i.e. appended.
        #[arg(long)]
        priority: Option<i32>,
    },
    /// Unlink a glossary from a project (the glossary itself is untouched)
    Unlink {
        project_id: String,
        glossary_id: String,
    },
    /// Change a link's priority, which decides which glossary wins when two
    /// define the same term
    Reprioritise {
        project_id: String,
        glossary_id: String,
        priority: i32,
    },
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
            GlossaryCommand::Import { glossary_id, file } => {
                let uuid = Uuid::parse_str(glossary_id)?;
                // `imported` is what was added; an entry the glossary already
                // holds is skipped, and `total` is what the file holds.
                let report = housecat_core::services::glossary_io::import_tbx_with(
                    &rt.db,
                    uuid,
                    std::path::Path::new(file),
                    housecat_core::services::glossary_io::TbxImportOptions {
                        commit: housecat_core::db::Commit::Write,
                        skip_existing: true,
                    },
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!(
                    "{}",
                    serde_json::json!({
                        "glossary_id": glossary_id,
                        "imported": report.imported,
                        "skipped": report.skipped,
                        "total": report.read,
                    })
                );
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
            GlossaryCommand::Links { project_id } => {
                let links =
                    project_resources::list_glossary_links(&rt.db, &Uuid::parse_str(project_id)?)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&links)?);
            }
            GlossaryCommand::Link { project_id, glossary_id, priority } => {
                let links = project_resources::link_glossary(
                    &rt.db,
                    &Uuid::parse_str(project_id)?,
                    &Uuid::parse_str(glossary_id)?,
                    *priority,
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&links)?);
            }
            GlossaryCommand::Unlink { project_id, glossary_id } => {
                let links = project_resources::unlink_glossary(
                    &rt.db,
                    &Uuid::parse_str(project_id)?,
                    &Uuid::parse_str(glossary_id)?,
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&links)?);
            }
            GlossaryCommand::Reprioritise { project_id, glossary_id, priority } => {
                let links = project_resources::set_glossary_link_priority(
                    &rt.db,
                    &Uuid::parse_str(project_id)?,
                    &Uuid::parse_str(glossary_id)?,
                    *priority,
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
    //! L05-04 item 2: link, unlink and reprioritise are reachable from the
    //! CLI, and produce the same rows the desktop command and the MCP tool
    //! produce.
    //!
    //! The shared script — link A appended, link B at priority 0, move A to
    //! priority 5, unlink B — is run identically in
    //! `src-tauri/src/commands/glossary.rs` and in `mcp/server.rs`, and all
    //! three assert the same final rows and the same mirror.

    use super::*;
    use crate::cli::Runtime;
    use housecat_core::db::{Database, ProjectRepository};
    use housecat_core::models::Project;

    fn insert_test_project(db: &Database) -> Uuid {
        let project = Project::new(
            "Glossary links".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            ".".into(),
        );
        ProjectRepository::new(db).create_project(&project).unwrap();
        project.id
    }

    fn make_glossary(db: &Database, name: &str) -> Uuid {
        let glossary = Glossary::new(
            name.to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        GlossaryRepository::new(db).create_glossary(&glossary).unwrap();
        glossary.id
    }

    pub(crate) fn rows(db: &Database, project: &Uuid) -> Vec<(String, i32)> {
        let conn = db.get().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT glossary_id, priority FROM project_glossary_links
                 WHERE project_id = ? ORDER BY priority, glossary_id",
            )
            .unwrap();
        let out = stmt
            .query_map([project.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        out
    }

    pub(crate) fn mirror(db: &Database, project: &Uuid) -> Vec<String> {
        let conn = db.get().unwrap();
        let raw: String = conn
            .query_row(
                "SELECT settings FROM projects WHERE id = ?",
                [project.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&raw).unwrap()["glossary_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_string())
            .collect()
    }

    async fn run(rt: &Runtime, cmd: GlossaryCommand) {
        GlossaryArgs { cmd }.run(rt).await.unwrap();
    }

    #[tokio::test]
    async fn cli_link_unlink_and_reprioritise_write_the_links_and_the_mirror() {
        let rt = Runtime::in_memory();
        let project = insert_test_project(&rt.db);
        let a = make_glossary(&rt.db, "A");
        let b = make_glossary(&rt.db, "B");

        run(&rt, GlossaryCommand::Link {
            project_id: project.to_string(),
            glossary_id: a.to_string(),
            priority: None,
        })
        .await;
        run(&rt, GlossaryCommand::Link {
            project_id: project.to_string(),
            glossary_id: b.to_string(),
            priority: Some(0),
        })
        .await;
        run(&rt, GlossaryCommand::Reprioritise {
            project_id: project.to_string(),
            glossary_id: a.to_string(),
            priority: 5,
        })
        .await;
        run(&rt, GlossaryCommand::Unlink {
            project_id: project.to_string(),
            glossary_id: b.to_string(),
        })
        .await;

        assert_eq!(rows(&rt.db, &project), vec![(a.to_string(), 5)]);
        assert_eq!(mirror(&rt.db, &project), vec![a.to_string()]);
    }

    #[tokio::test]
    async fn cli_double_linking_a_glossary_fails_by_name() {
        let rt = Runtime::in_memory();
        let project = insert_test_project(&rt.db);
        let a = make_glossary(&rt.db, "A");
        run(&rt, GlossaryCommand::Link {
            project_id: project.to_string(),
            glossary_id: a.to_string(),
            priority: None,
        })
        .await;

        let error = GlossaryArgs {
            cmd: GlossaryCommand::Link {
                project_id: project.to_string(),
                glossary_id: a.to_string(),
                priority: None,
            },
        }
        .run(&rt)
        .await
        .unwrap_err();

        assert!(error.to_string().contains("already linked"), "{error}");
    }

    #[tokio::test]
    async fn cli_linking_a_glossary_that_does_not_exist_fails_by_name() {
        let rt = Runtime::in_memory();
        let project = insert_test_project(&rt.db);
        let ghost = Uuid::new_v4();

        let error = GlossaryArgs {
            cmd: GlossaryCommand::Link {
                project_id: project.to_string(),
                glossary_id: ghost.to_string(),
                priority: None,
            },
        }
        .run(&rt)
        .await
        .unwrap_err();

        assert!(error.to_string().contains("not found"), "{error}");
    }
}
