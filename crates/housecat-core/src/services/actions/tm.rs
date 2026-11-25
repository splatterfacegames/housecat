//! Translation memories: creating one, filling it from a TMX file, and
//! looking things up in it.

use serde_json::{json, Value};

use super::{
    from_context, language, optional, read, required, storage_failure, to_value, write, Action,
    Args, Context, Db, Failure, ParamKind, Spec, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::db::{Commit, TmRepository};
use crate::models::{TmType, TranslationMemory};
use crate::services::tm_match::{self, ConcordanceQuery, TmMatchError, TmMatchQuery};
use crate::services::bilingual_import::{self, BilingualImportError};
use crate::services::pretranslate::{
    self as pretranslate_service, PreTranslationSettings, PretranslateError,
};
use crate::services::tmx_io::{self, TmxImportOptions, TmxIoError};

const TM: &str = "Translation memory UUID (from tm_list or tm_create)";

fn tm_type_schema() -> Value {
    json!({ "type": "string", "enum": ["project", "master", "client"] })
}

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: Spec {
            id: "tm_create",
            title: "Create a translation memory",
            about: "Create a translation memory and return it with its `id`. `tm_type` is \
                    `project` (the default: a working memory a project can confirm into, once \
                    linked with project_tm_link), `master` (the translator's own corpus, never \
                    exported) or `client` (a memory the client supplied, filled with \
                    tm_import_tmx: quarantined, so a confirm never writes to it, it is never \
                    merged into or exported with the master, and its matches carry \
                    `tm_source: client`). A memory with the same name, languages and type already there is \
                    returned with `changed: false` instead of creating a second one.",
            journey: Some("H-12"),
            writes: true,
            palette: true,
            params: &[
                required("name", ParamKind::Text, "The memory's name"),
                required("source_lang", ParamKind::Text, "Source language code, for example `ja`"),
                required("target_lang", ParamKind::Text, "Target language code, for example `en`"),
                optional("tm_type", ParamKind::Text, "`project` (default), `master` or `client`").schema(tm_type_schema),
            ],
        },
        run: tm_create,
    },
    Action {
        spec: read(
            "tm_list",
            "List translation memories",
            "List every translation memory, each with its `id`, name, type (`master`, \
             `project`, ...), language pair and entry count. Returns a JSON array.",
            "H-12",
            &[],
        ),
        run: tm_list,
    },
    Action {
        spec: write(
            "tm_import_tmx",
            "Import a TMX file into a memory",
            "Import a local TMX file into a translation memory, in one transaction: a file \
             that cannot be read leaves the memory as it was. A unit the memory already holds \
             (same languages, source, target and context) is not added again, so importing \
             the same file twice reports `changed: false`. Returns `tm_id`, `imported` (units \
             added), `skipped` (already there) and `read` (units in the file).",
            "H-12",
            &[
                required("tm_id", ParamKind::Uuid, TM),
                required("file_path", ParamKind::Path, "Path to the local TMX file"),
            ],
        ),
        run: tm_import_tmx,
    },
    Action {
        spec: read(
            "tm_find_matches",
            "Find memory matches for a text",
            "Find translation memory matches for a source text, best first: 102% (the \
             segments before and after match too), 101% (the one before), 100%, then fuzzy \
             down to `threshold`. Searches `tm_ids`, or the project's linked memories when \
             `tm_ids` is left out or empty. With `segment_id`, an exact match stored under a \
             different character or phase comes back as `exact_out_of_voice` at a reduced \
             score. Returns a JSON array of matches.",
            "H-40",
            &[
                required("text", ParamKind::Text, "Source text to match"),
                required("source_lang", ParamKind::Text, "Source language code"),
                required("target_lang", ParamKind::Text, "Target language code"),
                optional("tm_ids", ParamKind::UuidList, "TM UUIDs to search; leave out to search the project's linked memories"),
                from_context("project_id", Context::Project, PROJECT),
                optional("preceding", ParamKind::Text, "Source text of the preceding segment (enables 101%/102%)"),
                optional("following", ParamKind::Text, "Source text of the following segment (enables 102%)"),
                optional("threshold", ParamKind::Integer, "Fuzzy threshold, 0 to 100 (default 75)"),
                optional("segment_id", ParamKind::Uuid, "Optional segment UUID to match in that segment's voice scope. When given, an exact match stored under a different character or phase comes back as `exact_out_of_voice` at a reduced score instead of a clean 100%. Omit it and matching behaves exactly as before."),
            ],
        ),
        run: tm_find_matches,
    },
    Action {
        spec: read(
            "tm_concordance",
            "Search memories for a phrase",
            "Full-text search across translation memories: units whose source or target \
             contains `query`. Returns a JSON array of translation units, at most `limit`.",
            "H-12",
            &[
                required("query", ParamKind::Text, "Search query"),
                required("source_lang", ParamKind::Text, "Source language code"),
                required("target_lang", ParamKind::Text, "Target language code"),
                required("tm_ids", ParamKind::UuidList, "TM UUIDs to search"),
                optional("limit", ParamKind::Integer, "Max results (default 50)"),
            ],
        ),
        run: tm_concordance,
    },
    Action {
        spec: write(
            "tm_import_bilingual",
            "Import a bilingual document into a memory",
            "Import a bilingual document (XLIFF, CSV, PO, XLSX, ...) into a translation memory. \
             One transaction: a failure anywhere leaves the memory exactly as it was. Rows with \
             no source or no translation are skipped, but still count as neighbours, so imported \
             units carry context and can reach 101%/102% later. A unit the memory already holds \
             is not added again, so importing the same document twice reports `changed: \
             false`. Returns `tm_id`, `imported` (units added), `skipped` (already there) and \
             `read` (translated rows in the document).",
            "H-12",
            &[
                required("tm_id", ParamKind::Uuid, TM),
                required("file_path", ParamKind::Path, "Path to the local bilingual document"),
            ],
        ),
        run: tm_import_bilingual,
    },
    Action {
        spec: write(
            "tm_export_tmx",
            "Export a memory as TMX",
            "Export a translation memory to a local TMX file. Master memories cannot be \
             exported. Returns `tm_id`, `exported` (the absolute path) and `units`. Exporting \
             again with nothing new rewrites the same bytes and reports `changed: false`.",
            "H-12",
            &[
                required("tm_id", ParamKind::Uuid, TM),
                required("output_path", ParamKind::Path, "Path for the local TMX file"),
            ],
        ),
        run: tm_export_tmx,
    },
    Action {
        spec: write(
            "pretranslate",
            "Pre-translate from memory",
            "Pre-translate project segments from translation memory matches: each segment \
             whose target is absent (or every unlocked segment, with `only_untranslated: \
             false`) takes the best match from `tm_ids`, or from the project's linked memories \
             when `tm_ids` is left out. An exact match stored in another character's voice is \
             never applied. Returns `total_segments`, `processed_segments`, `exact_matches`, \
             `fuzzy_matches`, `skipped_segments` and `errors`. With `dry_run` the counts say \
             what would be applied and nothing is written.",
            "H-40",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional("tm_ids", ParamKind::UuidList, "TM UUIDs to use; leave out to use the project's linked memories"),
                optional("threshold", ParamKind::Integer, "Fuzzy threshold, 0 to 100 (default 75)"),
                optional("only_untranslated", ParamKind::Boolean, "Skip segments that already have a target (default true)"),
                optional("apply_exact_matches", ParamKind::Boolean, "Apply 100%+ matches (default true)"),
                optional("apply_fuzzy_matches", ParamKind::Boolean, "Apply fuzzy matches above the threshold (default true)"),
                optional("lock", ParamKind::Boolean, "Lock segments after pre-translation"),
                optional("status", ParamKind::Text, "Target status: draft, translated, reviewed (default draft)"),
            ],
        ),
        run: pretranslate,
    },
];

fn tm_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let name = args.text("name").unwrap_or_default();
    let source = language(args, "source_lang")?;
    let target = language(args, "target_lang")?;
    let tm_type = match args.text("tm_type").unwrap_or("project") {
        "project" => TmType::Project,
        "master" => TmType::Master,
        "client" => TmType::Client,
        other => {
            return Err(Failure::new(
                format!("`{other}` is not a kind of translation memory this action creates."),
                "Pass `tm_type` as `project`, `master` or `client`, or leave it out for `project`.",
            ))
        }
    };
    let repo = TmRepository::new(db);
    let existing = repo.list_tms().map_err(storage_failure)?.into_iter().find(|tm| {
        tm.name == name && tm.tm_type == tm_type && tm.source_lang == source && tm.target_lang == target
    });
    if let Some(tm) = existing {
        return Ok(json!({ "tm": to_value(&tm)?, "id": tm.id, "changed": false }));
    }
    let mut tm = TranslationMemory::new_master(name.to_string(), source, target);
    tm.tm_type = tm_type;
    if args.dry_run {
        return Ok(json!({ "would_create": {
            "name": tm.name, "tm_type": tm.tm_type,
            "source_lang": tm.source_lang, "target_lang": tm.target_lang,
        }}));
    }
    repo.create_tm(&tm).map_err(storage_failure)?;
    Ok(json!({ "tm": to_value(&tm)?, "id": tm.id, "changed": true }))
}

fn tm_list(db: &Db, _args: &Args<'_>) -> Result<Value, Failure> {
    to_value(&TmRepository::new(db).list_tms().map_err(storage_failure)?)
}

fn tm_import_tmx(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let tm_id = args.uuid("tm_id");
    let report = tmx_io::import_tmx_with(
        db,
        tm_id,
        &args.path("file_path"),
        None,
        TmxImportOptions { commit: Commit::for_dry_run(args.dry_run), skip_existing: true },
    )
    .map_err(|error| {
        let next = match &error {
            TmxIoError::TmNotFound => {
                "List memories with tm_list, or create one with tm_create, and pass its id as `tm_id`."
            }
            TmxIoError::Parser(_) => {
                "Check that `file_path` is a complete TMX file that exists and can be read; nothing was imported."
            }
            _ => NEXT_RETRY,
        };
        Failure::new(format!("{error}."), next)
    })?;
    Ok(json!({
        "tm_id": tm_id,
        "imported": report.imported,
        "skipped": report.skipped,
        "read": report.read,
        "changed": report.imported > 0,
    }))
}

fn match_failure(error: TmMatchError) -> Failure {
    let next = match &error {
        TmMatchError::Language(_) => {
            "Pass `source_lang` and `target_lang` as BCP 47 codes such as `ja`, `en` or `en-US`."
        }
        TmMatchError::InvalidId(_) => "Pass ids as UUIDs: tm_list lists the memories.",
        _ => "Check that every id in `tm_ids` is a memory tm_list shows and that `project_id` is a project, then try again.",
    };
    Failure::new(format!("{error}."), next)
}

fn id_strings(args: &Args<'_>, name: &str) -> Vec<String> {
    args.uuid_list(name).unwrap_or_default().iter().map(ToString::to_string).collect()
}

fn tm_find_matches(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let threshold = args.integer_in("threshold", 0, 100)?.map(|value| value as u8);
    if crate::db::ProjectRepository::new(db)
        .get_project(&project_id)
        .map_err(storage_failure)?
        .is_none()
    {
        return Err(Failure::new(format!("There is no project {project_id}."), NEXT_PROJECT));
    }
    let query = TmMatchQuery {
        source_text: args.text("text").unwrap_or_default().to_string(),
        source_lang: args.text("source_lang").unwrap_or_default().to_string(),
        target_lang: args.text("target_lang").unwrap_or_default().to_string(),
        tm_ids: id_strings(args, "tm_ids"),
        project_id: project_id.to_string(),
        preceding_source: args.text("preceding").map(str::to_string),
        following_source: args.text("following").map(str::to_string),
        fuzzy_threshold: threshold,
        // Optional, and absent by default: a query carrying neither of these
        // returns before the engine touches voice at all.
        segment_id: args.opt_uuid("segment_id").map(|id| id.to_string()),
        voice_scope: None,
    };
    to_value(&tm_match::find_matches(db, &query).map_err(match_failure)?)
}

fn tm_concordance(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let limit = args.integer_in("limit", 1, 10_000)?.map(|value| value as usize);
    let query = ConcordanceQuery {
        query: args.text("query").unwrap_or_default().to_string(),
        source_lang: args.text("source_lang").unwrap_or_default().to_string(),
        target_lang: args.text("target_lang").unwrap_or_default().to_string(),
        tm_ids: id_strings(args, "tm_ids"),
        limit,
    };
    to_value(&tm_match::concordance_search(db, &query).map_err(match_failure)?)
}

fn tm_import_bilingual(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let tm_id = args.uuid("tm_id");
    let report = bilingual_import::import_bilingual_to_tm_with(
        db,
        tm_id,
        &args.path("file_path"),
        None,
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(|error| {
        let next = match &error {
            BilingualImportError::TmNotFound => {
                "List memories with tm_list, or create one with tm_create, and pass its id as `tm_id`."
            }
            BilingualImportError::Parser(_) => {
                "Check that `file_path` is a bilingual document HouseCat reads (XLIFF, CSV, PO, XLSX, ...) that exists and is complete; nothing was imported."
            }
            BilingualImportError::NothingToImport => {
                "The document has no row with both a source and a translation. Import a translated document; a source-only file goes into a project with file_import."
            }
            _ => NEXT_RETRY,
        };
        Failure::new(format!("{error}."), next)
    })?;
    Ok(json!({
        "tm_id": tm_id,
        "imported": report.imported,
        "skipped": report.skipped,
        "read": report.read,
        "changed": report.imported > 0,
    }))
}

fn tm_export_tmx(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let tm_id = args.uuid("tm_id");
    let out = args.path("output_path");
    let before = std::fs::read(&out).ok();
    let units = tmx_io::export_tmx_with(db, tm_id, &out, Commit::for_dry_run(args.dry_run))
        .map_err(|error| {
            let next = match &error {
                TmxIoError::TmNotFound => {
                    "List memories with tm_list and pass one of those ids as `tm_id`."
                }
                TmxIoError::ExportForbidden => {
                    "A master memory is the translator's own corpus and is never exported. Export a `project` memory instead (tm_list shows each memory's type)."
                }
                TmxIoError::Output(_) => {
                    "Pass as `output_path` a file in a folder that exists and can be written to."
                }
                _ => NEXT_RETRY,
            };
            Failure::new(format!("{error}."), next)
        })?;
    if args.dry_run {
        return Ok(json!({
            "tm_id": tm_id,
            "exported": out,
            "units": units,
            "would_export": true,
            "exists": before.is_some(),
        }));
    }
    let after = std::fs::read(&out).ok();
    Ok(json!({ "tm_id": tm_id, "exported": out, "units": units, "changed": before != after }))
}

fn pretranslate(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let defaults = PreTranslationSettings::default();
    let status = args.text("status").unwrap_or(&defaults.target_status);
    if !["draft", "translated", "reviewed"].contains(&status) {
        return Err(Failure::new(
            format!("`{status}` is not a status pre-translation sets."),
            "Pass `status` as draft, translated or reviewed, or leave it out for draft.",
        ));
    }
    let settings = PreTranslationSettings {
        tm_threshold: args
            .integer_in("threshold", 0, 100)?
            .map_or(defaults.tm_threshold, |value| value as u8),
        apply_exact_matches: args.boolean("apply_exact_matches").unwrap_or(defaults.apply_exact_matches),
        apply_fuzzy_matches: args.boolean("apply_fuzzy_matches").unwrap_or(defaults.apply_fuzzy_matches),
        // MT fallback is not wired into the service yet; keep it off so the
        // reported counts stay honest.
        apply_mt: false,
        mt_provider: None,
        only_untranslated: args.boolean("only_untranslated").unwrap_or(defaults.only_untranslated),
        lock_after: args.boolean("lock").unwrap_or(defaults.lock_after),
        target_status: status.to_string(),
    };
    let tm_ids = args.uuid_list("tm_ids").unwrap_or_default();
    let result = pretranslate_service::pretranslate_project_with(
        db,
        project_id,
        &tm_ids,
        &settings,
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(|error| {
        let next = match &error {
            PretranslateError::ProjectNotFound => NEXT_PROJECT,
            _ => "Check that every id in `tm_ids` is a memory tm_list shows, then try again.",
        };
        Failure::new(format!("{error}."), next)
    })?;
    let changed = result.processed_segments > 0;
    let mut value = super::object(to_value(&result)?);
    if args.dry_run {
        value.insert("would_change".into(), json!(changed));
    }
    value.insert("changed".into(), json!(changed));
    Ok(Value::Object(value))
}
