//! Obsidian vault interop actions (requirement #7).

use serde_json::Value;

use super::{
    from_context, optional, required, to_value, write, Action, Args, Context, Db, Failure,
    ParamKind, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::services::obsidian::{self, ObsidianError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "obsidian_export",
            "Export project reference vault to Obsidian",
            "Export a browsable Obsidian reference vault for this project into `output_dir`: \
             `Characters/` (character phases & voice cards with YAML frontmatter and optional \
             project examples), `Glossary/` (linked glossary terms with source/target/status/ \
             notes), and `Notes/` (segment and Byron kit translator notes with `[[wikilinks]]`). \
             Never exports Master TM and never writes into any `.byron` folder. Repeating an \
             unchanged export reports `changed: false`. Returns file and item counts.",
            "H-38",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required(
                    "output_dir",
                    ParamKind::Path,
                    "Destination folder for the Obsidian vault (must not be inside any `.byron` folder)",
                ),
                optional(
                    "include_examples",
                    ParamKind::Boolean,
                    "Include translated project lines on character notes (default true; never exports Master TM)",
                ),
                optional(
                    "overwrite",
                    ParamKind::Boolean,
                    "Replace pre-existing non-HouseCat notes at generated paths (default false)",
                ),
            ],
        ),
        run: obsidian_export,
    },
    Action {
        spec: write(
            "obsidian_import",
            "Import glossary terms and character notes from Obsidian",
            "Import Obsidian Markdown (`.md`) notes with YAML frontmatter from `vault_dir` into \
             project glossary entries (`type: glossary_term` or `source_term`) and/or character \
             cards (`type: character_card` or `name`). Idempotent: existing identical entries and \
             unchanged cards are skipped (`changed: false`). Returns imported/updated/skipped \
             counts.",
            "H-38",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required(
                    "vault_dir",
                    ParamKind::Path,
                    "Path to an Obsidian vault folder or single `.md` note to import",
                ),
                optional(
                    "glossary_id",
                    ParamKind::Uuid,
                    "Target glossary UUID for imported terms (defaults to the project's first linked glossary or creates one)",
                ),
            ],
        ),
        run: obsidian_import,
    },
];

fn obsidian_failure(error: ObsidianError) -> Failure {
    let next = match &error {
        ObsidianError::ProjectNotFound(_) => NEXT_PROJECT,
        ObsidianError::ByronGuard(_) => {
            "Choose an `output_dir` outside every `.byron` folder and imported kit folder."
        }
        ObsidianError::PathMissing(_) => {
            "Check that `vault_dir` exists and contains `.md` files with YAML frontmatter, then try again."
        }
        ObsidianError::GlossaryNotFound(_) => {
            "List glossaries with glossary_list and pass a valid `glossary_id`, or leave it out."
        }
        ObsidianError::Yaml { .. } => {
            "Fix the invalid YAML frontmatter in the named Markdown file and run obsidian_import again."
        }
        ObsidianError::ExistingNoteProtected(_) => {
            "Choose a fresh `output_dir`, or pass `overwrite: true` if you want to replace existing non-HouseCat notes."
        }
        ObsidianError::SymlinkDestination(_) => {
            "Choose a real directory without symlinks as `output_dir`."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn obsidian_export(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let output_dir = args.path("output_dir");
    let include_examples = args.boolean("include_examples").unwrap_or(true);
    let overwrite = args.boolean("overwrite").unwrap_or(false);
    let report = obsidian::export_obsidian_vault(
        db,
        project_id,
        &output_dir,
        include_examples,
        overwrite,
        args.dry_run,
    )
    .map_err(obsidian_failure)?;
    to_value(&report)
}

fn obsidian_import(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let vault_dir = args.path("vault_dir");
    let glossary_id = args.opt_uuid("glossary_id");
    let report =
        obsidian::import_obsidian_vault(db, project_id, &vault_dir, glossary_id, args.dry_run)
            .map_err(obsidian_failure)?;
    to_value(&report)
}
