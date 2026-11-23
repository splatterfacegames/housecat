//! `housecat-headless segmentation` — inspect and preview segmentation rules.
//!
//! The headless half of the preview API. The desktop command and the MCP
//! `segmentation_preview` tool call the same
//! `housecat_core::services::segmentation` entries; there is no second copy of
//! the decision here.

use clap::{Args, Subcommand};
use uuid::Uuid;

use housecat_core::db::ProjectRepository;
use housecat_core::models::FileFormat;
use housecat_core::parser::{segmentation_policy, SegmentationPolicy, ALL_FILE_FORMATS};
use housecat_core::services::segmentation::{config_for, preview, preview_for_project};

use super::Runtime;

#[derive(Args)]
pub struct SegmentationArgs {
    #[command(subcommand)]
    cmd: SegmentationCommand,
}

#[derive(Subcommand)]
enum SegmentationCommand {
    /// Show the boundaries a project's segmentation rules would produce for a
    /// text, without touching the database or any file.
    Preview {
        project_id: String,
        /// The text to segment. Read from stdin when omitted.
        #[arg(long)]
        text: Option<String>,
    },
    /// Show a project's segmentation settings and the engine configuration
    /// they resolve to.
    Rules { project_id: String },
    /// Print the per-format segmentation policy: which formats the engine may
    /// split, which are owned by their parser, and why for each.
    Policy {
        /// Restrict to one format id (`txt`, `po`, `xliff`, ...).
        #[arg(long)]
        format: Option<String>,
    },
}

impl SegmentationArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            SegmentationCommand::Preview { project_id, text } => {
                let project_id = Uuid::parse_str(project_id)?;
                let text = match text {
                    Some(text) => text.clone(),
                    None => {
                        let mut input = String::new();
                        std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
                        input
                    }
                };
                let result = preview_for_project(&rt.db, project_id, &text)
                    .map_err(|error| anyhow::anyhow!("{}: {error}", error.code()))?;
                println!("{}", serde_json::to_string_pretty(&result)?);
            }
            SegmentationCommand::Rules { project_id } => {
                let project_id = Uuid::parse_str(project_id)?;
                let project = ProjectRepository::new(&rt.db)
                    .get_project(&project_id)
                    .map_err(|error| anyhow::anyhow!("{}", error))?
                    .ok_or_else(|| anyhow::anyhow!("project_not_found: {project_id}"))?;
                let settings = &project.settings.segmentation;
                let config = config_for(settings, project.source_lang.as_str());
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "project_id": project_id,
                        "settings": settings,
                        "resolved": {
                            "language": config.language,
                            "segment_at_sentences": config.segment_at_sentences,
                            "abbreviation_count": config.abbreviations.len(),
                            "abbreviations": config.abbreviations,
                            "min_segment_length": config.min_segment_length,
                            "max_segment_length": config.max_segment_length,
                        },
                    }))?
                );
            }
            SegmentationCommand::Policy { format } => {
                let formats: Vec<FileFormat> = match format {
                    Some(id) => {
                        let parsed = FileFormat::from_id(id);
                        if parsed == FileFormat::Unknown && id != "unknown" {
                            anyhow::bail!("unknown format id {id:?}");
                        }
                        vec![parsed]
                    }
                    None => ALL_FILE_FORMATS.to_vec(),
                };
                let rows: Vec<serde_json::Value> = formats
                    .iter()
                    .map(|format| {
                        let policy = segmentation_policy(*format);
                        serde_json::json!({
                            "format": format.as_str(),
                            "policy": match policy {
                                SegmentationPolicy::EngineEligible { .. } => "engine_eligible",
                                SegmentationPolicy::ParserOwned { .. } => "parser_owned",
                                SegmentationPolicy::NotImportable { .. } => "not_importable",
                            },
                            "reason": policy.reason(),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&rows)?);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use housecat_core::models::SegmentationSettings;

    /// The CLI reports the policy verbatim from the core dispatch; it does not
    /// re-derive or summarise it.
    #[test]
    fn the_policy_listing_covers_every_format_from_the_core_dispatch() {
        assert_eq!(ALL_FILE_FORMATS.len(), 25);
        let eligible: Vec<&str> = ALL_FILE_FORMATS
            .iter()
            .filter(|format| segmentation_policy(**format).is_engine_eligible())
            .map(|format| format.as_str())
            .collect();
        assert_eq!(eligible, ["txt"]);
    }

    /// The headless preview is the same computation the desktop one runs,
    /// because both are `services::segmentation::preview`.
    #[test]
    fn preview_reaches_the_core_service() {
        let settings = SegmentationSettings {
            extra_abbreviations: vec!["Acme".into()],
            ..Default::default()
        };
        let result = preview(&config_for(&settings, "en"), "Acme. ships today. Next.").unwrap();
        assert_eq!(result.boundaries.len(), 2);
    }
}
