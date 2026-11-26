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
//! * **Ids are `noun_verb`**, named for what the person is doing. (Tools that
//!   predate the registry keep the name their callers already use.)
//! * **A write takes `dry_run`.** With it, nothing is written and the result
//!   says what would happen; the same refusals apply, so a dry run that
//!   succeeds predicts a real run that does.
//! * **A write reports `changed`,** and is safe to repeat: the same call made
//!   twice succeeds the second time with `"changed": false`, or, for an edit
//!   that carries an `operation_id`, replays the receipt of the first.
//! * **A failure says what to do next.** [`Failure`] carries the error and a
//!   `next` instruction that can be followed as written.
//! * **Paths in results are absolute,** so they can be handed to another tool.
//!
//! # Layout
//!
//! This file is the engine: [`Spec`], [`Param`], argument checking ([`run`]),
//! the schema ([`input_schema`]) and the palette ([`palette`]). The actions
//! themselves live one module per area, each exporting an `ACTIONS` list:
//! to add an action, add an entry and its function to the area's module (or
//! add a module and name it in [`AREAS`]). Nothing else changes anywhere.
//!
//! Operations that predate the registry are still hand-written in the front
//! ends; they move here one journey at a time.

mod archive;
mod assist;
mod batch;
mod card_branches;
mod cards;
mod checkpoint;
mod context_cues;
mod file;
mod glossary;
mod jobs;
mod kit;
mod links;
mod lqa;
mod mt;
mod obsidian;
mod package;
mod plural;
mod project;
mod prompt;
mod qa;
mod segment;
mod settings;
mod sync;
mod tm;
mod voice;
mod voice_review;
mod watcher;
mod workspace;

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use serde::Serialize;
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::db::Database;
use crate::models::LanguageCode;

/// The database handle an action runs against. Shared, because some services
/// (the TM engine) keep a handle of their own.
pub type Db = Arc<Database>;

/// The areas, in the order front ends list their actions.
const AREAS: &[&[Action]] = &[
    kit::ACTIONS,
    project::ACTIONS,
    file::ACTIONS,
    segment::ACTIONS,
    plural::ACTIONS,
    batch::ACTIONS,
    jobs::ACTIONS,
    checkpoint::ACTIONS,
    tm::ACTIONS,
    glossary::ACTIONS,
    links::ACTIONS,
    qa::ACTIONS,
    prompt::ACTIONS,
    voice::ACTIONS,
    voice_review::ACTIONS,
    mt::ACTIONS,
    workspace::ACTIONS,
    archive::ACTIONS,
    watcher::ACTIONS,
    cards::ACTIONS,
    card_branches::ACTIONS,
    assist::ACTIONS,
    lqa::ACTIONS,
    context_cues::ACTIONS,
    sync::ACTIONS,
    obsidian::ACTIONS,
    package::ACTIONS,
    settings::ACTIONS,
];

static ACTIONS: LazyLock<Vec<Action>> = LazyLock::new(|| AREAS.concat());

/// The type of one parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// A non-empty string.
    Text,
    /// A string that may be empty, where an empty string means something
    /// (an intentionally empty translation, a replacement with nothing).
    AnyText,
    Uuid,
    /// A file or folder path. Relative paths are resolved against the
    /// process's working directory.
    Path,
    /// A list of UUIDs: a JSON array, or one comma-separated string.
    UuidList,
    /// A list of non-empty strings: a JSON array, or one comma-separated
    /// string.
    TextList,
    /// A whole number.
    Integer,
    Boolean,
    /// A JSON object whose shape the action checks (a patch, a draft key).
    Object,
    /// A JSON array of such objects (the changes of a batch).
    ObjectList,
    /// JSON text: a string holding JSON, or the JSON object itself (which is
    /// what a model asked for "raw JSON" often sends). The action receives it
    /// as text either way.
    JsonText,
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
    /// Other names the same argument is accepted under, for callers that
    /// learned an older spelling. The first one given wins; `name` wins over
    /// all of them.
    pub aliases: &'static [&'static str],
    /// A fuller JSON Schema for the value than the kind alone gives (an
    /// enumeration, the shape of an object). The description is added.
    pub schema: Option<fn() -> Value>,
}

impl Param {
    const fn new(name: &'static str, kind: ParamKind, required: bool, about: &'static str) -> Self {
        Self { name, kind, required, about, context: None, aliases: &[], schema: None }
    }

    const fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }

    const fn schema(mut self, schema: fn() -> Value) -> Self {
        self.schema = Some(schema);
        self
    }

    fn answers_to(&self, name: &str) -> bool {
        self.name == name || self.aliases.contains(&name)
    }
}

const fn required(name: &'static str, kind: ParamKind, about: &'static str) -> Param {
    Param::new(name, kind, true, about)
}

const fn optional(name: &'static str, kind: ParamKind, about: &'static str) -> Param {
    Param::new(name, kind, false, about)
}

const fn from_context(name: &'static str, context: Context, about: &'static str) -> Param {
    let mut param = Param::new(name, ParamKind::Uuid, true, about);
    param.context = Some(context);
    param
}

/// A parameter the application can supply but the action can do without.
const fn optional_from_context(name: &'static str, context: Context, about: &'static str) -> Param {
    let mut param = Param::new(name, ParamKind::Uuid, false, about);
    param.context = Some(context);
    param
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
    /// Whether a command palette offers it. Off for an action that makes no
    /// sense to a person at a keyboard: one that takes an `operation_id`, an
    /// expected revision or a JSON patch is a program's call, and the editor
    /// does the same thing itself.
    pub palette: bool,
    pub params: &'static [Param],
}

/// Why an action did not happen, and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    pub error: String,
    /// An instruction the caller can follow as written.
    pub next: String,
    /// Anything else the caller can use, beside `error` and `next` in the
    /// same object: the outcome an edit recorded, the id something already
    /// has.
    #[serde(flatten, skip_serializing_if = "Map::is_empty")]
    pub detail: Map<String, Value>,
}

impl Failure {
    pub fn new(error: impl Into<String>, next: impl Into<String>) -> Self {
        Self { error: error.into(), next: next.into(), detail: Map::new() }
    }

    /// Add a field beside `error` and `next`.
    pub fn with(mut self, key: &str, value: impl Serialize) -> Self {
        if let Ok(value) = serde_json::to_value(value) {
            self.detail.insert(key.to_string(), value);
        }
        self
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} Next: {}", self.error, self.next)
    }
}

impl std::error::Error for Failure {}

/// What an action may ask of the process that hosts it. Only what the core
/// library cannot decide for itself belongs here: where this process keeps
/// its credentials is the front end's business.
pub trait Host: Send + Sync {
    /// The API key this process holds for a machine-translation provider
    /// (`deepl`, `openai`, `openai_compatible`), when it has one. An action
    /// asks only after finding none in its own arguments, so an explicit key
    /// always wins. Never logged, never returned in a result.
    fn api_key(&self, provider: &str) -> Option<String>;
}

/// A host that holds no keys: what [`run`] uses.
pub struct NoHost;

impl Host for NoHost {
    fn api_key(&self, _provider: &str) -> Option<String> {
        None
    }
}

/// Run a future to completion from an action. Actions are synchronous; the
/// few things they wait for (a machine-translation provider) are not.
///
/// Inside a tokio runtime this must be a blocking thread (`spawn_blocking`),
/// which is where the MCP server and the `do` subcommand run actions. With no
/// runtime (the Slint shell) a small one is made for the call.
fn block_on<F: std::future::Future>(future: F) -> Result<F::Output, Failure> {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => Ok(handle.block_on(future)),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| runtime.block_on(future))
            .map_err(|error| {
                Failure::new(format!("An async runtime could not be started: {error}."), NEXT_RETRY)
            }),
    }
}

/// The database an action's service calls go to: the real one, or for a dry
/// run a [`crate::db::RollbackView`] of it, on which the same calls write and
/// read and nothing stays.
fn previewing<T>(
    db: &Db,
    dry_run: bool,
    work: impl FnOnce(&Database) -> Result<T, Failure>,
) -> Result<T, Failure> {
    if !dry_run {
        return work(db);
    }
    let view = db.rollback_view().map_err(storage_failure)?;
    work(&view)
}

/// The arguments of one call, already checked against the action's [`Spec`]:
/// every value has its parameter's canonical name and the type its kind
/// promises.
pub struct Args<'a> {
    host: &'a dyn Host,
    values: Map<String, Value>,
    /// Optional arguments that were sent as JSON `null`. Null means "not
    /// given" to the engine; an action for which that is not good enough
    /// (a status that must never be defaulted by accident) asks here.
    nulls: Vec<&'static str>,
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
        self.opt_uuid(name).unwrap_or_default()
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

    fn integer(&self, name: &str) -> Option<i64> {
        self.values.get(name).and_then(Value::as_i64)
    }

    /// An integer argument that must lie in `min..=max`.
    fn integer_in(&self, name: &str, min: i64, max: i64) -> Result<Option<i64>, Failure> {
        match self.integer(name) {
            Some(value) if value < min || value > max => Err(Failure::new(
                format!("`{name}` is {value}, which is outside {min} to {max}."),
                format!("Pass `{name}` as a whole number from {min} to {max}."),
            )),
            other => Ok(other),
        }
    }

    /// Whether `name` was sent, as JSON `null`.
    fn was_null(&self, name: &str) -> bool {
        self.nulls.contains(&name)
    }

    fn boolean(&self, name: &str) -> Option<bool> {
        self.values.get(name).and_then(Value::as_bool)
    }

    fn object(&self, name: &str) -> Option<&Value> {
        self.values.get(name).filter(|value| value.is_object())
    }

    /// An `Object` or `ObjectList` argument decoded into the type the service
    /// takes. What does not fit is refused with `shape`, which says what to
    /// pass.
    fn decode<T: serde::de::DeserializeOwned>(&self, name: &str, shape: &str) -> Result<T, Failure> {
        let value = self.values.get(name).cloned().unwrap_or(Value::Null);
        serde_json::from_value(value).map_err(|error| {
            Failure::new(format!("`{name}` is not what this action takes: {error}."), shape)
        })
    }

    /// Who is asking, without the `:local`: `mcp`, `cli`, `desktop`.
    fn surface(&self) -> &str {
        self.actor.split(':').next().unwrap_or("local")
    }

    fn actor_id(&self) -> crate::models::ActorId {
        crate::models::ActorId(self.actor.to_string())
    }
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map(|dir| dir.join(path)).unwrap_or_else(|_| path.to_path_buf())
}

/// An action: its description and the function that performs it.
#[derive(Clone, Copy)]
pub struct Action {
    pub spec: Spec,
    run: fn(&Db, &Args<'_>) -> Result<Value, Failure>,
}

/// Every registered action, in the order front ends list them.
pub fn all() -> &'static [Action] {
    &ACTIONS
}

pub fn find(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|action| action.spec.id == id)
}

/// A comma-separated string as the list a model meant by it.
fn split_list(raw: &str) -> Value {
    Value::Array(
        raw.split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(|item| Value::String(item.to_string()))
            .collect(),
    )
}

fn wanted(kind: ParamKind) -> &'static str {
    match kind {
        ParamKind::Text => "a non-empty string",
        ParamKind::AnyText => "a string",
        ParamKind::Path => "a path, as a non-empty string",
        ParamKind::Uuid => "a UUID string",
        ParamKind::UuidList => "an array of UUID strings",
        ParamKind::TextList => "an array of non-empty strings",
        ParamKind::Integer => "a whole number (no larger than 9223372036854775807)",
        ParamKind::Boolean => "true or false",
        ParamKind::Object => "a JSON object",
        ParamKind::ObjectList => "an array of JSON objects",
        ParamKind::JsonText => "JSON, as a non-empty string or as the object itself",
    }
}

fn well_formed(kind: ParamKind, value: &Value) -> bool {
    let is_uuid = |item: &Value| item.as_str().is_some_and(|text| Uuid::parse_str(text).is_ok());
    match kind {
        ParamKind::Text | ParamKind::Path => value.as_str().is_some_and(|text| !text.is_empty()),
        ParamKind::AnyText => value.is_string(),
        ParamKind::Uuid => is_uuid(value),
        ParamKind::UuidList => value.as_array().is_some_and(|items| items.iter().all(is_uuid)),
        ParamKind::TextList => value.as_array().is_some_and(|items| {
            items.iter().all(|item| item.as_str().is_some_and(|text| !text.trim().is_empty()))
        }),
        // Only what fits the type every action reads it as: a number above
        // i64::MAX would otherwise pass here and then read as absent.
        ParamKind::Integer => value.is_i64(),
        ParamKind::Boolean => value.is_boolean(),
        ParamKind::Object => value.is_object(),
        ParamKind::ObjectList => {
            value.as_array().is_some_and(|items| items.iter().all(Value::is_object))
        }
        // An object was turned into its text before this check.
        ParamKind::JsonText => value.as_str().is_some_and(|text| !text.trim().is_empty()),
    }
}

/// Arguments as [`check`] leaves them: values under canonical names, the
/// optional parameters sent as null, and whether this is a dry run.
type Checked = (Map<String, Value>, Vec<&'static str>, bool);

/// Check `arguments` against `spec`.
fn check(spec: &Spec, arguments: &Map<String, Value>) -> Result<Checked, Failure> {
    let accepted = || {
        let mut names: Vec<&str> = spec.params.iter().map(|param| param.name).collect();
        if spec.writes {
            names.push("dry_run");
        }
        if names.is_empty() {
            return "It takes no arguments.".to_string();
        }
        format!("Use only: {}.", names.join(", "))
    };

    let mut values = Map::new();
    let mut nulls = Vec::new();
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
        let Some(param) = spec.params.iter().find(|param| param.answers_to(name)) else {
            return Err(Failure::new(
                format!("`{}` does not take an argument named `{name}`.", spec.id),
                accepted(),
            ));
        };
        if value.is_null() {
            nulls.push(param.name);
            continue;
        }
        // For a read, an optional argument sent as an empty string is one the
        // caller did not mean to send (a filter left blank). A write is
        // stricter: a malformed value must never turn into a default that is
        // then written. Where an empty string says something, the parameter
        // is `AnyText`.
        let blank = value.as_str().is_some_and(str::is_empty);
        if blank && !param.required && !spec.writes && param.kind != ParamKind::AnyText {
            continue;
        }
        let value = match (param.kind, value) {
            (ParamKind::JsonText, Value::Object(_)) => Value::String(value.to_string()),
            (ParamKind::UuidList | ParamKind::TextList, Value::String(raw)) => split_list(raw),
            _ => value.clone(),
        };
        if !well_formed(param.kind, &value) {
            return Err(Failure::new(
                format!("`{name}` must be {}.", wanted(param.kind)),
                format!("`{name}` is: {}. Correct it and call `{}` again.", param.about, spec.id),
            ));
        }
        // The canonical name wins over an alias, whichever came first.
        if name == param.name || !values.contains_key(param.name) {
            values.insert(param.name.to_string(), value);
        }
    }
    for param in spec.params.iter().filter(|param| param.required) {
        if !values.contains_key(param.name) {
            return Err(Failure::new(
                format!("`{}` needs `{}`.", spec.id, param.name),
                format!("Add `{}`: {}.", param.name, param.about),
            ));
        }
    }
    Ok((values, nulls, dry_run))
}

/// Run an action by id with JSON arguments.
///
/// Arguments are checked against the [`Spec`] first: an unknown argument, a
/// missing required one or a value of the wrong type is a [`Failure`] and
/// nothing runs. `dry_run` is accepted only by actions that write. A write's
/// result always carries `changed` and `dry_run`.
pub fn run(
    db: &Db,
    id: &str,
    arguments: &Map<String, Value>,
    actor: &str,
) -> Result<Value, Failure> {
    run_with_host(db, id, arguments, actor, &NoHost)
}

/// [`run`], with the hosting process's own answers (see [`Host`]). The front
/// ends that hold credentials call this.
pub fn run_with_host(
    db: &Db,
    id: &str,
    arguments: &Map<String, Value>,
    actor: &str,
    host: &dyn Host,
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
    let (values, nulls, dry_run) = check(spec, arguments)?;

    let mut value = (action.run)(db, &Args { host, values, nulls, dry_run, actor })?;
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

fn kind_schema(kind: ParamKind) -> Value {
    match kind {
        ParamKind::Text | ParamKind::AnyText | ParamKind::Path => json!({ "type": "string" }),
        ParamKind::Uuid => json!({ "type": "string", "format": "uuid" }),
        ParamKind::UuidList => {
            json!({ "type": "array", "items": { "type": "string", "format": "uuid" } })
        }
        ParamKind::TextList => json!({ "type": "array", "items": { "type": "string" } }),
        ParamKind::Integer => json!({ "type": "integer" }),
        ParamKind::Boolean => json!({ "type": "boolean" }),
        ParamKind::Object => json!({ "type": "object" }),
        ParamKind::ObjectList => json!({ "type": "array", "items": { "type": "object" } }),
        ParamKind::JsonText => json!({ "type": ["string", "object"] }),
    }
}

/// The JSON Schema of an action's arguments, as an MCP tool declares it.
pub fn input_schema(spec: &Spec) -> Value {
    let mut properties = Map::new();
    for param in spec.params {
        let mut schema = param.schema.map_or_else(|| kind_schema(param.kind), |schema| schema());
        if let Some(object) = schema.as_object_mut() {
            object.entry("description").or_insert_with(|| json!(param.about));
        }
        for alias in param.aliases {
            let mut same = schema.clone();
            if let Some(object) = same.as_object_mut() {
                object.insert("description".into(), json!(format!("The same as `{}`.", param.name)));
            }
            properties.insert((*alias).to_string(), same);
        }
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
/// knows: those marked for the palette whose every required parameter is one
/// of `available`.
pub fn palette(available: &[Context]) -> Vec<&'static Spec> {
    ACTIONS
        .iter()
        .map(|action| &action.spec)
        .filter(|spec| spec.palette)
        .filter(|spec| {
            spec.params.iter().filter(|param| param.required).all(|param| {
                param.context.is_some_and(|context| available.contains(&context))
            })
        })
        .collect()
}

// ============================================================
// What the areas share
// ============================================================

const PROJECT: &str = "The project's UUID (from project_list or project_create)";
const NEXT_PROJECT: &str = "List projects with project_list, or create one with project_create, \
                            and pass its id as `project_id`.";
const NEXT_RETRY: &str =
    "Try again; if it fails the same way, report it with the action id and arguments.";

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
    Failure::new(format!("The database refused the request: {error}."), NEXT_RETRY)
}

fn no_such_project(id: Uuid) -> Failure {
    Failure::new(format!("There is no project {id}."), NEXT_PROJECT)
}

/// Refuse unless the project exists.
fn require_project(db: &Db, id: Uuid) -> Result<crate::models::Project, Failure> {
    crate::db::ProjectRepository::new(db)
        .get_project(&id)
        .map_err(storage_failure)?
        .ok_or_else(|| no_such_project(id))
}

impl Spec {
    /// Leave this action out of the palette (see [`Spec::palette`]).
    const fn for_programs(mut self) -> Self {
        self.palette = false;
        self
    }
}

/// A read.
const fn read(
    id: &'static str,
    title: &'static str,
    about: &'static str,
    journey: &'static str,
    params: &'static [Param],
) -> Spec {
    Spec { id, title, about, journey: Some(journey), writes: false, palette: true, params }
}

/// A write.
const fn write(
    id: &'static str,
    title: &'static str,
    about: &'static str,
    journey: &'static str,
    params: &'static [Param],
) -> Spec {
    Spec { id, title, about, journey: Some(journey), writes: true, palette: true, params }
}
