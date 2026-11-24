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
use crate::services::tmx_io::{self, TmxImportOptions, TmxIoError};

const TM: &str = "Translation memory UUID (from tm_list or tm_create)";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: Spec {
            id: "tm_create",
            title: "Create a translation memory",
            about: "Create a translation memory and return it with its `id`. `tm_type` is \
                    `project` (the default: a working memory a project can confirm into, once \
                    linked with project_tm_link) or `master` (the translator's own corpus, never \
                    exported). A memory with the same name, languages and type already there is \
                    returned with `changed: false` instead of creating a second one.",
            journey: Some("H-12"),
            writes: true,
            palette: true,
            params: &[
                required("name", ParamKind::Text, "The memory's name"),
                required("source_lang", ParamKind::Text, "Source language code, for example `ja`"),
                required("target_lang", ParamKind::Text, "Target language code, for example `en`"),
                optional("tm_type", ParamKind::Text, "`project` (default) or `master`"),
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
];

fn tm_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let name = args.text("name").unwrap_or_default();
    let source = language(args, "source_lang")?;
    let target = language(args, "target_lang")?;
    let tm_type = match args.text("tm_type").unwrap_or("project") {
        "project" => TmType::Project,
        "master" => TmType::Master,
        other => {
            return Err(Failure::new(
                format!("`{other}` is not a kind of translation memory this action creates."),
                "Pass `tm_type` as `project` or `master`, or leave it out for `project`.",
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
