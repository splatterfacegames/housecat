//! `byron` subcommands: read a Byron kit, diff it against a newer one, and
//! send notes back to the author. Thin callers of
//! `housecat_core::services::byron_kit`; the kit folder is only ever read.

use std::path::PathBuf;

use clap::{Args, Subcommand};
use housecat_core::services::byron_kit::{self, NoteTarget};
use uuid::Uuid;

use super::Runtime;

#[derive(Args)]
pub struct ByronArgs {
    #[command(subcommand)]
    cmd: ByronCommand,
}

#[derive(Subcommand)]
enum ByronCommand {
    /// Import a Byron kit folder into a project (read-only: the kit is never written)
    ImportKit {
        project_id: String,
        /// Path to the kit folder Byron exported
        kit: String,
    },
    /// List the kits imported into a project
    Kits { project_id: String },
    /// What the database holds for a kit: chunk ids, glossary terms, phases
    Snapshot { kit_id: String },
    /// The kit's segments with their Byron chunk ids, in kit order
    Segments { kit_id: String },
    /// The kit's entities, aliases and facts as delivered (reference panel)
    Records { kit_id: String },
    /// Compare an imported kit with a newer kit and list the segments affected
    Diff {
        kit_id: String,
        /// Path to the newer kit folder
        new_kit: String,
    },
    /// Point an imported kit at an unchanged copy of its folder (after a restore
    /// on another machine, or after the folder moved). The copy is hash-checked
    RelocateKit {
        kit_id: String,
        /// Path to a copy of the kit folder exactly as it was imported
        kit: String,
    },
    /// Add a note for the author. Give exactly one of --fact, --chunk, --segment
    NoteAdd {
        kit_id: String,
        /// Byron fact id the note is about
        #[arg(long)]
        fact: Option<String>,
        /// Byron chunk id the note is about
        #[arg(long)]
        chunk: Option<String>,
        /// HouseCat segment id; the note targets the chunk it came from
        #[arg(long)]
        segment: Option<String>,
        /// The note text
        #[arg(long)]
        text: String,
    },
    /// List a project's notes
    Notes { project_id: String },
    /// Delete a note
    NoteDelete { note_id: String },
    /// Write a kit's notes as a Byron translator-returns v1 file (JSONL)
    ExportReturns {
        kit_id: String,
        /// Output file. Refused if it is inside a Byron folder
        output: String,
    },
}

fn print<T: serde::Serialize>(value: &T) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

impl ByronArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            ByronCommand::ImportKit { project_id, kit } => print(&byron_kit::import_kit(
                &rt.db,
                Uuid::parse_str(project_id)?,
                &PathBuf::from(kit),
            )?),
            ByronCommand::Kits { project_id } => {
                print(&byron_kit::list_kits(&rt.db, Uuid::parse_str(project_id)?)?)
            }
            ByronCommand::Snapshot { kit_id } => {
                print(&byron_kit::kit_snapshot(&rt.db, Uuid::parse_str(kit_id)?)?)
            }
            ByronCommand::Segments { kit_id } => {
                print(&byron_kit::list_kit_segments(&rt.db, Uuid::parse_str(kit_id)?)?)
            }
            ByronCommand::Records { kit_id } => {
                print(&byron_kit::list_kit_records(&rt.db, Uuid::parse_str(kit_id)?)?)
            }
            ByronCommand::Diff { kit_id, new_kit } => print(&byron_kit::diff_kit(
                &rt.db,
                Uuid::parse_str(kit_id)?,
                &PathBuf::from(new_kit),
            )?),
            ByronCommand::RelocateKit { kit_id, kit } => print(&byron_kit::relocate_kit(
                &rt.db,
                Uuid::parse_str(kit_id)?,
                &PathBuf::from(kit),
            )?),
            ByronCommand::NoteAdd {
                kit_id,
                fact,
                chunk,
                segment,
                text,
            } => {
                let target = match (fact, chunk, segment) {
                    (Some(fact), None, None) => NoteTarget::Fact(fact.clone()),
                    (None, Some(chunk), None) => NoteTarget::Chunk(chunk.clone()),
                    (None, None, Some(segment)) => NoteTarget::Segment(Uuid::parse_str(segment)?),
                    _ => anyhow::bail!("give exactly one of --fact, --chunk or --segment"),
                };
                print(&byron_kit::add_note(
                    &rt.db,
                    Uuid::parse_str(kit_id)?,
                    &target,
                    text,
                )?)
            }
            ByronCommand::Notes { project_id } => {
                print(&byron_kit::list_notes(&rt.db, Uuid::parse_str(project_id)?)?)
            }
            ByronCommand::NoteDelete { note_id } => {
                byron_kit::delete_note(&rt.db, note_id)?;
                print(&serde_json::json!({ "deleted": note_id }))
            }
            ByronCommand::ExportReturns { kit_id, output } => {
                print(&byron_kit::export_translator_returns(
                    &rt.db,
                    Uuid::parse_str(kit_id)?,
                    &PathBuf::from(output),
                )?)
            }
        }
    }
}
