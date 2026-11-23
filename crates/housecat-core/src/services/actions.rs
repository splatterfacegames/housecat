//! The action registry: one description of an operation, from which every
//! front end is generated.
//!
//! An [`Action`] is an id, a title, a parameter list and a function over a
//! service. The MCP server turns each into a tool, the headless binary into a
//! `do <action>` subcommand with real flags and help, and the Slint shell into
//! a command-palette entry. Nothing about an action is written a second time
//! in a front end, so the three cannot drift.
//!
//! The rules every action here follows, because an agent has to be able to
//! rely on them without reading the code:
//!
//! * **Ids are `noun_verb`**, named for what the person is doing.
//! * **A write takes `dry_run`.** With it, nothing is written and the result
//!   says what would happen; the same refusals apply, so a dry run that
//!   succeeds predicts a real run that does.
//! * **A write reports `changed`,** and is safe to repeat: the same call made
//!   twice succeeds the second time with `"changed": false`.
//! * **A failure says what to do next.** [`Failure`] carries the error and a
//!   `next` instruction that can be followed as written.
//! * **Paths in results are absolute,** so they can be handed to another tool.
//!
//! Operations that predate the registry are still hand-written in the front
//! ends; they move here one journey at a time.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::db::{Database, GlossaryRepository, ProjectRepository, SegmentRepository, TmRepository};
use crate::models::{FileFormat, Glossary, LanguageCode, TmType, TranslationMemory};
use crate::services::byron_kit::{self, ByronKitError, NoteTarget};
use crate::services::file_io::{self, FileIoError};
use crate::services::reconcile::ReconcileError;

/// The type of one parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Text,
    Uuid,
    /// A file or folder path. Relative paths are resolved against the
    /// process's working directory.
    Path,
    /// A list of UUIDs.
    UuidList,
}

/// What the application can fill in for a parameter without asking, which is
/// what lets an action run from the command palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    /// The open project.
    Project,
    /// The file open in the editor.
    File,
    /// The segment under the caret.
    Segment,
}

/// One parameter of an action.
#[derive(Debug, Clone, Copy)]
pub struct Param {
    pub name: &'static str,
    pub kind: ParamKind,
    pub required: bool,
    pub about: &'static str,
    pub context: Option<Context>,
}

const fn required(name: &'static str, kind: ParamKind, about: &'static str) -> Param {
    Param { name, kind, required: true, about, context: None }
}

const fn optional(name: &'static str, kind: ParamKind, about: &'static str) -> Param {
    Param { name, kind, required: false, about, context: None }
}

const fn from_context(name: &'static str, context: Context, about: &'static str) -> Param {
    Param { name, kind: ParamKind::Uuid, required: true, about, context: Some(context) }
}

/// The description of an action: everything a front end needs to present it.
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    /// A short imperative title, as a palette entry shows it.
    pub title: &'static str,
    /// What it does and what comes back, for a tool description or `--help`.
    pub about: &'static str,
    /// The critical user journey it serves, when there is one.
    pub journey: Option<&'static str>,
    /// Whether it can change anything. A write accepts `dry_run`.
    pub writes: bool,
    pub params: &'static [Param],
}

/// Why an action did not happen, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    pub error: String,
    /// An instruction the caller can follow as written.
    pub next: String,
}

impl Failure {
    pub fn new(error: impl Into<String>, next: impl Into<String>) -> Self {
        Self { error: error.into(), next: next.into() }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} Next: {}", self.error, self.next)
    }
}

impl std::error::Error for Failure {}

/// The arguments of one call, already checked against the action's [`Spec`].
pub struct Args<'a> {
    values: &'a Map<String, Value>,
    pub dry_run: bool,
    /// Who is asking (`mcp:local`, `cli:local`, `desktop:local`), recorded on
    /// ledger operations.
    pub actor: &'a str,
}

impl Args<'_> {
    fn text(&self, name: &str) -> Option<&str> {
        self.values.get(name).and_then(Value::as_str)
    }

    fn uuid(&self, name: &str) -> Uuid {
        // Presence and format were checked in `run`.
        self.text(name).and_then(|text| Uuid::parse_str(text).ok()).unwrap_or_default()
    }

    fn opt_uuid(&self, name: &str) -> Option<Uuid> {
        self.text(name).and_then(|text| Uuid::parse_str(text).ok())
    }

    fn path(&self, name: &str) -> PathBuf {
        absolute(Path::new(self.text(name).unwrap_or_default()))
    }

    fn uuid_list(&self, name: &str) -> Option<Vec<Uuid>> {
        self.values.get(name).and_then(Value::as_array).map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().and_then(|text| Uuid::parse_str(text).ok()))
                .collect()
        })
    }
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map(|dir| dir.join(path)).unwrap_or_else(|_| path.to_path_buf())
}

/// An action: its description and the function that performs it.
pub struct Action {
    pub spec: Spec,
    run: fn(&Database, &Args<'_>) -> Result<Value, Failure>,
}

/// Every registered action, in the order front ends list them.
pub fn all() -> &'static [Action] {
    ACTIONS
}

pub fn find(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|action| action.spec.id == id)
}

/// Run an action by id with JSON arguments.
///
/// Arguments are checked against the [`Spec`] first: an unknown argument, a
/// missing required one or a value of the wrong type is a [`Failure`] and
/// nothing runs. `dry_run` is accepted only by actions that write. A write's
/// result always carries `changed` and `dry_run`.
pub fn run(
    db: &Database,
    id: &str,
    arguments: &Map<String, Value>,
    actor: &str,
) -> Result<Value, Failure> {
    let Some(action) = find(id) else {
        return Err(Failure::new(
            format!("There is no action named `{id}`."),
            format!(
                "Use one of: {}.",
                ACTIONS.iter().map(|action| action.spec.id).collect::<Vec<_>>().join(", ")
            ),
        ));
    };
    let spec = &action.spec;
    let accepted = || {
        let mut names: Vec<&str> = spec.params.iter().map(|param| param.name).collect();
        if spec.writes {
            names.push("dry_run");
        }
        names.join(", ")
    };

    let mut dry_run = false;
    for (name, value) in arguments {
        if name == "dry_run" {
            if !spec.writes {
                return Err(Failure::new(
                    format!("`{}` only reads, so it has no dry run.", spec.id),
                    "Call it again without `dry_run`.",
                ));
            }
            match value {
                Value::Bool(flag) => dry_run = *flag,
                Value::Null => {}
                _ => {
                    return Err(Failure::new(
                        "`dry_run` must be true or false.",
                        "Pass `\"dry_run\": true`, or leave it out.",
                    ))
                }
            }
            continue;
        }
        let Some(param) = spec.params.iter().find(|param| param.name == name) else {
            return Err(Failure::new(
                format!("`{}` does not take an argument named `{name}`.", spec.id),
                format!("Use only: {}.", accepted()),
            ));
        };
        if value.is_null() {
            continue;
        }
        let well_formed = match param.kind {
            ParamKind::Text | ParamKind::Path => value.as_str().is_some_and(|text| !text.is_empty()),
            ParamKind::Uuid => value.as_str().is_some_and(|text| Uuid::parse_str(text).is_ok()),
            ParamKind::UuidList => value.as_array().is_some_and(|items| {
                items.iter().all(|item| item.as_str().is_some_and(|text| Uuid::parse_str(text).is_ok()))
            }),
        };
        if !well_formed {
            let wanted = match param.kind {
                ParamKind::Text => "a non-empty string",
                ParamKind::Path => "a path, as a non-empty string",
                ParamKind::Uuid => "a UUID string",
                ParamKind::UuidList => "an array of UUID strings",
            };
            return Err(Failure::new(
                format!("`{name}` must be {wanted}."),
                format!("`{name}` is: {}. Correct it and call `{}` again.", param.about, spec.id),
            ));
        }
    }
    for param in spec.params.iter().filter(|param| param.required) {
        if arguments.get(param.name).is_none_or(Value::is_null) {
            return Err(Failure::new(
                format!("`{}` needs `{}`.", spec.id, param.name),
                format!("Add `{}`: {}.", param.name, param.about),
            ));
        }
    }

    let mut value = (action.run)(db, &Args { values: arguments, dry_run, actor })?;
    if spec.writes {
        if let Some(object) = value.as_object_mut() {
            object.entry("changed").or_insert(Value::Bool(!dry_run));
            object.insert("dry_run".into(), Value::Bool(dry_run));
            if dry_run {
                object.insert("changed".into(), Value::Bool(false));
            }
        }
    }
    Ok(value)
}

/// The JSON Schema of an action's arguments, as an MCP tool declares it.
pub fn input_schema(spec: &Spec) -> Value {
    let mut properties = Map::new();
    for param in spec.params {
        let schema = match param.kind {
            ParamKind::Text | ParamKind::Path => json!({ "type": "string", "description": param.about }),
            ParamKind::Uuid => json!({ "type": "string", "format": "uuid", "description": param.about }),
            ParamKind::UuidList => json!({
                "type": "array",
                "items": { "type": "string", "format": "uuid" },
                "description": param.about,
            }),
        };
        properties.insert(param.name.to_string(), schema);
    }
    if spec.writes {
        properties.insert(
            "dry_run".to_string(),
            json!({
                "type": "boolean",
                "description": "Report what would happen without writing anything",
            }),
        );
    }
    let required: Vec<&str> =
        spec.params.iter().filter(|param| param.required).map(|param| param.name).collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

/// The actions the command palette can run with what the application already
/// knows: every required parameter is one of `available`.
pub fn palette(available: &[Context]) -> Vec<&'static Spec> {
    ACTIONS
        .iter()
        .map(|action| &action.spec)
        .filter(|spec| {
            spec.params.iter().filter(|param| param.required).all(|param| {
                param.context.is_some_and(|context| available.contains(&context))
            })
        })
        .collect()
}

// ============================================================
// The actions
// ============================================================

const PROJECT: &str = "The project's UUID (from project_list or project_create)";
const KIT: &str = "The imported kit's UUID (from kit_import or kit_list)";

static ACTIONS: &[Action] = &[
    Action {
        spec: Spec {
            id: "kit_import",
            title: "Import a Byron kit",
            about: "Import a Byron kit folder into a project: its scenes become files and \
                    segments bound to Byron chunk ids, its glossary and character phases come \
                    with it. The kit folder is only read. Returns `kit_id`. Importing a kit that \
                    is already imported succeeds with `changed: false` and the existing `kit_id`.",
            journey: Some("H-35"),
            writes: true,
            params: &[
                from_context("project_id", Context::Project, PROJECT),
                required("path", ParamKind::Path, "The kit folder Byron exported (kit_export's `path`)"),
            ],
        },
        run: kit_import,
    },
    Action {
        spec: Spec {
            id: "kit_list",
            title: "List imported Byron kits",
            about: "List the Byron kits imported into a project, with their ids, labels, scope \
                    and the folder each was read from.",
            journey: Some("H-35"),
            writes: false,
            params: &[from_context("project_id", Context::Project, PROJECT)],
        },
        run: kit_list,
    },
    Action {
        spec: Spec {
            id: "kit_diff",
            title: "Compare an imported kit with a newer one",
            about: "Compare the kit a project imported with a newer kit folder and list the \
                    delivered segments the author's changes affect, each with its Byron chunk id \
                    and the reason. Reads both; changes nothing.",
            journey: Some("H-36"),
            writes: false,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("new", ParamKind::Path, "The newer kit folder (a later kit_export's `path`)"),
            ],
        },
        run: kit_diff,
    },
    Action {
        spec: Spec {
            id: "kit_note_add",
            title: "Add a note for the author",
            about: "Record a translator's note for the author about one fact or one chunk of an \
                    imported kit. Give exactly one of `fact`, `chunk` or `segment_id` (a segment \
                    stands for the chunk it came from). Returns the note with its stable `id`. \
                    Adding the same note text to the same target again returns the existing note \
                    with `changed: false`.",
            journey: Some("H-37"),
            writes: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("text", ParamKind::Text, "The note, in the translator's words"),
                optional("fact", ParamKind::Text, "A Byron fact id from the kit"),
                optional("chunk", ParamKind::Text, "A Byron chunk id from the kit"),
                optional("segment_id", ParamKind::Uuid, "A HouseCat segment that came from the kit"),
            ],
        },
        run: kit_note_add,
    },
    Action {
        spec: Spec {
            id: "kit_note_list",
            title: "List notes for the author",
            about: "List the translator's notes recorded in a project, across its kits.",
            journey: Some("H-37"),
            writes: false,
            params: &[from_context("project_id", Context::Project, PROJECT)],
        },
        run: kit_note_list,
    },
    Action {
        spec: Spec {
            id: "kit_note_delete",
            title: "Delete a note for the author",
            about: "Delete one translator's note by id. Deleting a note that does not exist \
                    succeeds with `changed: false`.",
            journey: Some("H-37"),
            writes: true,
            params: &[required("note_id", ParamKind::Text, "The note's id (`hc-...`, from kit_note_list)")],
        },
        run: kit_note_delete,
    },
    Action {
        spec: Spec {
            id: "returns_export",
            title: "Export notes for the author",
            about: "Write a kit's notes as a Byron translator-returns file (JSONL) at `out` and \
                    return its absolute `path`, to hand to Byron's returns_import. `out` must not \
                    be inside a Byron folder. Exporting again with nothing new rewrites the same \
                    bytes and reports `changed: false`.",
            journey: Some("H-37"),
            writes: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("out", ParamKind::Path, "The file to write, outside any `.byron` folder"),
            ],
        },
        run: returns_export,
    },
    Action {
        spec: Spec {
            id: "kit_segment_list",
            title: "List a kit's segments and chunk ids",
            about: "List the segments an imported kit produced, each with the Byron chunk id, \
                    scene and position it came from and its status. Use a `chunk_id` or a \
                    `segment_id` from here as the target of kit_note_add.",
            journey: Some("H-37"),
            writes: false,
            params: &[required("kit_id", ParamKind::Uuid, KIT)],
        },
        run: kit_segment_list,
    },
    Action {
        spec: Spec {
            id: "kit_record_list",
            title: "List a kit's entities and facts",
            about: "List the entities, aliases and facts an imported kit delivered, each with \
                    its `kind`, its Byron `id` and the row as Byron wrote it. Use a fact's `id` \
                    as the `fact` of kit_note_add.",
            journey: Some("H-37"),
            writes: false,
            params: &[required("kit_id", ParamKind::Uuid, KIT)],
        },
        run: kit_record_list,
    },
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
        spec: Spec {
            id: "glossary_create",
            title: "Create a glossary",
            about: "Create an empty glossary and return it with its `id`; fill it with \
                    glossary_import_tbx and attach it with project_glossary_link. A glossary \
                    with the same name and languages already there is returned with \
                    `changed: false` instead of creating a second one.",
            journey: Some("H-15"),
            writes: true,
            params: &[
                required("name", ParamKind::Text, "The glossary's name"),
                required("source_lang", ParamKind::Text, "Source language code, for example `ja`"),
                required("target_lang", ParamKind::Text, "Target language code, for example `en`"),
            ],
        },
        run: glossary_create,
    },
    Action {
        spec: Spec {
            id: "file_export",
            title: "Export this file",
            about: "Write a project file with its translations to `output_path`, in the file's \
                    own format unless `format` names another. This is the export the desktop \
                    app runs: untranslated strings keep their source and everything that is not \
                    a translation is written back as it was imported. Returns the absolute \
                    `path`. Exporting again with nothing new rewrites the same bytes and \
                    reports `changed: false`.",
            journey: Some("H-04"),
            writes: true,
            params: &[
                from_context("file_id", Context::File, "The project file's UUID (from project_files or file_import)"),
                required("output_path", ParamKind::Path, "The file to write"),
                optional("format", ParamKind::Text, "A format id or extension (`srt`, `po`, `android_xml`, ...); defaults to the file's own"),
            ],
        },
        run: file_export,
    },
    Action {
        spec: Spec {
            id: "file_set_aside",
            title: "Show segments set aside by reimport",
            about: "List the worked segments that reimports removed from a file and that can be \
                    restored, each with the reimport that removed it and its full record.",
            journey: Some("H-05"),
            writes: false,
            params: &[from_context("file_id", Context::File, "The project file's UUID")],
        },
        run: file_set_aside,
    },
    Action {
        spec: Spec {
            id: "file_restore_removed",
            title: "Restore segments set aside by reimport",
            about: "Put back segments a reimport set aside, with the id, translation, status, \
                    lock, notes and revision history they had, appended to the end of the file. \
                    Restores all of them unless `segment_ids` names some. Calling it again \
                    reports `changed: false`.",
            journey: Some("H-05"),
            writes: true,
            params: &[
                from_context("file_id", Context::File, "The project file's UUID"),
                optional("segment_ids", ParamKind::UuidList, "Segments to restore; leave out to restore all"),
            ],
        },
        run: file_restore_removed,
    },
];

fn to_value<T: Serialize>(value: &T) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|error| {
        Failure::new(
            format!("The result could not be encoded: {error}."),
            "This is a HouseCat defect; report it with the action id and arguments.",
        )
    })
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => {
            let mut map = Map::new();
            map.insert("value".into(), other);
            map
        }
    }
}

fn kit_failure(error: ByronKitError) -> Failure {
    let next = match &error {
        ByronKitError::ProjectNotFound(_) => {
            "List projects with project_list, or create one with project_create, and pass its id as `project_id`.".to_string()
        }
        ByronKitError::KitNotFound(_) => {
            "List the project's kits with kit_list and pass one of those ids as `kit_id`; import the kit with kit_import if it is not there.".to_string()
        }
        ByronKitError::Kit(_) => {
            "Check that the path is the kit folder Byron's kit_export returned, and export it again if it is incomplete.".to_string()
        }
        ByronKitError::KitMutated { .. } | ByronKitError::ImportedKitChanged { .. } => {
            "Do not edit a kit folder. Export the kit again from Byron and use the new folder.".to_string()
        }
        ByronKitError::DestinationInsideByron(_) => {
            "Choose a path outside every `.byron` folder and outside the kit folder, for example next to the HouseCat project.".to_string()
        }
        ByronKitError::UnknownTarget { kind, .. } => format!(
            "Use a {kind} id that is in this kit: kit_record_list lists the kit's facts, and kit_segment_list lists its chunk ids."
        ),
        ByronKitError::SegmentNotFromKit(_) => {
            "Pass a segment that came from this kit (kit_segment_list lists them), or name the `chunk` or `fact` directly.".to_string()
        }
        ByronKitError::NoteLength { max, .. } => {
            format!("Shorten the note to at most {max} bytes of UTF-8, or split it into several notes.")
        }
        ByronKitError::NoteNotFound(_) => "List notes with kit_note_list and use one of those ids.".to_string(),
        ByronKitError::AlreadyImported(_) => "Use the existing kit; kit_list shows it.".to_string(),
        ByronKitError::Io { .. } => "Check that the path exists and is readable and writable, then try again.".to_string(),
        _ => "Try again; if it fails the same way, report it with the action id and arguments.".to_string(),
    };
    Failure::new(error.to_string(), next)
}

fn file_failure(error: FileIoError) -> Failure {
    let next = match &error {
        FileIoError::FileNotFound | FileIoError::Reconcile(ReconcileError::FileNotFound(_)) => {
            "List the project's files with project_files and pass one of those ids as `file_id`."
        }
        FileIoError::Reconcile(ReconcileError::NotSetAside { .. }) => {
            "List what can be restored with file_set_aside and pass only those segment ids, or leave `segment_ids` out to restore all."
        }
        FileIoError::Parser(_) | FileIoError::Export(_) => {
            "This file cannot be written that way. Leave `format` out to write the file's own format; a Word document is delivered with file_export_preserved."
        }
        FileIoError::ProjectNotFound => {
            "List projects with project_list and pass one of those ids as `project_id`."
        }
        _ => "Try again; if it fails the same way, report it with the action id and arguments.",
    };
    Failure::new(error.to_string(), next)
}

fn kit_import(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let path = args.path("path");
    let preview = byron_kit::preview_import_kit(db, project_id, &path).map_err(kit_failure)?;
    if let Some(kit_id) = preview.already_imported {
        let mut result = object(to_value(&preview)?);
        result.insert("kit_id".into(), json!(kit_id));
        result.insert("path".into(), json!(path));
        result.insert("changed".into(), json!(false));
        return Ok(Value::Object(result));
    }
    if args.dry_run {
        let mut result = object(to_value(&preview)?);
        result.insert("path".into(), json!(path));
        result.insert("would_import".into(), json!(true));
        return Ok(Value::Object(result));
    }
    let report = byron_kit::import_kit(db, project_id, &path).map_err(kit_failure)?;
    let mut result = object(to_value(&report)?);
    result.insert("path".into(), json!(path));
    result.insert("changed".into(), json!(true));
    Ok(Value::Object(result))
}

fn kit_list(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let kits = byron_kit::list_kits(db, args.uuid("project_id")).map_err(kit_failure)?;
    Ok(json!({ "count": kits.len(), "kits": to_value(&kits)? }))
}

fn kit_diff(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let report =
        byron_kit::diff_kit(db, args.uuid("kit_id"), &args.path("new")).map_err(kit_failure)?;
    to_value(&report)
}

fn note_target(args: &Args<'_>) -> Result<NoteTarget, Failure> {
    let given: Vec<NoteTarget> = [
        args.text("fact").map(|id| NoteTarget::Fact(id.to_string())),
        args.text("chunk").map(|id| NoteTarget::Chunk(id.to_string())),
        args.opt_uuid("segment_id").map(NoteTarget::Segment),
    ]
    .into_iter()
    .flatten()
    .collect();
    match <[NoteTarget; 1]>::try_from(given) {
        Ok([target]) => Ok(target),
        Err(given) => Err(Failure::new(
            format!(
                "A note is about exactly one thing, and {} were given.",
                if given.is_empty() { "none".to_string() } else { given.len().to_string() }
            ),
            "Pass exactly one of `fact`, `chunk` or `segment_id`.",
        )),
    }
}

fn kit_note_add(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let text = args.text("text").unwrap_or_default();
    let target = note_target(args)?;
    let max = byron_formats::returns::MAX_NOTE_BYTES;
    if text.len() > max {
        return Err(kit_failure(ByronKitError::NoteLength { got: text.len(), max }));
    }
    let (kind, id) = byron_kit::check_note_target(db, kit_id, &target).map_err(kit_failure)?;
    let kit = byron_kit::get_kit(db, kit_id).map_err(kit_failure)?;
    let existing = byron_kit::list_notes(db, kit.project_id)
        .map_err(kit_failure)?
        .into_iter()
        .find(|note| {
            note.kit_id == kit_id && note.target_kind == kind && note.target_id == id && note.note == text
        });
    if let Some(note) = existing {
        return Ok(json!({ "note": to_value(&note)?, "changed": false }));
    }
    if args.dry_run {
        return Ok(json!({ "would_add": { "kit_id": kit_id, "target_kind": kind, "target_id": id, "note": text } }));
    }
    let note = byron_kit::add_note(db, kit_id, &target, text).map_err(kit_failure)?;
    Ok(json!({ "note": to_value(&note)?, "changed": true }))
}

fn kit_note_list(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let notes = byron_kit::list_notes(db, args.uuid("project_id")).map_err(kit_failure)?;
    Ok(json!({ "count": notes.len(), "notes": to_value(&notes)? }))
}

fn kit_note_delete(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let note_id = args.text("note_id").unwrap_or_default();
    if args.dry_run {
        // `delete_note` is the only place that knows whether the id exists,
        // and it writes; a dry run reports the request without that check.
        return Ok(json!({ "would_delete": note_id }));
    }
    match byron_kit::delete_note(db, note_id) {
        Ok(()) => Ok(json!({ "deleted": note_id, "changed": true })),
        Err(ByronKitError::NoteNotFound(_)) => Ok(json!({ "deleted": Value::Null, "changed": false })),
        Err(error) => Err(kit_failure(error)),
    }
}

fn returns_export(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let out = args.path("out");
    if args.dry_run {
        let preview = byron_kit::preview_translator_returns(db, kit_id, &out).map_err(kit_failure)?;
        let mut result = object(to_value(&preview)?);
        result.insert("path".into(), json!(out));
        result.insert("exists".into(), json!(out.is_file()));
        return Ok(Value::Object(result));
    }
    let before = std::fs::read(&out).ok();
    let report = byron_kit::export_translator_returns(db, kit_id, &out).map_err(kit_failure)?;
    let after = std::fs::read(&out).ok();
    let mut result = object(to_value(&report)?);
    result.insert("path".into(), json!(out));
    result.insert("changed".into(), json!(before != after));
    Ok(Value::Object(result))
}

fn file_set_aside(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let file_id = args.uuid("file_id");
    let set_aside = file_io::list_set_aside(db, file_id).map_err(file_failure)?;
    Ok(json!({ "file_id": file_id, "count": set_aside.len(), "set_aside": to_value(&set_aside)? }))
}

fn file_restore_removed(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let ids = args.uuid_list("segment_ids");
    let outcome = file_io::restore_set_aside(
        db,
        args.uuid("file_id"),
        ids.as_deref(),
        &format!("{}:restore", args.actor.split(':').next().unwrap_or("local")),
        args.dry_run,
    )
    .map_err(file_failure)?;
    to_value(&outcome)
}

fn kit_segment_list(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    byron_kit::get_kit(db, kit_id).map_err(kit_failure)?;
    let segments = byron_kit::list_kit_segments(db, kit_id).map_err(kit_failure)?;
    Ok(json!({ "kit_id": kit_id, "count": segments.len(), "segments": to_value(&segments)? }))
}

fn kit_record_list(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let records = byron_kit::list_kit_records(db, kit_id).map_err(kit_failure)?;
    Ok(json!({ "kit_id": kit_id, "count": records.len(), "records": to_value(&records)? }))
}

fn language(args: &Args<'_>, name: &str) -> Result<LanguageCode, Failure> {
    let raw = args.text(name).unwrap_or_default();
    LanguageCode::new(raw).map_err(|error| {
        Failure::new(
            format!("`{name}` is not a language code: {error}."),
            format!("Pass `{name}` as a BCP 47 code such as `ja`, `en` or `en-US`."),
        )
    })
}

fn storage_failure(error: impl std::fmt::Display) -> Failure {
    Failure::new(
        format!("The database refused the request: {error}."),
        "Try again; if it fails the same way, report it with the action id and arguments.",
    )
}

fn tm_create(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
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

fn glossary_create(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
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

fn file_export(db: &Database, args: &Args<'_>) -> Result<Value, Failure> {
    let file_id = args.uuid("file_id");
    let out = args.path("output_path");
    let file = ProjectRepository::new(db)
        .get_file(&file_id)
        .map_err(storage_failure)?
        .ok_or_else(|| file_failure(FileIoError::FileNotFound))?;
    let own_format = file.format.as_str();
    let format = args.text("format").unwrap_or(own_format);
    let known = |format: &str| {
        FileFormat::from_id(format) != FileFormat::Unknown
            || FileFormat::from_extension(format) != FileFormat::Unknown
    };
    if !known(format) {
        return Err(Failure::new(
            format!("`{format}` is not a format HouseCat writes."),
            format!("Leave `format` out to write the file's own format (`{own_format}`), or pass a format id or file extension such as `xliff`, `po`, `srt`, `json`."),
        ));
    }
    if args.dry_run {
        let segments = SegmentRepository::new(db)
            .list_segments_by_file(&file_id)
            .map_err(storage_failure)?;
        return Ok(json!({
            "would_export": true,
            "path": out,
            "exists": out.is_file(),
            "format": format,
            "segment_count": segments.len(),
        }));
    }
    let before = std::fs::read(&out).ok();
    let exported = file_io::export_file(db, file_id, &out, format).map_err(file_failure)?;
    let after = std::fs::read(&out).ok();
    Ok(json!({
        "path": out,
        "exported": out,
        "format": format,
        "segment_count": exported.segment_count,
        "changed": before != after,
    }))
}
