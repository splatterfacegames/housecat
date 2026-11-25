//! Character cards (journey H-19): a card per character, a revision per
//! save, and an export other card tools read back.
//!
//! These sit on the SillyTavern card model in the database
//! (`services::cards`), the cards of the Characters view. Since schema 11 a
//! card is the editable sheet of a narrative character's phase (`voice_*`,
//! `services::character`): every card carries `character_id` and
//! `phase_id`, and a new card gets a character of its own, keyed from its id.
//!
//! Speaker mapping (journey H-20): `speaker_list`, `speaker_map` and
//! `speaker_unmap`. A tag reaches a card only through the voice model
//! (tag -> alias -> character -> phase -> that phase's card,
//! `db::card_sheet::card_for_speaker_on`); mapping a tag writes a project
//! alias of the card's character, and nothing edits a line.
//!
//! `character_list` and `character_get` are older names for `card_list` and
//! `card_get`. They used to read card files kept in the project folder, a
//! third store nothing else looked at; they read the database cards now, and
//! `card_migrate_files` (run by the first read of a project's cards) brings
//! those files in.

use serde_json::{json, Map, Value};
use uuid::Uuid;

use super::{
    from_context, optional, optional_from_context, read, required, to_value,
    write, Action, Args, Context, Db, Failure, ParamKind, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::models::{CharacterCard, CharacterCardRevision};
use crate::services::cards::{
    self, CardEdit, CardServiceError, ExportFormat, ExportMode, Fidelity, Store,
};

const CARD: &str = "The card's UUID (from card_list, card_create or card_import)";
const NEXT_CARD: &str = "List the project's cards with card_list and pass one of those ids as `card_id`.";

fn format_schema() -> Value {
    json!({ "type": "string", "enum": ["json", "png"] })
}

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "card_list",
            "List SillyTavern character cards",
            "List the character cards a project owns or was given, by name. Returns `count` \
             and `cards`, each with its `id`, `name`, `revision`, `modified_at`, how it came in \
             (`origin`: `json`, `png` or `created`) and `kept` (what it holds that HouseCat \
             does not use and writes back untouched).",
            "H-19",
            &[from_context("project_id", Context::Project, PROJECT)],
        )
        .for_programs(),
        run: card_list,
    },
    Action {
        spec: read(
            "card_get",
            "Show a character card",
            "Return one character card: its `id`, `revision`, `origin`, `kept`, `avatar_path` \
             and `fields` (every field of the card HouseCat edits, by its SillyTavern name).",
            "H-19",
            &[required("card_id", ParamKind::Uuid, CARD)],
        )
        .for_programs(),
        run: card_get,
    },
    Action {
        spec: write(
            "card_create",
            "New character card",
            "Create an empty character card named `name` in a project and return it with its \
             `id` at revision 1. A card of exactly that name the project already owns is \
             returned with `changed: false` instead of a second one.",
            "H-19",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("name", ParamKind::Text, "The character's name"),
            ],
        ),
        run: card_create,
    },
    Action {
        spec: write(
            "card_import",
            "Import a character card",
            "Import a SillyTavern character card (V1, V2 or V3) from a `.json` file or a card \
             `.png` and return it with its `id` at revision 1. Fields HouseCat does not use \
             (extensions, a character book, unknown keys) are kept and written back by \
             card_export. The file stays where it is; a PNG card's file becomes the card's \
             avatar. A file with the same bytes as one this project already imported returns \
             that card with `changed: false`, even if the card has been edited since \
             (`revision` says so).",
            "H-19",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("path", ParamKind::Path, "Path to the card file, `.json` or `.png`").aliases(&["file_path"]),
            ],
        ),
        run: card_import,
    },
    Action {
        spec: write(
            "card_save",
            "Save a character card",
            "Change fields of a character card and save it as a new revision with an optional \
             `note`. Only the fields given change; everything else, known or not, is kept. \
             Returns the card's new `revision`, `changed_fields` and `stale_segment_count` \
             (translated lines of this character that predate the revision; nothing is done \
             to them). A call that changes nothing makes no revision and reports \
             `changed: false`. `alternate_greetings` and the character book are not editable \
             here.",
            "H-19",
            &[
                required("card_id", ParamKind::Uuid, CARD),
                optional_from_context("project_id", Context::Project, "The project the card is edited from; defaults to the project that owns it"),
                optional("name", ParamKind::Text, "The character's name"),
                optional("description", ParamKind::AnyText, "Who they are"),
                optional("personality", ParamKind::AnyText, "How they speak and behave"),
                optional("scenario", ParamKind::AnyText, "The situation they are in"),
                optional("first_mes", ParamKind::AnyText, "Their first message"),
                optional("mes_example", ParamKind::AnyText, "Example lines of dialogue"),
                optional("creator_notes", ParamKind::AnyText, "Notes for translators"),
                optional("system_prompt", ParamKind::AnyText, "Text put before this character's lines when they go to a model"),
                optional("post_history_instructions", ParamKind::AnyText, "Instructions placed after the history"),
                optional("creator", ParamKind::AnyText, "Who made the card"),
                optional("character_version", ParamKind::AnyText, "The card's own version label"),
                optional("tags", ParamKind::TextList, "The card's tags; an empty list clears them"),
                optional("note", ParamKind::Text, "A short note saved with the revision"),
            ],
        )
        .for_programs(),
        run: card_save,
    },
    Action {
        spec: read(
            "card_revision_list",
            "List a card's revisions",
            "List the saved revisions of a character card, newest first. Returns `count` and \
             `revisions`, each with its `revision` number, `note` and `created_at`.",
            "H-19",
            &[required("card_id", ParamKind::Uuid, CARD)],
        )
        .for_programs(),
        run: card_revision_list,
    },
    Action {
        spec: read(
            "card_revision_compare",
            "Compare two revisions of a card",
            "Compare two revisions of a character card field by field. Returns `count` and \
             `differences`, each with the `field`, its value `before` (in revision `from`) and \
             `after` (in revision `to`); a side the field is absent from is null.",
            "H-19",
            &[
                required("card_id", ParamKind::Uuid, CARD),
                required("from", ParamKind::Integer, "The earlier revision number"),
                required("to", ParamKind::Integer, "The later revision number"),
            ],
        )
        .for_programs(),
        run: card_revision_compare,
    },
    Action {
        spec: write(
            "card_export",
            "Export a character card",
            "Write a character card to `output_path` as SillyTavern JSON or as a card PNG \
             (`format`, by default from the path's extension). Returns the absolute `path`, \
             `bytes`, `kept` and `fidelity`: `as_imported` (the imported file byte for byte: \
             a card not edited since its import), `edited_in_place` (the imported JSON with \
             only the edited values replaced), `image_kept` (a PNG whose card chunks were \
             rewritten and every other chunk copied through) or `housecat_layout` (HouseCat's \
             V2 JSON: every value kept, for a card made here or imported from a PNG). A PNG \
             needs the card's avatar to be a PNG file. Writing the same bytes again reports \
             `changed: false`.",
            "H-19",
            &[
                required("card_id", ParamKind::Uuid, CARD),
                required("output_path", ParamKind::Path, "The file to write").aliases(&["out"]),
                optional("format", ParamKind::Text, "`json` or `png`; defaults to `png` for a path ending in .png, otherwise `json`")
                    .schema(format_schema),
            ],
        )
        .for_programs(),
        run: card_export,
    },
    Action {
        spec: write(
            "card_migrate_files",
            "Bring in card files from the project folder",
            "Bring the character card files older builds kept in a project's folder \
             (`.housecat/characters/**/*.json`) into the database cards, so that the app, \
             the command line and these tools show the same characters. The files are read \
             and never changed or deleted. A file whose card the database already holds is \
             not imported again: one that was migrated before (the card records the file's \
             short id). A card that only has the same name is not taken to be the file's \
             character: the file becomes its own card and its entry names the other in \
             `same_name_as`. Returns `folder`, `found`, \
             `imported`, `already_present` and `unreadable`, each file with the `card_id` it \
             became or matched; what was done is also recorded with the project. The first \
             read of a project's cards runs this once by itself, so calling it is only \
             needed after adding files by hand. Safe to repeat.",
            "H-19",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: card_migrate_files,
    },
    Action {
        spec: read(
            "speaker_list",
            "List speakers and their cards",
            "List the speaker tags found in a project's lines, most lines first. Each has \
             `speaker`, `segment_count`, `character_id` (the narrative character the tag \
             resolves to through an alias, or null) and `card_id` (that character's card for \
             the phase the project reads it in, or null). Returns `count` and `speakers`.",
            "H-20",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: speaker_list,
    },
    Action {
        spec: write(
            "speaker_map",
            "Map a speaker to a card",
            "Map a speaker tag to a character card in a project: the tag becomes a project \
             alias of the card's narrative character, so its lines resolve to that \
             character's phase card. The mapping persists; no line or translation is edited. \
             A tag already mapped to the card's character reports `changed: false`; one \
             mapped to another character in this project is re-pointed. Returns `speaker`, \
             `card_id`, `character_id`, `resolved_card_id` (what the tag now resolves to) \
             and `changed`.",
            "H-20",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("speaker", ParamKind::Text, "The speaker tag, as speaker_list shows it"),
                required("card_id", ParamKind::Uuid, CARD),
            ],
        ),
        run: speaker_map,
    },
    Action {
        spec: write(
            "speaker_unmap",
            "Unmap a speaker",
            "Remove a speaker tag's mapping in a project (its project alias). A global alias of \
             the tag, which applies in every project, is not removed; \
             `still_resolves_to_character_id` says so. Returns `speaker`, `changed` (false when \
             the tag had no project mapping) and `still_resolves_to_character_id`.",
            "H-20",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("speaker", ParamKind::Text, "The speaker tag, as speaker_list shows it"),
            ],
        ),
        run: speaker_unmap,
    },
    Action {
        spec: read(
            "character_list",
            "List character cards (older name)",
            "The older name for card_list: list the character cards of a project, the same \
             cards the Characters view shows. Name the project with `project_id`, or with \
             `project_path` (its folder). Returns what card_list returns: `count` and \
             `cards`. (It used to return a bare array of the card files in the project \
             folder; those files are brought into the database the first time a project's \
             cards are read. For narrative characters and phases, see voice_list_characters.)",
            "H-19",
            &[
                optional("project_path", ParamKind::Path, "The project's folder, instead of `project_id`").aliases(&["path"]),
                optional_from_context("project_id", Context::Project, PROJECT),
            ],
        )
        .for_programs(),
        run: character_list,
    },
    Action {
        spec: read(
            "character_get",
            "Show a character card (older name)",
            "The older name for card_get: return one character card of a project, the same \
             card the Characters view shows. `id` is the card's UUID, or the short id the \
             card had as a file in the project folder, or the first eight characters of its \
             UUID. Name the project with `project_id` or `project_path`. Returns what \
             card_get returns: `id`, `revision`, `origin`, `kept`, `avatar_path` and `fields`.",
            "H-19",
            &[
                required("id", ParamKind::Text, "The card's UUID or short id (from character_list or card_list)"),
                optional("project_path", ParamKind::Path, "The project's folder, instead of `project_id`").aliases(&["path"]),
                optional_from_context("project_id", Context::Project, PROJECT),
            ],
        )
        .for_programs(),
        run: character_get,
    },
];

fn card_failure(error: CardServiceError) -> Failure {
    let next = match &error {
        CardServiceError::ProjectNotFound(_) => NEXT_PROJECT,
        CardServiceError::CardNotFound(_) => NEXT_CARD,
        CardServiceError::NotInProject => {
            "Pass the `project_id` of a project that owns or was given the card, or leave `project_id` out to use its owner."
        }
        CardServiceError::NoName => "Pass a `name` that is not blank.",
        CardServiceError::Read { .. } => {
            "Check that `path` names a file that exists and can be read, then call card_import again."
        }
        CardServiceError::Write { .. } => {
            "Pass an `output_path` in a folder that exists and can be written to, then call card_export again."
        }
        CardServiceError::NotUtf8 | CardServiceError::Card(_) => {
            "Check that the file is a SillyTavern character card: UTF-8 JSON with a `name`, or a PNG that holds one."
        }
        CardServiceError::NoAvatar | CardServiceError::AvatarNotPng(_) => {
            "Export it with `format: \"json\"`. A PNG export needs a card imported from a card PNG, whose file is its avatar."
        }
        CardServiceError::AvatarUnreadable { .. } => {
            "Put the image back at that path, or export the card with `format: \"json\"`."
        }
        CardServiceError::RevisionNotFound { .. } => {
            "List the card's revisions with card_revision_list and pass two of those numbers as `from` and `to`."
        }
        CardServiceError::Database(_) => NEXT_RETRY,
    };
    Failure::new(format!("{}.", error.to_string().trim_end_matches('.')), next)
}

fn store(args: &Args<'_>) -> Store {
    if args.dry_run { Store::Preview } else { Store::Write }
}

fn origin(card: &CharacterCard) -> String {
    cards::import_record(&card.data).map_or_else(|| "created".to_string(), |record| record.format)
}

/// A card as a list shows it.
fn summary(card: &CharacterCard) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), json!(card.id));
    out.insert("card_id".into(), json!(card.id));
    out.insert("project_id".into(), json!(card.project_id));
    out.insert("character_id".into(), json!(card.character_id));
    out.insert("phase_id".into(), json!(card.phase_id));
    out.insert("name".into(), json!(card.data.name));
    out.insert("revision".into(), json!(card.revision));
    out.insert("created_at".into(), json!(card.created_at));
    out.insert("modified_at".into(), json!(card.modified_at));
    out.insert("origin".into(), json!(origin(card)));
    out.insert("avatar_path".into(), json!(card.avatar_path));
    out.insert("kept".into(), json!(cards::kept_as_imported(&card.data)));
    out
}

/// A card with the fields HouseCat edits.
fn detail(card: &CharacterCard) -> Map<String, Value> {
    let mut out = summary(card);
    let all = cards::portable_fields(&card.data);
    let mut fields = Map::new();
    for name in CardEdit::TEXT_FIELDS.iter().chain(&["tags", "alternate_greetings"]) {
        fields.insert((*name).to_string(), all.get(*name).cloned().unwrap_or(Value::Null));
    }
    out.insert("fields".into(), Value::Object(fields));
    out
}

fn card_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let found = cards::list_cards(db, &args.uuid("project_id")).map_err(card_failure)?;
    let listed: Vec<Value> = found.iter().map(|card| Value::Object(summary(card))).collect();
    Ok(json!({ "count": listed.len(), "cards": listed }))
}

fn card_get(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let card = cards::get_card(db, &args.uuid("card_id")).map_err(card_failure)?;
    Ok(Value::Object(detail(&card)))
}

fn card_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let outcome = cards::create_card(
        db,
        &args.uuid("project_id"),
        args.text("name").unwrap_or_default(),
        true,
        store(args),
    )
    .map_err(card_failure)?;
    let mut out = detail(&outcome.card);
    if args.dry_run && outcome.created {
        // The id in a preview names nothing: no card was stored.
        out.insert("id".into(), Value::Null);
        out.insert("card_id".into(), Value::Null);
    }
    if args.dry_run {
        out.insert("would_create".into(), json!(outcome.created));
    }
    out.insert("changed".into(), json!(outcome.created));
    Ok(Value::Object(out))
}

fn card_import(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let path = args.path("path");
    let outcome = cards::import_card(db, &args.uuid("project_id"), &path, true, store(args))
        .map_err(card_failure)?;
    let mut out = detail(&outcome.card);
    out.insert("path".into(), json!(path));
    if args.dry_run && outcome.created {
        out.insert("id".into(), Value::Null);
        out.insert("card_id".into(), Value::Null);
    }
    if args.dry_run {
        out.insert("would_import".into(), json!(outcome.created));
    }
    out.insert("changed".into(), json!(outcome.created));
    Ok(Value::Object(out))
}

fn card_save(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let mut edit = CardEdit::default();
    for field in CardEdit::TEXT_FIELDS {
        if let Some(value) = args.text(field) {
            edit.set_text(field, value.to_string());
        }
    }
    edit.tags = args.values.get("tags").and_then(Value::as_array).map(|items| {
        items.iter().filter_map(Value::as_str).map(|tag| tag.trim().to_string()).collect()
    });
    let project_id: Option<Uuid> = args.opt_uuid("project_id");
    let outcome = cards::edit_card(
        db,
        project_id.as_ref(),
        &args.uuid("card_id"),
        &edit,
        args.text("note"),
        store(args),
    )
    .map_err(card_failure)?;
    let changed = !outcome.changed.is_empty();
    let mut out = summary(&outcome.card);
    out.insert(
        "changed_fields".into(),
        json!(outcome.changed.iter().map(|difference| difference.field.as_str()).collect::<Vec<_>>()),
    );
    out.insert("stale_segment_count".into(), json!(outcome.stale_segment_count));
    if args.dry_run {
        out.insert("would_save".into(), json!(changed));
    }
    out.insert("changed".into(), json!(changed));
    Ok(Value::Object(out))
}

fn revision_json(revision: &CharacterCardRevision) -> Value {
    json!({
        "revision": revision.revision,
        "note": revision.note,
        "created_at": revision.created_at,
    })
}

fn card_revision_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let card_id = args.uuid("card_id");
    let revisions = cards::list_revisions(db, &card_id).map_err(card_failure)?;
    let listed: Vec<Value> = revisions.iter().map(revision_json).collect();
    Ok(json!({ "card_id": card_id, "count": listed.len(), "revisions": listed }))
}

fn card_revision_compare(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let card_id = args.uuid("card_id");
    let from = args.integer_in("from", 1, i64::from(u32::MAX))?.unwrap_or(1) as u32;
    let to = args.integer_in("to", 1, i64::from(u32::MAX))?.unwrap_or(1) as u32;
    let found = cards::compare_revisions(db, &card_id, from, to).map_err(card_failure)?;
    Ok(json!({
        "card_id": card_id,
        "from": from,
        "to": to,
        "count": found.len(),
        "differences": to_value(&found)?,
    }))
}

fn card_export(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let out = args.path("output_path");
    let format = match args.text("format") {
        None => ExportFormat::for_path(&out),
        Some("json") => ExportFormat::Json,
        Some("png") => ExportFormat::Png,
        Some(other) => {
            return Err(Failure::new(
                format!("`{other}` is not a format a card is written in."),
                "Pass `format` as `json` or `png`, or leave it out to go by the path's extension.",
            ))
        }
    };
    let exported = cards::export_card(db, &args.uuid("card_id"), &out, format, ExportMode::AsImported, store(args))
        .map_err(card_failure)?;
    let mut result = Map::new();
    result.insert("path".into(), json!(exported.path));
    result.insert("format".into(), json!(exported.format.as_str()));
    result.insert("fidelity".into(), to_value(&exported.fidelity)?);
    result.insert("as_imported".into(), json!(exported.fidelity == Fidelity::AsImported));
    result.insert("bytes".into(), json!(exported.bytes));
    result.insert("kept".into(), json!(exported.kept));
    if args.dry_run {
        result.insert("would_export".into(), json!(true));
        result.insert("would_change".into(), json!(exported.changed));
        result.insert("exists".into(), json!(out.is_file()));
    }
    result.insert("changed".into(), json!(exported.changed));
    Ok(Value::Object(result))
}

/// The project the older tools mean: the one named, or the one whose folder
/// was given.
fn project_of(db: &Db, args: &Args<'_>) -> Result<Uuid, Failure> {
    if let Some(project_id) = args.opt_uuid("project_id") {
        return Ok(project_id);
    }
    if args.text("project_path").is_none() {
        return Err(Failure::new(
            "No project was named.",
            format!("Pass `project_id`, or `project_path` (the project's folder). {NEXT_PROJECT}"),
        ));
    }
    let folder = args.path("project_path");
    crate::services::project::find_by_folder(db, &folder)
        .map_err(|error| Failure::new(format!("{error}."), NEXT_RETRY))?
        .map(|project| project.id)
        .ok_or_else(|| {
            Failure::new(
                format!("{} is not the folder of exactly one project.", folder.display()),
                "Cards belong to a project in the database, not to a folder. Pass \
                 `project_id` (project_list shows each project's `path`), or create the \
                 project with project_create.",
            )
        })
}

fn character_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let found = cards::list_cards(db, &project_of(db, args)?).map_err(card_failure)?;
    let listed: Vec<Value> = found.iter().map(|card| Value::Object(summary(card))).collect();
    Ok(json!({ "count": listed.len(), "cards": listed }))
}

fn character_get(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let id = args.text("id").unwrap_or_default();
    let card = cards::find_card(db, &project_of(db, args)?, id).map_err(card_failure)?.ok_or_else(|| {
        Failure::new(
            format!("No card of this project answers to `{id}`."),
            "List the project's cards with card_list (or character_list) and pass one of their ids as `id`.",
        )
    })?;
    Ok(Value::Object(detail(&card)))
}

fn card_migrate_files(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let report =
        cards::migrate_file_cards(db, &args.uuid("project_id"), store(args)).map_err(card_failure)?;
    let changed = !report.imported.is_empty();
    let mut value = super::object(to_value(&report)?);
    if args.dry_run {
        value.insert("would_import".into(), json!(report.imported.len()));
    }
    value.insert("changed".into(), json!(changed));
    Ok(Value::Object(value))
}

fn speaker_failure(error: crate::db::DbError) -> Failure {
    match error {
        crate::db::DbError::Validation(message) if message.contains("not available") => Failure::new(
            format!("{message}."),
            "List the project's cards with card_list and pass one of those ids as `card_id`.",
        ),
        crate::db::DbError::Validation(message) => {
            Failure::new(format!("{message}."), "Pass `speaker` as a tag speaker_list shows.")
        }
        other => Failure::new(format!("The database refused the request: {other}."), NEXT_RETRY),
    }
}

fn speaker_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    super::require_project(db, project_id)?;
    let speakers = crate::db::CharacterCardRepository::new(db).list_speakers(&project_id).map_err(speaker_failure)?;
    Ok(json!({ "project_id": project_id, "count": speakers.len(), "speakers": to_value(&speakers)? }))
}

/// Run `work` on one IMMEDIATE transaction, kept or rolled back as the dry
/// run says.
fn on_transaction<T>(
    db: &Db,
    dry_run: bool,
    work: impl FnOnce(&rusqlite::Connection) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let mut conn = db.get().map_err(super::storage_failure)?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(super::storage_failure)?;
    let out = work(&tx)?;
    crate::db::Commit::for_dry_run(dry_run).finish(tx).map_err(super::storage_failure)?;
    Ok(out)
}

fn speaker_map(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    super::require_project(db, project_id)?;
    let speaker = args.text("speaker").unwrap_or_default().to_string();
    let card_id = args.uuid("card_id");
    on_transaction(db, args.dry_run, |tx| {
        let changed = crate::db::CharacterCardRepository::set_speaker_link_on(tx, &project_id, &speaker, Some(&card_id))
            .map_err(speaker_failure)?;
        let character: Option<String> = tx
            .query_row("SELECT character_id FROM character_cards WHERE id = ?1", [card_id.to_string()], |r| r.get(0))
            .map_err(super::storage_failure)?;
        let resolved = crate::db::card_sheet::card_for_speaker_on(tx, &project_id.to_string(), &speaker, None)
            .map_err(super::storage_failure)?;
        let mut out = json!({
            "project_id": project_id,
            "speaker": speaker,
            "card_id": card_id,
            "character_id": character,
            "resolved_card_id": resolved,
            "changed": changed,
        });
        if args.dry_run {
            out["would_change"] = json!(changed);
        }
        Ok(out)
    })
}

fn speaker_unmap(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    super::require_project(db, project_id)?;
    let speaker = args.text("speaker").unwrap_or_default().to_string();
    on_transaction(db, args.dry_run, |tx| {
        let changed = crate::db::CharacterCardRepository::set_speaker_link_on(tx, &project_id, &speaker, None)
            .map_err(speaker_failure)?;
        let still = crate::db::card_sheet::alias_character_on(
            tx,
            &project_id.to_string(),
            &crate::models::normalize_alias(&speaker),
        )
        .map_err(super::storage_failure)?;
        let mut out = json!({
            "project_id": project_id,
            "speaker": speaker,
            "still_resolves_to_character_id": still,
            "changed": changed,
        });
        if args.dry_run {
            out["would_change"] = json!(changed);
        }
        Ok(out)
    })
}
