//! `housecat-headless voice` — characters, phases, speakers and phase boundaries.
//!
//! A thin shell over `housecat_core::services::{voice, character}`. Every
//! subcommand here does argument parsing, one service call, and one
//! `serde_json` write to stdout; no policy lives in this file.
//!
//! # `mark-boundary` is the sensitive one
//!
//! A phase boundary is **never inferred**. The service exposes exactly one
//! writer of `character_phase_boundaries`, it demands an explicit phase *and* an
//! explicit anchor segment, and this command mirrors that: both are required
//! positional arguments. There is deliberately no flag that would let the CLI
//! guess a boundary from segment text, from a scene break, or from anything
//! else — if such a flag ever appears here, voice drift has come back in
//! through the headless door.
//!
//! The command prints the whole [`BoundaryResult`], including the exact
//! `[from_idx, to_idx]` range restamped and the counts either side of it, so
//! whoever ran it — human or agent — can state and reverse the blast radius.
//!
//! # Output
//!
//! Results are **serialized with `serde_json`, never interpolated into a string
//! literal**. Character keys, notes and speaker tags are arbitrary user text and
//! a hand-built JSON object breaks on the first backslash or quote in them.

use clap::{Args, Subcommand};
use std::path::PathBuf;
use uuid::Uuid;

use housecat_core::db::{ProjectRepository, SegmentRepository, VoiceRepository};
use housecat_core::models::{AttributionSource, DecidedBy};
use housecat_core::services::character::{self, CardImport};
use housecat_core::services::voice::{self, MarkPhaseBoundary};

use super::Runtime;

#[derive(Args)]
pub struct VoiceArgs {
    #[command(subcommand)]
    cmd: VoiceCommand,
}

#[derive(Subcommand)]
enum VoiceCommand {
    /// List characters in the library, or just those linked to a project
    ListCharacters {
        #[arg(long)]
        project_id: Option<String>,
    },
    /// Create a character
    CreateCharacter {
        /// Portable slug written into translation units, e.g. tokimeki-4/miyako
        key: String,
        /// Display name
        name: String,
        #[arg(long)]
        series: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        /// Mark as a stand-in such as "???", "Voice" or "Crowd"
        #[arg(long)]
        placeholder: bool,
        /// Link the new character into this project
        #[arg(long)]
        project_id: Option<String>,
    },
    /// List a character's phases, in narrative order
    ListPhases { character_id: String },
    /// Import a SillyTavern (or HouseCat) character card as a phase
    ImportCard {
        /// Path to the card's JSON file
        card_path: String,
        /// Attach to this existing character (takes precedence over --character-key)
        #[arg(long)]
        character_id: Option<String>,
        /// Portable key of the character to attach to or create
        #[arg(long)]
        character_key: Option<String>,
        /// Display name to use when creating the character
        #[arg(long)]
        character_name: Option<String>,
        /// Portable key of the new phase (default: "default", uniquified)
        #[arg(long)]
        phase_key: Option<String>,
        /// Display name of the new phase
        #[arg(long)]
        phase_name: Option<String>,
        /// Narrative order (default: after the existing phases)
        #[arg(long)]
        phase_index: Option<i32>,
        /// Link the character into this project
        #[arg(long)]
        project_id: Option<String>,
        /// Make the imported phase the character's default phase
        #[arg(long)]
        set_default_phase: bool,
    },
    /// Mark a phase boundary. The phase and the anchor segment are both
    /// mandatory and are never inferred; the printed range is the exact set of
    /// segment ordinals this call put under the new phase.
    MarkBoundary {
        project_id: String,
        file_id: String,
        character_id: String,
        /// The phase that takes effect. Explicit, always.
        phase_id: String,
        /// The segment the transition starts at. Explicit, always.
        from_segment_id: String,
        /// Why — the audit trail. Agents are expected to supply this.
        #[arg(long)]
        note: Option<String>,
        /// Who decided: human or agent
        #[arg(long, default_value = "human")]
        decided_by: String,
    },
    /// List phase boundaries with the health of each one's anchor
    ListBoundaries {
        project_id: String,
        #[arg(long)]
        file_id: Option<String>,
    },
    /// Remove a phase boundary and re-project the file it was in
    ClearBoundary { boundary_id: String },
    /// Attribute a segment to a character by hand, or clear the attribution
    SetSpeaker {
        segment_id: String,
        /// Character to attribute the segment to
        character_id: Option<String>,
        /// Clear the attribution instead
        #[arg(long, conflicts_with = "character_id")]
        clear: bool,
    },
    /// List raw speaker tags no alias resolves — the work queue
    Unattributed {
        project_id: String,
        #[arg(long)]
        file_id: Option<String>,
    },
    /// Register a speaker tag that resolves to a character
    Alias {
        character_id: String,
        /// The tag exactly as it appears in the files
        alias: String,
        /// Scope the alias to one project (default: every project)
        #[arg(long)]
        project_id: Option<String>,
        /// Re-run speaker resolution over the project afterwards
        #[arg(long, requires = "project_id")]
        resolve: bool,
    },
    /// Re-project phase boundaries onto segments
    Rematerialize {
        project_id: String,
        #[arg(long)]
        file_id: Option<String>,
    },
    /// Show or change a project's voice settings
    ///
    /// Voice-scoped matching is off by default, so a headless workflow needs
    /// this to switch it on; with no flags the command only reports.
    Settings {
        project_id: String,
        #[arg(long)]
        enabled: Option<bool>,
        /// Points subtracted from an exact match that is out of voice
        #[arg(long)]
        out_of_scope_penalty: Option<u8>,
        /// How many few-shot examples voice-scoped retrieval returns
        #[arg(long)]
        few_shot_count: Option<u8>,
        /// Allow few-shot fallback to other phases of the same character
        #[arg(long)]
        allow_cross_phase_examples: Option<bool>,
    },
}

/// Parse `--decided-by`. An unrecognized value is an error rather than a
/// silent fallback to `human`: who decided a boundary is audit information.
fn parse_decided_by(raw: &str) -> anyhow::Result<DecidedBy> {
    DecidedBy::from_db_str(raw)
        .ok_or_else(|| anyhow::anyhow!("Unknown --decided-by value: {} (expected human or agent)", raw))
}

impl VoiceArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            VoiceCommand::ListCharacters { project_id } => {
                let characters = match project_id {
                    Some(id) => {
                        let uuid = Uuid::parse_str(id)?;
                        character::list_characters_for_project(&rt.db, &uuid)
                            .map_err(|e| anyhow::anyhow!("{}", e))?
                    }
                    None => character::list_characters(&rt.db)
                        .map_err(|e| anyhow::anyhow!("{}", e))?,
                };
                println!("{}", serde_json::to_string_pretty(&characters)?);
            }
            VoiceCommand::CreateCharacter {
                key,
                name,
                series,
                description,
                notes,
                placeholder,
                project_id,
            } => {
                let mut created = character::create_character(&rt.db, key, name)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                if series.is_some()
                    || description.is_some()
                    || notes.is_some()
                    || *placeholder
                {
                    created.series = series.clone();
                    created.description = description.clone();
                    created.notes = notes.clone();
                    created.is_placeholder = *placeholder;
                    character::update_character(&rt.db, &created)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                }

                if let Some(project_id) = project_id {
                    let project_uuid = Uuid::parse_str(project_id)?;
                    character::link_to_project(&rt.db, &project_uuid, &created.id, None)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                }

                println!("{}", serde_json::to_string_pretty(&created)?);
            }
            VoiceCommand::ListPhases { character_id } => {
                let uuid = Uuid::parse_str(character_id)?;
                let phases = character::list_phases(&rt.db, &uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&phases)?);
            }
            VoiceCommand::ImportCard {
                card_path,
                character_id,
                character_key,
                character_name,
                phase_key,
                phase_name,
                phase_index,
                project_id,
                set_default_phase,
            } => {
                let opts = CardImport {
                    character_id: character_id.as_deref().map(Uuid::parse_str).transpose()?,
                    character_key: character_key.clone(),
                    character_name: character_name.clone(),
                    phase_key: phase_key.clone(),
                    phase_name: phase_name.clone(),
                    phase_index: *phase_index,
                    project_id: project_id.as_deref().map(Uuid::parse_str).transpose()?,
                    set_as_default_phase: *set_default_phase,
                };
                let imported =
                    character::import_sillytavern_file(&rt.db, &PathBuf::from(card_path), &opts)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;

                // `ImportedCard` is not `Serialize`; its parts are.
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "character": imported.character,
                        "phase": imported.phase,
                        "created_character": imported.created_character,
                    }))?
                );
            }
            VoiceCommand::MarkBoundary {
                project_id,
                file_id,
                character_id,
                phase_id,
                from_segment_id,
                note,
                decided_by,
            } => {
                let request = MarkPhaseBoundary {
                    project_id: Uuid::parse_str(project_id)?,
                    character_id: Uuid::parse_str(character_id)?,
                    phase_id: Uuid::parse_str(phase_id)?,
                    file_id: Uuid::parse_str(file_id)?,
                    from_segment_id: Uuid::parse_str(from_segment_id)?,
                    note: note.clone(),
                    decided_by: parse_decided_by(decided_by)?,
                };
                // The result states the exact restamped range; print all of it.
                let result = voice::mark_phase_boundary(&rt.db, &request)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&result)?);
            }
            VoiceCommand::ListBoundaries { project_id, file_id } => {
                let boundaries = match file_id {
                    Some(id) => {
                        let uuid = Uuid::parse_str(id)?;
                        voice::list_phase_boundaries_for_file(&rt.db, &uuid)
                            .map_err(|e| anyhow::anyhow!("{}", e))?
                    }
                    None => {
                        let uuid = Uuid::parse_str(project_id)?;
                        voice::list_phase_boundaries(&rt.db, &uuid)
                            .map_err(|e| anyhow::anyhow!("{}", e))?
                    }
                };
                println!("{}", serde_json::to_string_pretty(&boundaries)?);
            }
            VoiceCommand::ClearBoundary { boundary_id } => {
                let uuid = Uuid::parse_str(boundary_id)?;
                let result = voice::clear_phase_boundary(&rt.db, &uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&result)?);
            }
            VoiceCommand::SetSpeaker {
                segment_id,
                character_id,
                clear,
            } => {
                let segment_uuid = Uuid::parse_str(segment_id)?;
                let character_uuid = match (character_id, clear) {
                    (Some(id), _) => Some(Uuid::parse_str(id)?),
                    (None, true) => None,
                    (None, false) => {
                        return Err(anyhow::anyhow!(
                            "Supply a character id, or --clear to remove the attribution"
                        ))
                    }
                };

                let repo = SegmentRepository::new(&rt.db);
                // `speaker_raw` is the evidence and is never touched here; only
                // the resolved attribution changes, and its provenance is
                // `manual` because a person asked for it by hand.
                repo.set_speaker(
                    &segment_uuid,
                    character_uuid.as_ref(),
                    Some(AttributionSource::Manual),
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;

                let segment = repo
                    .get_segment(&segment_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Segment not found: {}", segment_id))?;
                println!("{}", serde_json::to_string_pretty(&segment)?);
            }
            VoiceCommand::Unattributed { project_id, file_id } => {
                let repo = VoiceRepository::new(&rt.db);
                let tags = match file_id {
                    Some(id) => {
                        let uuid = Uuid::parse_str(id)?;
                        repo.list_unattributed_speakers_in_file(&uuid)
                            .map_err(|e| anyhow::anyhow!("{}", e))?
                    }
                    None => {
                        let uuid = Uuid::parse_str(project_id)?;
                        repo.list_unattributed_speakers(&uuid)
                            .map_err(|e| anyhow::anyhow!("{}", e))?
                    }
                };
                println!("{}", serde_json::to_string_pretty(&tags)?);
            }
            VoiceCommand::Alias {
                character_id,
                alias,
                project_id,
                resolve,
            } => {
                let character_uuid = Uuid::parse_str(character_id)?;
                let project_uuid = project_id.as_deref().map(Uuid::parse_str).transpose()?;

                let record = character::add_alias(&rt.db, &character_uuid, project_uuid, alias)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                // Adding an alias only changes what *could* resolve; the
                // stamping is a separate, explicit pass.
                let resolved = match (resolve, project_uuid) {
                    (true, Some(project_uuid)) => Some(
                        voice::resolve_speakers(&rt.db, &project_uuid)
                            .map_err(|e| anyhow::anyhow!("{}", e))?,
                    ),
                    _ => None,
                };

                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "alias": record,
                        "resolved": resolved,
                    }))?
                );
            }
            VoiceCommand::Rematerialize { project_id, file_id } => {
                let project_uuid = Uuid::parse_str(project_id)?;
                let result = match file_id {
                    Some(id) => {
                        let file_uuid = Uuid::parse_str(id)?;
                        voice::rematerialize_file(&rt.db, &project_uuid, &file_uuid)
                            .map_err(|e| anyhow::anyhow!("{}", e))?
                    }
                    None => voice::rematerialize_phases(&rt.db, &project_uuid)
                        .map_err(|e| anyhow::anyhow!("{}", e))?,
                };
                println!("{}", serde_json::to_string_pretty(&result)?);
            }
            VoiceCommand::Settings {
                project_id,
                enabled,
                out_of_scope_penalty,
                few_shot_count,
                allow_cross_phase_examples,
            } => {
                let project_uuid = Uuid::parse_str(project_id)?;
                let repo = ProjectRepository::new(&rt.db);
                let mut project = repo
                    .get_project(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Project not found: {}", project_id))?;

                let changed = enabled.is_some()
                    || out_of_scope_penalty.is_some()
                    || few_shot_count.is_some()
                    || allow_cross_phase_examples.is_some();

                if let Some(value) = enabled {
                    project.settings.voice.enabled = *value;
                }
                if let Some(value) = out_of_scope_penalty {
                    project.settings.voice.out_of_scope_penalty = *value;
                }
                if let Some(value) = few_shot_count {
                    project.settings.voice.few_shot_count = *value;
                }
                if let Some(value) = allow_cross_phase_examples {
                    project.settings.voice.allow_cross_phase_examples = *value;
                }

                if changed {
                    repo.update_project(&project)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                }

                println!("{}", serde_json::to_string_pretty(&project.settings.voice)?);
            }
        }
        Ok(())
    }
}
