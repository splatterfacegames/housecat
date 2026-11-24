//! Glossaries: creating one, filling it from a TBX file, reading it, and
//! recognising a project's terms in a text.

use serde_json::{json, Value};

use super::{
    from_context, language, optional, read, required, storage_failure, to_value, write, Action,
    Args, Context, Db, Failure, ParamKind, Spec, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::db::{Commit, GlossaryRepository};
use crate::models::Glossary;
use crate::services::glossary_io::{self, TbxImportOptions, TbxIoError};
use crate::services::terminology::{self, TerminologyServiceError};

const GLOSSARY: &str = "Glossary UUID (from glossary_list or glossary_create)";
const NEXT_GLOSSARY: &str = "List glossaries with glossary_list, or create one with \
                             glossary_create, and pass its id as `glossary_id`.";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: Spec {
            id: "glossary_create",
            title: "Create a glossary",
            about: "Create an empty glossary and return it with its `id`; fill it with \
                    glossary_import_tbx and attach it with project_glossary_link. A glossary \
                    with the same name and languages already there is returned with \
                    `changed: false` instead of creating a second one.",
            journey: Some("H-15"),
            writes: true,
            palette: true,
            params: &[
                required("name", ParamKind::Text, "The glossary's name"),
                required("source_lang", ParamKind::Text, "Source language code, for example `ja`"),
                required("target_lang", ParamKind::Text, "Target language code, for example `en`"),
            ],
        },
        run: glossary_create,
    },
    Action {
        spec: read(
            "glossary_list",
            "List glossaries",
            "List every glossary, each with its `id`, name, language pair and entry count. \
             Returns a JSON array.",
            "H-15",
            &[],
        ),
        run: glossary_list,
    },
    Action {
        spec: read(
            "glossary_entries",
            "List a glossary's entries",
            "List the entries of one glossary: source and target term, status, synonyms, \
             forbidden terms and notes. Returns a JSON array.",
            "H-15",
            &[required("glossary_id", ParamKind::Uuid, GLOSSARY)],
        ),
        run: glossary_entries,
    },
    Action {
        spec: read(
            "glossary_match",
            "Recognise glossary terms in a text",
            "Recognise a project's approved glossary terms in a source text, each with the \
             span it was found at and the translation the glossary asks for. With `target`, \
             also reports which of those terms the target uses, misses or renders with a \
             forbidden form. Uses the glossaries linked to the project.",
            "H-40",
            &[
                required("text", ParamKind::Text, "Source text to recognize terms in"),
                optional("target", ParamKind::Text, "Optional target text, for target-side hits"),
                from_context("project_id", Context::Project, PROJECT),
            ],
        ),
        run: glossary_match,
    },
    Action {
        spec: write(
            "glossary_import_tbx",
            "Import a TBX file into a glossary",
            "Import a local TBX file into a glossary, in one transaction: a file that cannot \
             be read leaves the glossary as it was. An entry the glossary already holds (same \
             terms and descriptive fields) is not added again, so importing the same file \
             twice reports `changed: false`. Returns `glossary_id`, `imported` (entries \
             added), `skipped` (already there) and `read` (entries in the file).",
            "H-15",
            &[
                required("glossary_id", ParamKind::Uuid, GLOSSARY),
                required("file_path", ParamKind::Path, "Path to the local TBX file"),
            ],
        ),
        run: glossary_import_tbx,
    },
    Action {
        spec: write(
            "glossary_export_tbx",
            "Export a glossary as TBX",
            "Export a glossary to a local TBX file. Returns `glossary_id`, `exported` (the \
             absolute path) and `entries`. Exporting again with nothing new rewrites the same \
             bytes and reports `changed: false`.",
            "H-15",
            &[
                required("glossary_id", ParamKind::Uuid, GLOSSARY),
                required("output_path", ParamKind::Path, "Path for the local TBX file"),
            ],
        ),
        run: glossary_export_tbx,
    },
];

fn glossary_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let name = args.text("name").unwrap_or_default();
    let source = language(args, "source_lang")?;
    let target = language(args, "target_lang")?;
    let repo = GlossaryRepository::new(db);
    let existing = repo
        .list_glossaries()
        .map_err(storage_failure)?
        .into_iter()
        .find(|glossary| {
            glossary.name == name && glossary.source_lang == source && glossary.target_lang == target
        });
    if let Some(glossary) = existing {
        return Ok(json!({ "glossary": to_value(&glossary)?, "id": glossary.id, "changed": false }));
    }
    let glossary = Glossary::new(name.to_string(), source, target);
    if args.dry_run {
        return Ok(json!({ "would_create": {
            "name": glossary.name,
            "source_lang": glossary.source_lang, "target_lang": glossary.target_lang,
        }}));
    }
    repo.create_glossary(&glossary).map_err(storage_failure)?;
    Ok(json!({ "glossary": to_value(&glossary)?, "id": glossary.id, "changed": true }))
}

fn glossary_list(db: &Db, _args: &Args<'_>) -> Result<Value, Failure> {
    to_value(&GlossaryRepository::new(db).list_glossaries().map_err(storage_failure)?)
}

fn glossary_entries(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let id = args.uuid("glossary_id");
    let repo = GlossaryRepository::new(db);
    if repo.get_glossary(&id).map_err(storage_failure)?.is_none() {
        return Err(Failure::new(format!("There is no glossary {id}."), NEXT_GLOSSARY));
    }
    to_value(&repo.list_entries(&id).map_err(storage_failure)?)
}

fn glossary_match(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let recognized = terminology::recognize_project_text(
        db,
        &args.uuid("project_id"),
        args.text("text").unwrap_or_default(),
        args.text("target"),
    )
    .map_err(|error| {
        let next = match &error {
            TerminologyServiceError::MissingProject(_) => NEXT_PROJECT,
            TerminologyServiceError::MissingSelectedGlossary(_)
            | TerminologyServiceError::IncompatibleSelectedGlossary { .. } => {
                "See the project's glossaries with project_glossary_links; unlink the one named \
                 here with project_glossary_unlink, or link one in the project's languages \
                 with project_glossary_link."
            }
            _ => NEXT_RETRY,
        };
        Failure::new(format!("{error}."), next)
    })?;
    to_value(&recognized)
}

fn glossary_import_tbx(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let glossary_id = args.uuid("glossary_id");
    let report = glossary_io::import_tbx_with(
        db,
        glossary_id,
        &args.path("file_path"),
        TbxImportOptions { commit: Commit::for_dry_run(args.dry_run), skip_existing: true },
    )
    .map_err(|error| {
        let next = match &error {
            TbxIoError::GlossaryNotFound => NEXT_GLOSSARY,
            TbxIoError::Parser(_) => {
                "Check that `file_path` is a complete TBX file that exists and can be read; nothing was imported."
            }
            _ => NEXT_RETRY,
        };
        Failure::new(format!("{error}."), next)
    })?;
    Ok(json!({
        "glossary_id": glossary_id,
        "imported": report.imported,
        "skipped": report.skipped,
        "read": report.read,
        "changed": report.imported > 0,
    }))
}

fn glossary_export_tbx(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let glossary_id = args.uuid("glossary_id");
    let out = args.path("output_path");
    let before = std::fs::read(&out).ok();
    let entries =
        glossary_io::export_tbx_with(db, glossary_id, &out, Commit::for_dry_run(args.dry_run))
            .map_err(|error| {
                let next = match &error {
                    TbxIoError::GlossaryNotFound => NEXT_GLOSSARY,
                    TbxIoError::Output(_) => {
                        "Pass as `output_path` a file in a folder that exists and can be written to."
                    }
                    _ => NEXT_RETRY,
                };
                Failure::new(format!("{error}."), next)
            })?;
    if args.dry_run {
        return Ok(json!({
            "glossary_id": glossary_id,
            "exported": out,
            "entries": entries,
            "would_export": true,
            "exists": before.is_some(),
        }));
    }
    let after = std::fs::read(&out).ok();
    Ok(json!({
        "glossary_id": glossary_id,
        "exported": out,
        "entries": entries,
        "changed": before != after,
    }))
}
