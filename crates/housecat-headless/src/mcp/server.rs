//! MCP (Model Context Protocol) server exposing HouseCat over stdio.
//!
//! Written against `rmcp` 3.0.0-beta.1. Three facts about that version shape
//! this file and are easy to get wrong from memory:
//!
//! * the stdio transport is a plain `(Stdin, Stdout)` tuple from
//!   [`rmcp::transport::stdio`], gated behind rmcp's non-default
//!   `transport-io` cargo feature;
//! * `ServerHandler::call_tool` returns [`CallToolResponse`] (an enum), not
//!   `CallToolResult` — hence the `.into()` on every return;
//! * the content type is [`ContentBlock`]; `rmcp::model::Content` no longer
//!   exists.
//!
//! **stdout is the JSON-RPC transport.** Nothing in this process may print to
//! stdout while the server is running; diagnostics go to stderr.
//!
//! Business logic lives in `housecat_core::services`. The tools here parse
//! arguments, call a service or a repository, and serialize the result — they
//! do not reimplement orchestration. In particular `pretranslate` calls
//! [`housecat_core::services::pretranslate::pretranslate_project`] rather than
//! keeping its own copy of the algorithm.

use std::path::PathBuf;
use std::sync::Arc;

use housecat_core::models::ApplyOutcome;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    Implementation, InitializeResult, JsonObject, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerInfo, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ServerHandler, ServiceExt};
use serde_json::{json, Value};
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::cli::Runtime;

/// Serve the MCP protocol over stdin/stdout until the client disconnects.
pub async fn serve(rt: &Runtime) -> anyhow::Result<()> {
    let handler = HousecatMcp::new(rt.clone());
    // `stdio()` is `(tokio::io::Stdin, tokio::io::Stdout)`; `serve` comes from
    // `ServiceExt`, which is blanket-implemented for every `ServerHandler`.
    let running = handler.serve(rmcp::transport::stdio()).await?;
    running.waiting().await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Schema helpers
// ---------------------------------------------------------------------------

/// Build a tool input schema from a properties object and a required list.
fn schema(properties: Value, required: &[&str]) -> Arc<JsonObject> {
    let mut map = JsonObject::new();
    map.insert("type".into(), Value::String("object".into()));
    map.insert("properties".into(), properties);
    map.insert(
        "required".into(),
        Value::Array(
            required
                .iter()
                .map(|s| Value::String((*s).to_string()))
                .collect(),
        ),
    );
    Arc::new(map)
}

/// A schema for a tool that takes no arguments.
fn no_args() -> Arc<JsonObject> {
    schema(json!({}), &[])
}

fn p_str(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn p_int(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

fn p_bool(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn p_str_array(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

/// Schema for a schema-2 segment patch. `target` is the presence-carrying
/// field; the rest mirror the schema-1 patch and default to keep.
fn p_patch_v2() -> Value {
    json!({
        "type": "object",
        "description": "Schema-2 patch. `target` states presence explicitly and is required \
                        to be one of: \"keep\", {\"set\": \"text\"} (present, may be empty), \
                        \"unset\" (absent). Other fields default to \"keep\".",
        "properties": {
            "target": {
                "oneOf": [
                    {"type": "string", "enum": ["keep", "unset"]},
                    {"type": "object", "properties": {"set": {"type": "string"}},
                        "required": ["set"], "additionalProperties": false}
                ],
                "description": "\"keep\" | {\"set\": \"text\"} | \"unset\""
            },
            "status": {"description": "\"keep\" | {\"set\": \"draft|translated|reviewed|approved|rejected\"}"},
            "locked": {"description": "\"keep\" | {\"set\": true|false}"},
            "notes": {"description": "\"keep\" | {\"set\": [note...]}"},
            "match_info": {"description": "\"keep\" | {\"set\": match|null}"},
            "voice": {"description": "\"keep\" | {\"set\": voice assignment}"},
            "append_note": {"type": "object", "properties": {
                "content": {"type": "string"},
                "note_type": {"type": "string", "enum": ["comment", "instruction", "warning", "context"]}
            }}
        }
    })
}

/// Description appended to every `project_id` argument that may be omitted.
const SESSION_PROJECT_NOTE: &str =
    "Project UUID. Optional once `project_open` has set a session project.";

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

fn invalid(e: impl std::fmt::Display) -> ErrorData {
    ErrorData::invalid_params(e.to_string(), None)
}

fn internal(e: impl std::fmt::Display) -> ErrorData {
    ErrorData::internal_error(e.to_string(), None)
}

fn opt_str(params: &JsonObject, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn req_str(params: &JsonObject, key: &str) -> Result<String, ErrorData> {
    opt_str(params, key)
        .ok_or_else(|| ErrorData::invalid_params(format!("missing required argument `{key}`"), None))
}

fn opt_u64(params: &JsonObject, key: &str) -> Option<u64> {
    params.get(key).and_then(Value::as_u64)
}

fn opt_bool(params: &JsonObject, key: &str) -> Option<bool> {
    params.get(key).and_then(Value::as_bool)
}

fn opt_i64(params: &JsonObject, key: &str) -> Option<i64> {
    params.get(key).and_then(Value::as_i64)
}

fn req_uuid(params: &JsonObject, key: &str) -> Result<Uuid, ErrorData> {
    Uuid::parse_str(&req_str(params, key)?).map_err(invalid)
}

fn opt_uuid(params: &JsonObject, key: &str) -> Result<Option<Uuid>, ErrorData> {
    match opt_str(params, key) {
        Some(raw) => Ok(Some(Uuid::parse_str(&raw).map_err(invalid)?)),
        None => Ok(None),
    }
}

/// Read a list of strings, accepting either a JSON array or a comma-separated
/// string (which is what a model most often produces).
fn str_list(params: &JsonObject, key: &str) -> Vec<String> {
    match params.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        Some(Value::String(raw)) => raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// Parse UUIDs strictly: a typo'd ID silently searching fewer TMs than asked
/// for produces "no match" for text that is in fact present, which is worse
/// than an error.
fn parse_uuids(raw: &[String]) -> Result<Vec<Uuid>, ErrorData> {
    raw.iter()
        .map(|s| Uuid::parse_str(s).map_err(invalid))
        .collect()
}

/// Every MCP-originated write is attributed to this actor, as `segment_update`
/// does; a caller cannot supply one.
fn mcp_actor() -> housecat_core::models::ActorId {
    housecat_core::models::ActorId("mcp:local".into())
}

/// Decode the whole argument object into a strict request type. Unknown
/// fields (including `actor_id`) and malformed values are invalid params.
fn decode_args<T: serde::de::DeserializeOwned>(params: &JsonObject) -> Result<T, ErrorData> {
    serde_json::from_value(Value::Object(params.clone())).map_err(invalid)
}

/// The `{operation_id, outcome}` envelope as the tool's value; not-applied
/// outcomes are structured tool errors, as `segment_update` returns them.
fn outcome_response(envelope: Value, applied: bool) -> Result<CallToolResponse, ErrorData> {
    Ok(if applied {
        CallToolResult::structured(envelope)
    } else {
        CallToolResult::structured_error(envelope)
    }
    .into())
}

// Schema-2 argument shapes: the core V2 requests minus `actor_id`, with an
// optional `project_id` where the session project may stand in.

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McpEditRequestV2 {
    segment_id: Uuid,
    operation_id: housecat_core::models::OperationId,
    expected_revision: housecat_core::models::RevisionToken,
    patch: housecat_core::models::SegmentPatchV2,
    #[serde(default)]
    draft_key: Option<housecat_core::models::DraftKey>,
}

/// Arguments for `segment_confirm`. `tm_id` names a destination outright;
/// omitted, the project's own links decide.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McpConfirmRequest {
    segment_id: Uuid,
    operation_id: housecat_core::models::OperationId,
    expected_revision: housecat_core::models::RevisionToken,
    #[serde(default)]
    tm_id: Option<Uuid>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McpBatchRequestV2 {
    operation_id: housecat_core::models::OperationId,
    #[serde(default)]
    project_id: Option<Uuid>,
    intent: housecat_core::models::BatchEditIntent,
    changes: Vec<housecat_core::models::BatchSegmentPatchV2>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McpGridRequestV2 {
    operation_id: housecat_core::models::OperationId,
    #[serde(default)]
    project_id: Option<Uuid>,
    #[serde(default)]
    scope_file_id: Option<Uuid>,
    groups: Vec<housecat_core::models::GridPropagationGroupV2>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McpUndoRequestV2 {
    operation_id: housecat_core::models::OperationId,
    #[serde(default)]
    project_id: Option<Uuid>,
    original_operation_id: housecat_core::models::OperationId,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McpResumeRequestV2 {
    operation_id: housecat_core::models::OperationId,
    #[serde(default)]
    project_id: Option<Uuid>,
}

fn parse_status(raw: &str) -> Result<housecat_core::models::SegmentStatus, ErrorData> {
    use housecat_core::models::SegmentStatus;
    match raw {
        "draft" => Ok(SegmentStatus::Draft),
        "translated" => Ok(SegmentStatus::Translated),
        "reviewed" => Ok(SegmentStatus::Reviewed),
        "approved" => Ok(SegmentStatus::Approved),
        other => Err(invalid(format!(
            "unknown status `{other}`; expected draft, translated, reviewed or approved"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Handler
// ---------------------------------------------------------------------------

/// Per-connection state. `project_open` writes here so later calls can omit
/// their `project_id`.
#[derive(Default)]
struct Session {
    project_id: Option<Uuid>,
}

#[derive(Clone)]
struct HousecatMcp {
    rt: Runtime,
    session: Arc<RwLock<Session>>,
}

impl HousecatMcp {
    fn new(rt: Runtime) -> Self {
        Self {
            rt,
            session: Arc::new(RwLock::new(Session::default())),
        }
    }

    /// Resolve a project id from the first present of `keys`, falling back to
    /// the session project set by `project_open`.
    async fn project_id(&self, params: &JsonObject, keys: &[&str]) -> Result<Uuid, ErrorData> {
        for key in keys {
            if let Some(raw) = opt_str(params, key) {
                return Uuid::parse_str(&raw).map_err(invalid);
            }
        }
        self.session.read().await.project_id.ok_or_else(|| {
            ErrorData::invalid_params(
                "no project id supplied and no session project is open; pass project_id or call project_open first",
                None,
            )
        })
    }

    /// The same resolution as [`Self::project_id`], but absence is not an
    /// error. For tools that can do something sensible library-wide when no
    /// project is in scope.
    async fn optional_project_id(
        &self,
        params: &JsonObject,
        keys: &[&str],
    ) -> Result<Option<Uuid>, ErrorData> {
        for key in keys {
            if let Some(raw) = opt_str(params, key) {
                return Ok(Some(Uuid::parse_str(&raw).map_err(invalid)?));
            }
        }
        Ok(self.session.read().await.project_id)
    }

    /// Resolve a project directory: an explicit `project_path`, otherwise the
    /// path of the session project.
    async fn project_path(&self, params: &JsonObject) -> Result<PathBuf, ErrorData> {
        if let Some(path) = opt_str(params, "project_path").or_else(|| opt_str(params, "path")) {
            return Ok(PathBuf::from(path));
        }
        let id = self.project_id(params, &["project_id"]).await?;
        let project = housecat_core::db::ProjectRepository::new(&self.rt.db)
            .get_project(&id)
            .map_err(internal)?
            .ok_or_else(|| invalid("Project not found"))?;
        Ok(PathBuf::from(&project.path))
    }

    /// Run an action from the registry. A session project (`project_open`)
    /// stands in for a missing `project_id`, as it does for the older tools.
    /// A refusal is a tool result with `isError` and structured content
    /// `{ "error": ..., "next": ... }`, never a protocol error, so the caller
    /// can read what to do next.
    async fn run_action(
        &self,
        spec: &housecat_core::services::actions::Spec,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::actions::{self, Context};

        let mut arguments = params.clone();
        let wants_project = spec
            .params
            .iter()
            .any(|param| param.name == "project_id" && param.context == Some(Context::Project));
        if wants_project && arguments.get("project_id").is_none_or(Value::is_null) {
            if let Some(project_id) = self.session.read().await.project_id {
                arguments.insert("project_id".into(), Value::String(project_id.to_string()));
            }
        }
        Ok(match actions::run(&self.rt.db, spec.id, &arguments, "mcp:local") {
            Ok(value) => CallToolResult::structured(value),
            Err(failure) => CallToolResult::structured_error(
                serde_json::to_value(&failure).map_err(internal)?,
            ),
        }
        .into())
    }

    fn json_response(value: Value) -> Result<CallToolResponse, ErrorData> {
        let text = serde_json::to_string_pretty(&value).map_err(internal)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]).into())
    }

    fn ok<T: serde::Serialize>(value: T) -> Result<CallToolResponse, ErrorData> {
        Self::json_response(serde_json::to_value(value).map_err(internal)?)
    }
}

// ---------------------------------------------------------------------------
// Tool catalogue
// ---------------------------------------------------------------------------

fn tools() -> Vec<Tool> {
    let mut tools = hand_written_tools();
    // Everything in the action registry is a tool, described by the registry.
    for action in housecat_core::services::actions::all() {
        let spec = &action.spec;
        tools.push(Tool::new(spec.id, spec.about, Arc::new(action_schema(spec))));
    }
    tools
}

/// The registry's schema for an action, with one MCP-specific difference: a
/// `project_id` the session project can stand in for is not `required`,
/// because after `project_open` a caller may leave it out.
fn action_schema(spec: &housecat_core::services::actions::Spec) -> JsonObject {
    use housecat_core::services::actions::{input_schema, Context};
    let mut schema = match input_schema(spec) {
        Value::Object(map) => map,
        _ => JsonObject::new(),
    };
    let session_backed = spec
        .params
        .iter()
        .any(|param| param.name == "project_id" && param.context == Some(Context::Project));
    if session_backed {
        if let Some(Value::Array(required)) = schema.get_mut("required") {
            required.retain(|name| name != "project_id");
        }
    }
    schema
}

/// The tools that predate the action registry and are still dispatched by
/// hand below. They move into the registry one journey at a time.
fn hand_written_tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "project_open",
            "Open a project for this session. Later tools may then omit project_id.",
            schema(
                json!({ "project_id": p_str("Project UUID to make current") }),
                &["project_id"],
            ),
        ),
        Tool::new(
            "project_list",
            "List all translation projects",
            no_args(),
        ),
        Tool::new(
            "project_get",
            "Get a project by ID",
            schema(json!({ "id": p_str(SESSION_PROJECT_NOTE) }), &[]),
        ),
        Tool::new(
            "project_create",
            "Create a new translation project (initializes a git repository)",
            schema(
                json!({
                    "name": p_str("Project name"),
                    "source_lang": p_str("Source language code (e.g. ja-JP)"),
                    "target_lang": p_str("Target language code (e.g. en-US)"),
                    "path": p_str("Directory path for the project"),
                }),
                &["name", "source_lang", "target_lang", "path"],
            ),
        ),
        Tool::new(
            "project_stats",
            "Get detailed project statistics",
            schema(json!({ "project_id": p_str(SESSION_PROJECT_NOTE) }), &[]),
        ),
        Tool::new(
            "project_files",
            "List files in a project",
            schema(json!({ "project_id": p_str(SESSION_PROJECT_NOTE) }), &[]),
        ),
        Tool::new(
            "segment_list",
            "List segments in a project with optional status filter",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "status": p_str("Filter: draft, translated, reviewed, approved"),
                    "limit": p_int("Max results (default 20)"),
                }),
                &[],
            ),
        ),
        Tool::new(
            "segment_get",
            "Get a segment together with its neighbouring segments",
            schema(json!({ "id": p_str("Segment UUID") }), &["id"]),
        ),
        Tool::new(
            "segment_update",
            "Update a segment using its caller-observed revision and a stable retry operation UUID",
            schema(
                json!({
                    "id": p_str("Segment UUID"),
                    "target": p_str("Translated text"),
                    "status": {"type": "string", "enum": ["draft", "translated", "reviewed", "approved", "rejected"],
                        "description": "Segment status (default translated)"},
                    "expected_revision": p_int("Revision returned by the segment read this edit is based on"),
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "Caller-generated UUID; reuse unchanged when retrying this exact edit"},
                }),
                &["id", "target", "expected_revision", "operation_id"],
            ),
        ),
        Tool::new(
            "segment_find",
            "Find and optionally replace text in project segment targets",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "find": p_str("Text to find"),
                    "replace": p_str("Text to replace with (omit for a dry run)"),
                    "regex": p_bool("Treat `find` as a regular expression"),
                    "case_sensitive": p_bool("Case sensitive matching"),
                }),
                &["find"],
            ),
        ),
        // -- schema 2: explicit target presence ------------------------------
        Tool::new(
            "segment_edit_v2",
            "Edit one segment with an explicit target presence. `patch.target` must be \
             `\"keep\"`, `{\"set\": \"text\"}` (present; an empty string is an intentionally \
             empty translation) or `\"unset\"` (absent, untranslated). Presence is never \
             inferred from the text. Returns `{operation_id, outcome}`; an applied receipt \
             carries the segment with `target_present`.",
            schema(
                json!({
                    "segment_id": p_str("Segment UUID"),
                    "expected_revision": p_int("Revision returned by the segment read this edit is based on"),
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "Caller-generated UUID; reuse unchanged when retrying this exact edit"},
                    "patch": p_patch_v2(),
                    "draft_key": p_str("Optional draft key"),
                }),
                &["segment_id", "expected_revision", "operation_id", "patch"],
            ),
        ),
        Tool::new(
            "segment_confirm",
            "Confirm one segment: mark it reviewed and file its translation in the project's \
             writable project TM, in a single transaction — if the TM write is refused the \
             status change is rolled back with it. The destination is resolved from the \
             project's own links (a Master or Reference memory, and a read-only link, are \
             never destinations); pass `tm_id` to name one instead, and an ineligible one \
             fails the confirm. Target presence is read as a pair and never inferred from \
             the text: a confirm whose target is absent, or present but empty (a deliberate \
             empty translation), succeeds and learns nothing. Returns a receipt: \
             `{revision, status, status_changed, tm, learned, not_learned}`.",
            schema(
                json!({
                    "segment_id": p_str("Segment UUID"),
                    "expected_revision": p_int("Revision returned by the segment read this confirm is based on"),
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "Caller-generated UUID; reuse unchanged when retrying this exact confirm"},
                    "tm_id": p_str("Optional project TM UUID to file the unit in"),
                }),
                &["segment_id", "expected_revision", "operation_id"],
            ),
        ),
        Tool::new(
            "segment_batch_v2",
            "Propagate a donor's target to recipients with the same source, with explicit \
             target presence: every change's `patch.target` must be `{\"set\": \"<donor text>\"}` \
             and `patch.status` `{\"set\": \"draft\"}`. Atomic: a stale revision anywhere \
             applies nothing and returns a conflict. Receipts carry `target_present` \
             before and after.",
            schema(
                json!({
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "Caller-generated UUID; reuse unchanged when retrying"},
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "intent": {"type": "object", "description":
                        "`{\"kind\": \"propagation\", \"source_segment_id\", \"source_expected_revision\", \"scope_file_id\": null | uuid}`"},
                    "changes": {"type": "array", "items": {"type": "object"}, "description":
                        "`[{segment_id, expected_revision, patch: {target: {set}, status: {set: \"draft\"}}}]`"},
                }),
                &["operation_id", "intent", "changes"],
            ),
        ),
        Tool::new(
            "segment_grid_v2",
            "Grid propagation with explicit target presence: for each donor group, the \
             donor must have a present nonempty target and only absent recipients are \
             filled; a present-empty recipient is protected (changed=false). Donor text \
             is read live; the request carries identity and expected revisions only. \
             Receipts carry `target_present`.",
            schema(
                json!({
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "Caller-generated UUID; reuse unchanged when retrying"},
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "scope_file_id": p_str("Optional file UUID confining donors and targets"),
                    "groups": {"type": "array", "items": {"type": "object"}, "description":
                        "`[{donor_file_id, donor_segment_id, donor_expected_revision, donor_expected_source, targets: [{file_id, segment_id, expected_revision}]}]`"},
                }),
                &["operation_id", "groups"],
            ),
        ),
        Tool::new(
            "segment_undo_v2",
            "Exactly undo a propagation (schema 1 or 2) by its operation UUID, restoring \
             each recipient's previous target and presence. Returns a schema-2 receipt \
             with `target_present` before and after; a recipient edited since is a conflict.",
            schema(
                json!({
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "Caller-generated UUID for this undo; reuse unchanged when retrying"},
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "original_operation_id": {"type": "string", "format": "uuid",
                        "description": "The propagation to undo"},
                }),
                &["operation_id", "original_operation_id"],
            ),
        ),
        Tool::new(
            "segment_resume_v2",
            "Replay a known batch dispatch (pending or completed) under its stored schema. \
             The outcome is tagged `{\"schema\": \"v1\" | \"v2\", \"outcome\": ...}`; a v2 \
             outcome carries target presence in its receipt.",
            schema(
                json!({
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "The dispatch to resume"},
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                }),
                &["operation_id"],
            ),
        ),
        Tool::new("tm_list", "List all translation memories", no_args()),
        Tool::new(
            "tm_import_tmx",
            "Import a local TMX file into a translation memory",
            schema(
                json!({
                    "tm_id": p_str("Translation memory UUID"),
                    "file_path": p_str("Path to the local TMX file"),
                }),
                &["tm_id", "file_path"],
            ),
        ),
        Tool::new(
            "tm_import_bilingual",
            "Import a bilingual document (XLIFF, CSV, PO, XLSX, ...) into a translation memory.              One transaction: a failure anywhere leaves the memory exactly as it was. Rows with              no source or no translation are skipped, but still count as neighbours, so imported              units carry context and can reach 101%/102% later.",
            schema(
                json!({
                    "tm_id": p_str("Translation memory UUID"),
                    "file_path": p_str("Path to the local bilingual document"),
                }),
                &["tm_id", "file_path"],
            ),
        ),
        Tool::new(
            "tm_export_tmx",
            "Export a translation memory to a local TMX file. Master memories cannot be exported.",
            schema(
                json!({
                    "tm_id": p_str("Translation memory UUID"),
                    "output_path": p_str("Path for the local TMX file"),
                }),
                &["tm_id", "output_path"],
            ),
        ),
        Tool::new(
            "tm_find_matches",
            "Find TM matches for a source text (102/101/100/fuzzy hierarchy)",
            schema(
                json!({
                    "text": p_str("Source text to match"),
                    "source_lang": p_str("Source language code"),
                    "target_lang": p_str("Target language code"),
                    "tm_ids": p_str_array("TM UUIDs to search"),
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "preceding": p_str("Source text of the preceding segment (enables 101%/102%)"),
                    "following": p_str("Source text of the following segment (enables 102%)"),
                    "threshold": p_int("Fuzzy threshold (default 75)"),
                    "segment_id": p_str(
                        "Optional segment UUID to match in that segment's voice scope. \
                         When given, an exact match stored under a different character or \
                         phase comes back as `exact_out_of_voice` at a reduced score instead \
                         of a clean 100%. Omit it and matching behaves exactly as before.",
                    ),
                }),
                &["text", "source_lang", "target_lang", "tm_ids"],
            ),
        ),
        Tool::new(
            "tm_concordance",
            "Full-text search across translation memories",
            schema(
                json!({
                    "query": p_str("Search query"),
                    "source_lang": p_str("Source language code"),
                    "target_lang": p_str("Target language code"),
                    "tm_ids": p_str_array("TM UUIDs to search"),
                    "limit": p_int("Max results (default 50)"),
                }),
                &["query", "source_lang", "target_lang", "tm_ids"],
            ),
        ),
        Tool::new(
            "project_tm_links",
            "List the memories linked to a project, in priority order, with read_only",
            schema(json!({ "project_id": p_str(SESSION_PROJECT_NOTE) }), &[]),
        ),
        Tool::new(
            "project_tm_link",
            "Link a translation memory to a project. `project_tm_links` is the authority \
             for which memories a project has; ProjectSettings.tm_ids is a mirror the same \
             service rewrites in the same transaction. Linking a memory that does not exist, \
             or one that is already linked, is an error.",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "tm_id": p_str("TM UUID to link"),
                    "priority": p_int("Search priority, lower first; defaults to appended"),
                    "read_only": p_bool(
                        "The project may search this memory but must never write to it. \
                         A read-only link is never a confirm destination.",
                    ),
                }),
                &["tm_id"],
            ),
        ),
        Tool::new(
            "project_tm_unlink",
            "Unlink a translation memory from a project. The memory itself is untouched.",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "tm_id": p_str("TM UUID to unlink"),
                }),
                &["tm_id"],
            ),
        ),
        Tool::new(
            "project_tm_relink",
            "Change a project TM link's priority or its read-only flag; an omitted field \
             is left as it is",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "tm_id": p_str("TM UUID whose link to change"),
                    "priority": p_int("New search priority"),
                    "read_only": p_bool("New read-only flag"),
                }),
                &["tm_id"],
            ),
        ),
        Tool::new("glossary_list", "List all glossaries", no_args()),
        Tool::new(
            "glossary_entries",
            "List entries in a glossary",
            schema(
                json!({ "glossary_id": p_str("Glossary UUID") }),
                &["glossary_id"],
            ),
        ),
        Tool::new(
            "glossary_match",
            "Recognize a project's approved glossary terms in text, with spans",
            schema(
                json!({
                    "text": p_str("Source text to recognize terms in"),
                    "target": p_str("Optional target text, for target-side hits"),
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                }),
                &["text"],
            ),
        ),
        Tool::new(
            "project_glossary_links",
            "List the glossaries linked to a project, in priority order",
            schema(json!({ "project_id": p_str(SESSION_PROJECT_NOTE) }), &[]),
        ),
        Tool::new(
            "project_glossary_link",
            "Link a glossary to a project. `project_glossary_links` is the authority for              which glossaries a project has; ProjectSettings.glossary_ids is a mirror the              same service rewrites in the same transaction. Linking a glossary that does              not exist, or one that is already linked, is an error.",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "glossary_id": p_str("Glossary UUID to link"),
                    "priority": p_int(
                        "Precedence, lower first; defaults to appended. When two linked                          glossaries define the same term, the lower priority wins.",
                    ),
                }),
                &["glossary_id"],
            ),
        ),
        Tool::new(
            "project_glossary_unlink",
            "Unlink a glossary from a project. The glossary itself is untouched.",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "glossary_id": p_str("Glossary UUID to unlink"),
                }),
                &["glossary_id"],
            ),
        ),
        Tool::new(
            "project_glossary_reprioritise",
            "Change a project glossary link's priority, which decides which glossary wins              when two define the same term",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "glossary_id": p_str("Glossary UUID whose link to change"),
                    "priority": p_int("New precedence, lower first"),
                }),
                &["glossary_id", "priority"],
            ),
        ),
        Tool::new(
            "segmentation_preview",
            "Show the sentence boundaries a project's segmentation rules would produce for a              text, without changing anything. Use it to check an abbreviation exception before              it rewrites a file",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "text": p_str("The text to segment"),
                }),
                &["text"],
            ),
        ),
        Tool::new(
            "glossary_import_tbx",
            "Import a local TBX file into a glossary",
            schema(
                json!({
                    "glossary_id": p_str("Glossary UUID"),
                    "file_path": p_str("Path to the local TBX file"),
                }),
                &["glossary_id", "file_path"],
            ),
        ),
        Tool::new(
            "glossary_export_tbx",
            "Export a glossary to a local TBX file",
            schema(
                json!({
                    "glossary_id": p_str("Glossary UUID"),
                    "output_path": p_str("Path for the local TBX file"),
                }),
                &["glossary_id", "output_path"],
            ),
        ),
        Tool::new(
            "qa_check",
            "Run QA checks on a segment or on a whole project",
            schema(
                json!({
                    "segment_id": p_str("Segment UUID (checks one segment)"),
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                }),
                &[],
            ),
        ),
        Tool::new(
            "character_list",
            "List character cards in a project",
            schema(
                json!({ "project_path": p_str("Project directory (defaults to the session project)") }),
                &[],
            ),
        ),
        Tool::new(
            "character_get",
            "Get a character card by ID",
            schema(
                json!({
                    "project_path": p_str("Project directory (defaults to the session project)"),
                    "id": p_str("Character card short ID"),
                }),
                &["id"],
            ),
        ),
        Tool::new("prompt_list", "List versioned translation prompts", no_args()),
        Tool::new(
            "prompt_render",
            "Render a translation prompt template",
            schema(
                json!({
                    "id": p_str("Prompt UUID"),
                    "source": p_str("Source text"),
                    "target": p_str("Existing target"),
                    "character": p_str("Character voice context"),
                    "context_before": p_str("Preceding source"),
                    "context_after": p_str("Following source"),
                }),
                &["id", "source"],
            ),
        ),
        Tool::new(
            "pretranslate",
            "Pre-translate project segments from translation memory matches",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "tm_ids": p_str_array("TM UUIDs to use"),
                    "threshold": p_int("Fuzzy threshold (default 75)"),
                    "only_untranslated": p_bool("Skip segments that already have a target (default true)"),
                    "apply_exact_matches": p_bool("Apply 100%+ matches (default true)"),
                    "apply_fuzzy_matches": p_bool("Apply fuzzy matches above the threshold (default true)"),
                    "lock": p_bool("Lock segments after pre-translation"),
                    "status": p_str("Target status: draft, translated, reviewed (default draft)"),
                }),
                &["tm_ids"],
            ),
        ),
        Tool::new(
            "mt_translate",
            "Machine-translate a text with a configured MT provider",
            schema(
                json!({
                    "provider": p_str("deepl, openai, openai_compatible, or ollama"),
                    "text": p_str("Text to translate"),
                    "source_lang": p_str("Source language code"),
                    "target_lang": p_str("Target language code"),
                    "api_key": p_str("API key; falls back to the OS credential store"),
                    "model": p_str("Model name (openai, openai_compatible, ollama)"),
                    "endpoint": p_str("Base URL (openai_compatible, ollama)"),
                    "formality": p_str("formal, informal, or default (DeepL only)"),
                    "project_id": p_str(
                        "Project UUID (or the session project). With no `glossary`, its approved terminology is recognized in `text` and sent as hints.",
                    ),
                    "glossary": json!({
                        "type": "array",
                        "description": "Glossary hints; supplied hints win over project terminology",
                        "items": {
                            "type": "object",
                            "properties": {
                                "source": { "type": "string" },
                                "target": { "type": "string" }
                            },
                            "required": ["source", "target"]
                        }
                    }),
                }),
                &["provider", "text", "source_lang", "target_lang"],
            ),
        ),
        Tool::new(
            "file_import",
            "Import a bilingual or localization file into a project as segments",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "file_path": p_str("Path to the file to import"),
                }),
                &["file_path"],
            ),
        ),
        Tool::new(
            "file_export",
            "Export a project file's segments back to disk",
            schema(
                json!({
                    "file_id": p_str("Project file UUID"),
                    "output_path": p_str("Path to write"),
                    "format": p_str("Output format (defaults to the file's own format)"),
                }),
                &["file_id", "output_path"],
            ),
        ),
        Tool::new(
            "file_reimport",
            "Reimport a project file from disk, reconciling it against the stored segments              instead of replacing them. Incoming units are matched by the parser-supplied              external id where the format gives a stable one, then by exact source text, then by              position; an unchanged unit keeps its identity, target presence pair, status, notes,              lock, speaker, phase and revision history; a unit whose source changed keeps its              translation and is flagged `rejected` for review; a unit that left the source and              carried work is retained in the operation ledger. One transaction, one ledger              operation. A preserved DOCX is refused: a second import is a new document epoch.",
            schema(
                json!({
                    "file_id": p_str("Project file UUID"),
                }),
                &["file_id"],
            ),
        ),
        Tool::new(
            "segment_variants",
            "List every editable variant of a segment. A PO plural entry has one variant per              `msgstr[N]` — six of them in Arabic — each with a persistent `variant_id`, a typed              selector and its own revision. Returns the unit (with its `file_id` and              `source_epoch`), the file snapshot revision, and the variants in display order.              `projects_segment_target` marks the one form that legacy single-string callers see              as the segment's target.",
            schema(
                json!({
                    "unit_id": p_str("Segment (unit) UUID"),
                }),
                &["unit_id"],
            ),
        ),
        Tool::new(
            "segment_variant_edit",
            "Edit exactly one variant (plural form) of a segment. Present the `variant_id`, the              variant's own `expected_variant_revision` and the unit's `expected_source_epoch`              from `segment_variants`. Two callers editing two different forms of the same unit              both succeed: revisions are per variant and an edit never advances the source              epoch. Returns `{operation_id, outcome}`; rejections are named              (`not_found`, `unknown_variant`, `variant_not_in_unit`, `stale_variant_revision`,              `stale_source_epoch`, `segment_locked`, `invalid_content`, `operation_id_reused`).",
            schema(
                json!({
                    "unit_id": p_str("Segment (unit) UUID"),
                    "variant_id": p_str("The variant's persistent UUID"),
                    "text": p_str("New text for this form"),
                    "expected_variant_revision": p_int("This variant's revision, from segment_variants"),
                    "expected_source_epoch": p_int("The unit's source epoch, from segment_variants"),
                    "operation_id": {"type": "string", "format": "uuid",
                        "description": "Caller-generated UUID; reuse unchanged when retrying this exact edit"},
                }),
                &[
                    "unit_id",
                    "variant_id",
                    "text",
                    "expected_variant_revision",
                    "expected_source_epoch",
                    "operation_id",
                ],
            ),
        ),
        Tool::new(
            "file_export_preserved",
            "Export a preserved DOCX through the accepted engine: the translated package is              rendered from the committed target pairs of every segment under an export lease              and published atomically; an untouched import exports byte-identical to the              original. Refuses a legacy DOCX project (no preserved epoch) with              `legacy_project`, naming its explicit conversion entry. Never falls back to the              string writer.",
            schema(
                json!({
                    "file_id": p_str("Project file UUID"),
                    "output_path": p_str("Path to write; untouched on any failure"),
                }),
                &["file_id", "output_path"],
            ),
        ),
        Tool::new(
            "project_backup",
            "Write a complete-history project archive (format 3) to a local path: every attributable row, asset generation, owner and share event, preserved epoch and provenance decision, or an explicit failure naming what could not be attributed. Local file operation.",
            schema(json!({
                    "project_id": p_str("Project UUID; the session project is used when omitted"),
                    "destination": p_str("Local path to write the archive to"),
                }), &["destination"]),
        ),
        Tool::new(
            "project_restore",
            "Restore a project archive into this database. The archive's own manifest decides the reader: a format-3 archive reaches the successor reader, an older one the reader it was written for. Local file operation.",
            schema(json!({ "archive": p_str("Local path to the archive") }), &["archive"]),
        ),
        Tool::new(
            "workspace_snapshot",
            "Capture the whole workspace - every table including unknown ones, settings and stored credentials as bytes, FTS state, every owned asset generation and every journal - activating none of it. Local file operation.",
            schema(json!({ "destination": p_str("Local path to write the snapshot to") }), &["destination"]),
        ),
        Tool::new(
            "workspace_restore",
            "Restore a workspace snapshot into a fresh directory. Nothing is activated: no provider is enabled, no operation is replayed, and unresolved journals stay quarantined with their bytes intact. Local file operation.",
            schema(json!({
                    "archive": p_str("Local path to the snapshot"),
                    "workspace_dir": p_str("Fresh directory to restore into"),
                }), &["archive", "workspace_dir"]),
        ),
        Tool::new(
            "git_checkpoint_create",
            "Commit all current changes in a project's git repository",
            schema(
                json!({
                    "path": p_str("Project directory (defaults to the session project)"),
                    "message": p_str("Commit message"),
                }),
                &["message"],
            ),
        ),
        // -- voice ----------------------------------------------------------
        //
        // These descriptions are read by a model that then acts on them, so
        // they state the rules of the voice model, not just the arguments.
        Tool::new(
            "voice_list_characters",
            "List characters in the voice library. Defaults to the characters linked to \
             the project; pass `all: true` for every character in the library. Characters \
             are library-global, so the same character can appear across projects.",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "all": p_bool("List the whole library instead of one project's characters"),
                }),
                &[],
            ),
        ),
        Tool::new(
            "voice_create_character",
            "Create a character. `key` is a portable slug (e.g. `tokimeki-4/miyako`) that \
             translation units carry forever, so choose it deliberately and reuse it across \
             projects in the same series; it must be unique. Use `is_placeholder` for \
             stand-ins such as `???` or `Crowd` that will be rebound once the reveal lands. \
             A character has no narrative phases until you import a card or a phase is \
             created for it.",
            schema(
                json!({
                    "key": p_str("Portable unique slug, e.g. tokimeki-4/miyako"),
                    "name": p_str("Display name"),
                    "series": p_str("Work the character belongs to"),
                    "description": p_str("Free-text description"),
                    "notes": p_str("Translator notes"),
                    "is_placeholder": p_bool("True for stand-ins such as ???, Voice, Crowd"),
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "link_project": p_bool("Link the character into the project (default true)"),
                }),
                &["key", "name"],
            ),
        ),
        Tool::new(
            "voice_list_phases",
            "List a character's narrative phases in narrative order. A phase is a distinct \
             voice of one character (\"Miyako, act 1\" vs \"Miyako, act 3\"); phases are \
             deliberately not interchangeable for exact matching.",
            schema(
                json!({ "character_id": p_str("Character UUID") }),
                &["character_id"],
            ),
        ),
        Tool::new(
            "voice_import_card",
            "Import a SillyTavern character card as a narrative phase, from a file `path` \
             or from raw `json`. The card is stored byte for byte and never rewritten; a \
             distilled voice spec is derived from it. Importing a second card for an \
             existing character adds another phase rather than forking the character, so \
             pass `character_id` or `character_key` when the character already exists.",
            schema(
                json!({
                    "path": p_str("Path to a card JSON (or PNG-adjacent JSON) file"),
                    "json": p_str("Raw card JSON, as an alternative to `path`"),
                    "character_id": p_str("Attach to this existing character (UUID)"),
                    "character_key": p_str("Portable key of the character to reuse or create"),
                    "character_name": p_str("Display name (defaults to the card's own name)"),
                    "phase_key": p_str("Portable key of the new phase (default \"default\")"),
                    "phase_name": p_str("Display name of the new phase"),
                    "phase_index": p_int("Narrative order, 0-based"),
                    "project_id": p_str(
                        "Link the character into this project AND make the imported phase \
                         that project's default phase for it. Deliberately not taken from \
                         the session project: it repoints the voice used wherever no \
                         boundary applies, so say so explicitly",
                    ),
                    "set_as_default_phase": p_bool(
                        "Make this the phase used where no boundary applies",
                    ),
                }),
                &[],
            ),
        ),
        Tool::new("voice_mark_phase_boundary", MARK_PHASE_BOUNDARY_DESCRIPTION, {
            // `decided_by` is deliberately absent from this schema: it is
            // forced to 'agent' server-side. See `mark_boundary_request`.
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "character_id": p_str("Character UUID whose phase changes"),
                    "phase_id": p_str("Phase UUID that takes effect. Explicit, always"),
                    "file_id": p_str("Project file UUID the boundary applies within"),
                    "from_segment_id": p_str(
                        "Segment UUID the transition starts at. The boundary is anchored to \
                         this segment and follows it if the file is re-imported",
                    ),
                    "note": p_str(
                        "Why you judged the phase to change here. Optional to the schema, \
                         expected of you: this is the audit trail a human reviews",
                    ),
                }),
                &["character_id", "phase_id", "file_id", "from_segment_id"],
            )
        }),
        Tool::new(
            "voice_list_boundaries",
            "List recorded phase boundaries with the health of each anchor. A boundary \
             whose anchor segment no longer exists is reported as `needs_reanchor` and is \
             excluded from materialization until a human re-marks it — it is never silently \
             applied at a stale position. `decided_by` says whether a human or an agent \
             recorded it.",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "file_id": p_str("Narrow to one project file (UUID)"),
                }),
                &[],
            ),
        ),
        Tool::new(
            "voice_clear_phase_boundary",
            "Remove a phase boundary and re-project the file it was in. Segments do not \
             keep a phase they only had because of the removed boundary: they fall back to \
             the previous boundary, then to the character's default phase, then to none. \
             This is the reverse of `voice_mark_phase_boundary`.",
            schema(
                json!({ "boundary_id": p_str("Boundary UUID") }),
                &["boundary_id"],
            ),
        ),
        Tool::new(
            "voice_unattributed_speakers",
            "List speaker tags found in imported files that no alias resolves to a \
             character, with occurrence counts — the attribution work queue. HouseCat never \
             invents a character from a tag; resolve them with `voice_add_alias` (for a \
             recurring tag) or `voice_set_speaker` (for one segment).",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "file_id": p_str("Narrow to one project file (UUID)"),
                }),
                &[],
            ),
        ),
        Tool::new(
            "voice_set_speaker",
            "Attribute one segment to a character, or clear its attribution by omitting \
             `character_id`. Recorded with source `manual`, which outranks alias resolution \
             and is not overwritten by later passes. The segment's file is re-projected \
             afterwards so the segment picks up whichever phase governs its position.",
            schema(
                json!({
                    "segment_id": p_str("Segment UUID"),
                    "character_id": p_str("Character UUID; omit to clear the attribution"),
                }),
                &["segment_id"],
            ),
        ),
        Tool::new(
            "voice_add_alias",
            "Map a raw speaker tag to a character, then re-run alias resolution over the \
             project. One tag resolves to at most one character. Aliases are project-scoped \
             by default; pass `global: true` to make the tag resolve in every project. \
             Matching is exact on the normalized tag — no fuzzy matching, no guessing.",
            schema(
                json!({
                    "character_id": p_str("Character UUID the tag resolves to"),
                    "alias": p_str("The raw speaker tag, exactly as it appears in the file"),
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "global": p_bool("Make the alias apply in every project"),
                    "resolve": p_bool("Re-run resolution over the project afterwards (default true)"),
                }),
                &["character_id", "alias"],
            ),
        ),
        Tool::new(
            "voice_few_shot",
            "Retrieve past translations in one character's voice, to use as few-shot \
             examples when translating. Give a `segment_id` to use that segment's own voice \
             scope and source text, or state `character_key` (and optionally `phase_key`) \
             with `text`. Only translation units stored in that exact voice are returned; \
             it never falls back to voice-neutral examples, because a neutral example \
             teaches neutral voice. Fewer results than requested — including none — is a \
             correct answer, not an error.",
            schema(
                json!({
                    "project_id": p_str(SESSION_PROJECT_NOTE),
                    "segment_id": p_str("Segment UUID to take the voice scope and text from"),
                    "character_key": p_str("Character key, when no segment_id is given"),
                    "phase_key": p_str("Phase key, narrowing to one phase of that character"),
                    "text": p_str("Source text to rank examples against"),
                    "n": p_int("Maximum examples (capped by the project's few_shot_count)"),
                }),
                &[],
            ),
        ),
    ]
}

/// The wording here is a correctness concern, not polish: a model reads it and
/// acts. It states the one rule that cannot be recovered from the schema —
/// HouseCat never infers a boundary — and asks for the justification and the
/// report-back that make an agent-marked boundary reviewable (risk 9 of the
/// milestone plan).
const MARK_PHASE_BOUNDARY_DESCRIPTION: &str = "Explicitly record that a character enters a \
     narrative phase beginning at a given segment. HouseCat never infers phase boundaries \
     from text — this is a narrative judgment you must make deliberately and justify in \
     `note`. Returns the exact segment range restamped, which you should report to the user. \
     Reversible with `voice_clear_phase_boundary`.";

// ---------------------------------------------------------------------------
// Tool implementations
// ---------------------------------------------------------------------------

impl HousecatMcp {
    async fn dispatch(
        &self,
        name: &str,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        if let Some(action) = housecat_core::services::actions::find(name) {
            return self.run_action(&action.spec, params).await;
        }
        match name {
            "project_open" => self.project_open(params).await,
            "project_list" => self.project_list().await,
            "project_get" => self.project_get(params).await,
            "project_create" => self.project_create(params).await,
            "project_stats" => self.project_stats(params).await,
            "project_files" => self.project_files(params).await,
            "segment_list" => self.segment_list(params).await,
            "segment_get" => self.segment_get(params).await,
            "segment_update" => self.segment_update(params).await,
            "segment_find" => self.segment_find(params).await,
            "segment_edit_v2" => self.segment_edit_v2(params).await,
            "segment_confirm" => self.segment_confirm(params).await,
            "segment_batch_v2" => self.segment_batch_v2(params).await,
            "segment_grid_v2" => self.segment_grid_v2(params).await,
            "segment_undo_v2" => self.segment_undo_v2(params).await,
            "segment_resume_v2" => self.segment_resume_v2(params).await,
            "tm_list" => self.tm_list().await,
            "tm_import_tmx" => self.tm_import_tmx(params).await,
            "tm_import_bilingual" => self.tm_import_bilingual(params).await,
            "tm_export_tmx" => self.tm_export_tmx(params).await,
            "tm_find_matches" => self.tm_find_matches(params).await,
            "tm_concordance" => self.tm_concordance(params).await,
            "project_tm_links" => self.project_tm_links(params).await,
            "project_tm_link" => self.project_tm_link(params).await,
            "project_tm_unlink" => self.project_tm_unlink(params).await,
            "project_tm_relink" => self.project_tm_relink(params).await,
            "glossary_list" => self.glossary_list().await,
            "glossary_entries" => self.glossary_entries(params).await,
            "glossary_match" => self.glossary_match(params).await,
            "glossary_import_tbx" => self.glossary_import_tbx(params).await,
            "glossary_export_tbx" => self.glossary_export_tbx(params).await,
            "project_glossary_links" => self.project_glossary_links(params).await,
            "project_glossary_link" => self.project_glossary_link(params).await,
            "project_glossary_unlink" => self.project_glossary_unlink(params).await,
            "project_glossary_reprioritise" => self.project_glossary_reprioritise(params).await,
            "segmentation_preview" => self.segmentation_preview(params).await,
            "qa_check" => self.qa_check(params).await,
            "character_list" => self.character_list(params).await,
            "character_get" => self.character_get(params).await,
            "prompt_list" => self.prompt_list().await,
            "prompt_render" => self.prompt_render(params).await,
            "pretranslate" => self.pretranslate(params).await,
            "mt_translate" => self.mt_translate(params).await,
            "file_import" => self.file_import(params).await,
            "file_export" => self.file_export(params).await,
            "file_reimport" => self.file_reimport(params).await,
            "segment_variants" => self.segment_variants(params).await,
            "segment_variant_edit" => self.segment_variant_edit(params).await,
            "file_export_preserved" => self.file_export_preserved(params).await,
            "project_backup" => self.project_backup(params).await,
            "project_restore" => self.project_restore(params).await,
            "workspace_snapshot" => self.workspace_snapshot(params).await,
            "workspace_restore" => self.workspace_restore(params).await,
            "git_checkpoint_create" => self.git_checkpoint_create(params).await,
            "voice_list_characters" => self.voice_list_characters(params).await,
            "voice_create_character" => self.voice_create_character(params).await,
            "voice_list_phases" => self.voice_list_phases(params).await,
            "voice_import_card" => self.voice_import_card(params).await,
            "voice_mark_phase_boundary" => self.voice_mark_phase_boundary(params).await,
            "voice_list_boundaries" => self.voice_list_boundaries(params).await,
            "voice_clear_phase_boundary" => self.voice_clear_phase_boundary(params).await,
            "voice_unattributed_speakers" => self.voice_unattributed_speakers(params).await,
            "voice_set_speaker" => self.voice_set_speaker(params).await,
            "voice_add_alias" => self.voice_add_alias(params).await,
            "voice_few_shot" => self.voice_few_shot(params).await,
            other => Err(ErrorData::invalid_params(
                format!("unknown tool: {other}"),
                None,
            )),
        }
    }

    // -- session ----------------------------------------------------------

    async fn project_open(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::ProjectRepository;

        let id = Uuid::parse_str(&req_str(params, "project_id")?).map_err(invalid)?;
        let project = ProjectRepository::new(&self.rt.db)
            .get_project(&id)
            .map_err(internal)?
            .ok_or_else(|| invalid("Project not found"))?;

        self.session.write().await.project_id = Some(id);

        Self::json_response(json!({
            "opened": id.to_string(),
            "name": project.name,
            "path": project.path,
            "source_lang": project.source_lang.to_string(),
            "target_lang": project.target_lang.to_string(),
        }))
    }

    // -- projects ---------------------------------------------------------

    async fn project_list(&self) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::ProjectRepository;
        let projects = ProjectRepository::new(&self.rt.db)
            .list_projects()
            .map_err(internal)?;
        Self::ok(projects)
    }

    async fn project_get(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::ProjectRepository;
        let id = self.project_id(params, &["id", "project_id"]).await?;
        let project = ProjectRepository::new(&self.rt.db)
            .get_project_with_live_stats(&id)
            .map_err(internal)?;
        Self::ok(project)
    }

    async fn project_create(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::ProjectRepository;
        use housecat_core::models::{LanguageCode, Project};

        let name = req_str(params, "name")?;
        let source = LanguageCode::new(&req_str(params, "source_lang")?).map_err(invalid)?;
        let target = LanguageCode::new(&req_str(params, "target_lang")?).map_err(invalid)?;
        let path = PathBuf::from(req_str(params, "path")?);

        if !path.exists() {
            std::fs::create_dir_all(&path).map_err(internal)?;
        }
        if !housecat_core::git::GitRepo::is_repo(&path) {
            housecat_core::git::GitRepo::init(&path).map_err(internal)?;
        }

        let project = Project::new(name, source, target, path);
        ProjectRepository::new(&self.rt.db)
            .create_project(&project)
            .map_err(internal)?;
        Self::ok(project)
    }

    async fn project_stats(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::core::segmentation::word_count;
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::models::SegmentStatus;

        let id = self.project_id(params, &["project_id"]).await?;
        ProjectRepository::new(&self.rt.db)
            .get_project(&id)
            .map_err(internal)?
            .ok_or_else(|| invalid("Project not found"))?;

        let segments = SegmentRepository::new(&self.rt.db)
            .list_segments_by_project(&id)
            .map_err(internal)?;

        let total = segments.len() as u32;
        // Translated is presence, not text; word counts stay text-based.
        let translated = segments.iter().filter(|s| s.target_present).count() as u32;
        let total_words: u32 = segments.iter().map(|s| word_count(&s.source) as u32).sum();
        let translated_words: u32 = segments
            .iter()
            .filter(|s| s.target_present)
            .map(|s| word_count(&s.source) as u32)
            .sum();
        let count_status = |status: SegmentStatus| {
            segments.iter().filter(|s| s.status == status).count() as u32
        };

        Self::json_response(json!({
            "total_segments": total,
            "translated": translated,
            "approved": count_status(SegmentStatus::Approved),
            "draft": count_status(SegmentStatus::Draft),
            "reviewed": count_status(SegmentStatus::Reviewed),
            "locked": segments.iter().filter(|s| s.locked).count() as u32,
            "total_source_words": total_words,
            "translated_source_words": translated_words,
            "segment_progress": if total > 0 {
                (translated as f32 / total as f32) * 100.0
            } else {
                0.0
            },
        }))
    }

    async fn project_files(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::ProjectRepository;
        let id = self.project_id(params, &["project_id"]).await?;
        let files = ProjectRepository::new(&self.rt.db)
            .list_files(&id)
            .map_err(internal)?;
        Self::ok(files)
    }

    // -- segments ---------------------------------------------------------

    async fn segment_list(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::SegmentRepository;

        let id = self.project_id(params, &["project_id"]).await?;
        let limit = opt_u64(params, "limit").unwrap_or(20) as usize;
        let repo = SegmentRepository::new(&self.rt.db);

        let segments = match opt_str(params, "status") {
            Some(raw) => repo
                .list_segments_by_status(&id, parse_status(&raw)?)
                .map_err(internal)?,
            None => repo.list_segments_by_project(&id).map_err(internal)?,
        };

        let total = segments.len();
        let displayed: Vec<_> = segments.into_iter().take(limit).collect();

        Self::json_response(json!({
            "total": total,
            "count": displayed.len(),
            "segments": serde_json::to_value(&displayed).map_err(internal)?,
        }))
    }

    async fn segment_get(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::SegmentRepository;

        let id = Uuid::parse_str(&req_str(params, "id")?).map_err(invalid)?;
        let found = SegmentRepository::new(&self.rt.db)
            .get_segment_with_context(&id)
            .map_err(internal)?;

        match found {
            Some((previous, current, next)) => Self::json_response(json!({
                "previous": serde_json::to_value(&previous).map_err(internal)?,
                "current": serde_json::to_value(&current).map_err(internal)?,
                "next": serde_json::to_value(&next).map_err(internal)?,
            })),
            None => Ok(CallToolResult::error(vec![ContentBlock::text("Segment not found")]).into()),
        }
    }

    async fn segment_update(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::models::{
            ActorId, ApplyOutcome, EditSegmentRequest, FieldChange, OperationId,
            RevisionToken, SegmentPatch, SegmentStatus,
        };
        use housecat_core::services::edit::apply_edit;

        let id = Uuid::parse_str(&req_str(params, "id")?).map_err(invalid)?;
        let operation_id = OperationId(
            Uuid::parse_str(&req_str(params, "operation_id")?).map_err(invalid)?,
        );
        let expected_revision = params.get("expected_revision")
            .and_then(Value::as_i64)
            .ok_or_else(|| invalid("expected_revision must be a caller-supplied integer"))?;
        let target = params
            .get("target")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("missing required argument `target`"))?
            .to_string();
        // Only omission defaults; explicit malformed values must never write.
        let status = match params.get("status") {
            Some(raw) => serde_json::from_value::<SegmentStatus>(raw.clone()).map_err(invalid)?,
            None => SegmentStatus::Translated,
        };

        let outcome = apply_edit(&self.rt.db, &EditSegmentRequest {
            operation_id,
            actor_id: ActorId("mcp:local".into()),
            segment_id: id,
            expected_revision: RevisionToken(expected_revision),
            patch: SegmentPatch {
                target: FieldChange::Set(target),
                status: FieldChange::Set(status),
                ..SegmentPatch::default()
            },
            draft_key: None,
        }).map_err(internal)?;
        let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
        let envelope = json!({"operation_id": operation_id, "outcome": outcome});
        Ok(if applied {
            CallToolResult::structured(envelope)
        } else {
            CallToolResult::structured_error(envelope)
        }.into())
    }

    // -- segments, schema 2 (explicit target presence) ----------------------
    //
    // Arguments are decoded strictly into the core V2 request minus
    // `actor_id`: an unknown field, a caller-supplied actor included, is an
    // invalid-params error before anything is read. The adapter attributes
    // every write to `mcp:local`, as `segment_update` does. Outcomes are the
    // tool's value (structured content); a conflict or rejection is a
    // structured tool error carrying the same envelope, never a protocol error.

    async fn session_or(&self, project_id: Option<Uuid>) -> Result<Uuid, ErrorData> {
        match project_id {
            Some(id) => Ok(id),
            None => self.project_id(&JsonObject::new(), &[]).await,
        }
    }

    async fn segment_edit_v2(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::models::EditSegmentRequestV2;
        use housecat_core::services::edit::apply_edit_v2;

        let request: McpEditRequestV2 = decode_args(params)?;
        let operation_id = request.operation_id;
        let core = EditSegmentRequestV2 {
            operation_id,
            actor_id: mcp_actor(),
            segment_id: request.segment_id,
            expected_revision: request.expected_revision,
            patch: request.patch,
            draft_key: request.draft_key,
        };
        let db = Arc::clone(&self.rt.db);
        let outcome = tokio::task::spawn_blocking(move || apply_edit_v2(&db, &core))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
        outcome_response(json!({"operation_id": operation_id, "outcome": outcome}), applied)
    }

    /// Confirm a segment through the one confirm service the desktop command
    /// and the CLI subcommand also call.
    async fn segment_confirm(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::confirm::{confirm_segment, ConfirmRequest};
        use housecat_core::services::tm_write::ConfirmTmPolicy;

        let request: McpConfirmRequest = decode_args(params)?;
        let core = ConfirmRequest {
            segment_id: request.segment_id,
            actor_id: mcp_actor(),
            operation_id: request.operation_id,
            expected_revision: Some(request.expected_revision),
            policy: request
                .tm_id
                .map(|tm_id| ConfirmTmPolicy::ProjectResource { tm_id }),
        };
        let db = Arc::clone(&self.rt.db);
        let receipt = tokio::task::spawn_blocking(move || confirm_segment(&db, &core))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        Self::ok(receipt)
    }

    async fn segment_batch_v2(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::models::BatchSegmentEditRequestV2;
        use housecat_core::services::batch_edit::apply_segment_batch_v2;

        let request: McpBatchRequestV2 = decode_args(params)?;
        let operation_id = request.operation_id;
        let core = BatchSegmentEditRequestV2 {
            operation_id,
            actor_id: mcp_actor(),
            intent: request.intent,
            project_id: self.session_or(request.project_id).await?,
            changes: request.changes,
        };
        let db = Arc::clone(&self.rt.db);
        let outcome = tokio::task::spawn_blocking(move || apply_segment_batch_v2(&db, &core))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
        outcome_response(json!({"operation_id": operation_id, "outcome": outcome}), applied)
    }

    async fn segment_grid_v2(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::models::GridPropagationRequestV2;
        use housecat_core::services::batch_edit::apply_grid_propagation_v2;

        let request: McpGridRequestV2 = decode_args(params)?;
        let operation_id = request.operation_id;
        let core = GridPropagationRequestV2 {
            operation_id,
            actor_id: mcp_actor(),
            project_id: self.session_or(request.project_id).await?,
            scope_file_id: request.scope_file_id,
            groups: request.groups,
        };
        let db = Arc::clone(&self.rt.db);
        let outcome = tokio::task::spawn_blocking(move || apply_grid_propagation_v2(&db, &core))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
        outcome_response(json!({"operation_id": operation_id, "outcome": outcome}), applied)
    }

    async fn segment_undo_v2(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::models::UndoSegmentBatchRequestV2;
        use housecat_core::services::batch_edit::undo_segment_batch_v2;

        let request: McpUndoRequestV2 = decode_args(params)?;
        let operation_id = request.operation_id;
        let core = UndoSegmentBatchRequestV2 {
            operation_id,
            actor_id: mcp_actor(),
            project_id: self.session_or(request.project_id).await?,
            original_operation_id: request.original_operation_id,
        };
        let db = Arc::clone(&self.rt.db);
        let outcome = tokio::task::spawn_blocking(move || undo_segment_batch_v2(&db, &core))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        let applied = matches!(&outcome, ApplyOutcome::Applied { .. });
        outcome_response(json!({"operation_id": operation_id, "outcome": outcome}), applied)
    }

    async fn segment_resume_v2(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::models::{ResumeBatchOperationRequest, ResumedBatchOutcome};
        use housecat_core::services::batch_edit::resume_batch_operation_v2;

        let request: McpResumeRequestV2 = decode_args(params)?;
        let operation_id = request.operation_id;
        let core = ResumeBatchOperationRequest {
            operation_id,
            project_id: self.session_or(request.project_id).await?,
            actor_id: mcp_actor(),
        };
        let db = Arc::clone(&self.rt.db);
        let outcome = tokio::task::spawn_blocking(move || resume_batch_operation_v2(&db, &core))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        let applied = match &outcome {
            ResumedBatchOutcome::V1(outcome) => matches!(outcome, ApplyOutcome::Applied { .. }),
            ResumedBatchOutcome::V2(outcome) => matches!(outcome, ApplyOutcome::Applied { .. }),
        };
        outcome_response(json!({"operation_id": operation_id, "outcome": outcome}), applied)
    }

    async fn segment_find(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::SegmentRepository;
        use housecat_core::services::find_replace::{
            build_pattern, replace_in_project, ReplaceOptions, ReplaceReport,
        };

        let project_id = self.project_id(params, &["project_id"]).await?;
        let find = req_str(params, "find")?;
        // An empty replacement is a real replacement (it empties the text
        // and leaves the target present), so `""` is not read as "absent".
        let replace = params
            .get("replace")
            .and_then(Value::as_str)
            .map(str::to_string);
        let use_regex = opt_bool(params, "regex").unwrap_or(false);
        let case_sensitive = opt_bool(params, "case_sensitive").unwrap_or(false);

        let pattern = build_pattern(&find, use_regex, case_sensitive)
            .map_err(|e| invalid(format!("Invalid pattern: {e}")))?;

        let repo = SegmentRepository::new(&self.rt.db);
        let segments = repo
            .list_segments_by_project(&project_id)
            .map_err(internal)?;

        let mut matches = Vec::new();
        for segment in &segments {
            for m in pattern.find_iter(&segment.target) {
                matches.push(json!({
                    "segment_id": segment.id.to_string(),
                    "segment_index": segment.index,
                    "matched": m.as_str(),
                }));
            }
        }
        // `replace` goes through the shared service: one journaled schema-2
        // edit per changed segment carrying the exact pair, absent targets
        // untouched, an emptied target present-empty. The actor is the
        // adapter's, as for every other MCP write.
        let report = match replace {
            Some(repl) => {
                let db = Arc::clone(&self.rt.db);
                let actor = mcp_actor();
                tokio::task::spawn_blocking(move || {
                    replace_in_project(&db, &actor, project_id, &pattern, &repl, ReplaceOptions::default())
                })
                .await
                .map_err(internal)?
                .map_err(internal)?
            }
            None => ReplaceReport::default(),
        };

        Self::json_response(json!({
            "total_matches": matches.len(),
            "replaced": report.applied.len(),
            "matches": matches,
            "replacements": report.applied,
            "skipped": report.skipped,
        }))
    }

    // -- translation memory ------------------------------------------------

    async fn tm_list(&self) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::TmRepository;
        let tms = TmRepository::new(&self.rt.db)
            .list_tms()
            .map_err(internal)?;
        Self::ok(tms)
    }

    async fn tm_import_tmx(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::tmx_io;

        let tm_id = req_uuid(params, "tm_id")?;
        let file_path = PathBuf::from(req_str(params, "file_path")?);
        let db = Arc::clone(&self.rt.db);
        let imported =
            tokio::task::spawn_blocking(move || tmx_io::import_tmx(&db, tm_id, &file_path, None))
                .await
                .map_err(internal)?
                .map_err(internal)?;
        Self::ok(json!({ "tm_id": tm_id, "imported": imported }))
    }

    /// The same bilingual import the desktop command and the CLI call.
    async fn tm_import_bilingual(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::bilingual_import;

        let tm_id = req_uuid(params, "tm_id")?;
        let file_path = PathBuf::from(req_str(params, "file_path")?);
        let db = Arc::clone(&self.rt.db);
        let imported = tokio::task::spawn_blocking(move || {
            bilingual_import::import_bilingual_to_tm(&db, tm_id, &file_path, None)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
        Self::ok(json!({ "tm_id": tm_id, "imported": imported }))
    }

    async fn tm_export_tmx(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::tmx_io;

        let tm_id = req_uuid(params, "tm_id")?;
        let output_path = req_str(params, "output_path")?;
        let path = PathBuf::from(&output_path);
        let db = Arc::clone(&self.rt.db);
        tokio::task::spawn_blocking(move || tmx_io::export_tmx(&db, tm_id, &path))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        Self::ok(json!({ "tm_id": tm_id, "exported": output_path }))
    }

    async fn tm_find_matches(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::tm_match::{self, TmMatchQuery};

        let project_id = self.project_id(params, &["project_id"]).await?;
        let query = TmMatchQuery {
            source_text: req_str(params, "text")?,
            source_lang: req_str(params, "source_lang")?,
            target_lang: req_str(params, "target_lang")?,
            tm_ids: str_list(params, "tm_ids"),
            project_id: project_id.to_string(),
            preceding_source: opt_str(params, "preceding"),
            following_source: opt_str(params, "following"),
            fuzzy_threshold: opt_u64(params, "threshold").map(|v| v as u8),
            // Optional, and absent by default: a query carrying neither of
            // these returns before the engine touches voice at all, so an
            // existing caller's results are unchanged.
            segment_id: opt_str(params, "segment_id"),
            voice_scope: None,
        };

        let matches = tm_match::find_matches(&self.rt.db, &query).map_err(internal)?;
        Self::ok(matches)
    }

    async fn tm_concordance(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::tm_match::{self, ConcordanceQuery};

        let query = ConcordanceQuery {
            query: req_str(params, "query")?,
            source_lang: req_str(params, "source_lang")?,
            target_lang: req_str(params, "target_lang")?,
            tm_ids: str_list(params, "tm_ids"),
            limit: opt_u64(params, "limit").map(|v| v as usize),
        };

        let results = tm_match::concordance_search(&self.rt.db, &query).map_err(internal)?;
        Self::ok(results)
    }

    // -- which memories a project has (L04-06) -----------------------------

    async fn project_tm_links(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let links = project_resources::list_tm_links(&self.rt.db, &project_id).map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    async fn project_tm_link(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let tm_id = req_uuid(params, "tm_id")?;
        let links = project_resources::link_tm(
            &self.rt.db,
            &project_id,
            &tm_id,
            opt_i64(params, "priority").map(|value| value as i32),
            opt_bool(params, "read_only").unwrap_or(false),
        )
        .map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    async fn project_tm_unlink(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let tm_id = req_uuid(params, "tm_id")?;
        let links =
            project_resources::unlink_tm(&self.rt.db, &project_id, &tm_id).map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    async fn project_tm_relink(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let tm_id = req_uuid(params, "tm_id")?;
        let links = project_resources::set_tm_link(
            &self.rt.db,
            &project_id,
            &tm_id,
            opt_i64(params, "priority").map(|value| value as i32),
            opt_bool(params, "read_only"),
        )
        .map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    // -- which glossaries a project has (L05-04) ---------------------------

    async fn project_glossary_links(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let links =
            project_resources::list_glossary_links(&self.rt.db, &project_id).map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    async fn project_glossary_link(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let glossary_id = req_uuid(params, "glossary_id")?;
        let links = project_resources::link_glossary(
            &self.rt.db,
            &project_id,
            &glossary_id,
            opt_i64(params, "priority").map(|value| value as i32),
        )
        .map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    async fn project_glossary_unlink(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let glossary_id = req_uuid(params, "glossary_id")?;
        let links = project_resources::unlink_glossary(&self.rt.db, &project_id, &glossary_id)
            .map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    async fn project_glossary_reprioritise(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::project_resources;
        let project_id = self.project_id(params, &["project_id"]).await?;
        let glossary_id = req_uuid(params, "glossary_id")?;
        let priority = opt_i64(params, "priority").ok_or_else(|| {
            ErrorData::invalid_params("priority is required".to_string(), None)
        })? as i32;
        let links = project_resources::set_glossary_link_priority(
            &self.rt.db,
            &project_id,
            &glossary_id,
            priority,
        )
        .map_err(internal)?;
        Self::ok(json!({ "links": links }))
    }

    // -- glossary ----------------------------------------------------------

    async fn glossary_list(&self) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::GlossaryRepository;
        let glossaries = GlossaryRepository::new(&self.rt.db)
            .list_glossaries()
            .map_err(internal)?;
        Self::ok(glossaries)
    }

    async fn glossary_entries(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::GlossaryRepository;
        let id = Uuid::parse_str(&req_str(params, "glossary_id")?).map_err(invalid)?;
        let entries = GlossaryRepository::new(&self.rt.db)
            .list_entries(&id)
            .map_err(internal)?;
        Self::ok(entries)
    }

    async fn glossary_match(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        let text = req_str(params, "text")?;
        let target = opt_str(params, "target");
        let project_id = self.project_id(params, &["project_id"]).await?;
        let db = Arc::clone(&self.rt.db);
        // The MCP tool is a thin caller of the one recognizer, like the CLI
        // subcommand and the desktop command.
        let recognized = tokio::task::spawn_blocking(move || {
            housecat_core::services::terminology::recognize_project_text(
                &db,
                &project_id,
                &text,
                target.as_deref(),
            )
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
        Self::ok(recognized)
    }

    async fn glossary_import_tbx(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::glossary_io;

        let glossary_id = req_uuid(params, "glossary_id")?;
        let file_path = PathBuf::from(req_str(params, "file_path")?);
        let db = Arc::clone(&self.rt.db);
        let imported = tokio::task::spawn_blocking(move || {
            glossary_io::import_tbx(&db, glossary_id, &file_path)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
        Self::ok(json!({ "glossary_id": glossary_id, "imported": imported }))
    }

    async fn glossary_export_tbx(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::glossary_io;

        let glossary_id = req_uuid(params, "glossary_id")?;
        let output_path = req_str(params, "output_path")?;
        let path = PathBuf::from(&output_path);
        let db = Arc::clone(&self.rt.db);
        tokio::task::spawn_blocking(move || glossary_io::export_tbx(&db, glossary_id, &path))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        Self::ok(json!({ "glossary_id": glossary_id, "exported": output_path }))
    }

    // -- QA ----------------------------------------------------------------

    /// The preview API, reachable by an agent. Reads the project row and
    /// nothing else; writes nothing at all.
    async fn segmentation_preview(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::segmentation::preview_for_project;

        let project_id = self.project_id(params, &["project_id"]).await?;
        let text = req_str(params, "text")?;
        let db = Arc::clone(&self.rt.db);
        let result =
            tokio::task::spawn_blocking(move || preview_for_project(&db, project_id, &text))
                .await
                .map_err(internal)?
                .map_err(internal)?;
        Self::ok(result)
    }

    async fn qa_check(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::qa;

        if let Some(raw) = opt_str(params, "segment_id") {
            let id = Uuid::parse_str(&raw).map_err(invalid)?;
            let db = Arc::clone(&self.rt.db);
            let result = tokio::task::spawn_blocking(move || qa::run_segment_qa(&db, &id, None))
                .await
                .map_err(internal)?
                .map_err(internal)?;
            return Self::ok(result);
        }

        let project_id = self.project_id(params, &["project_id"]).await?;
        let db = Arc::clone(&self.rt.db);
        let result = tokio::task::spawn_blocking(move || {
            qa::run_project_qa(&db, &project_id, None)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
        Self::ok(result)
    }

    // -- character cards ---------------------------------------------------

    async fn character_list(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::character::CharacterCardManager;
        let path = self.project_path(params).await?;
        let cards = CharacterCardManager::new(&path)
            .list_cards(None)
            .map_err(internal)?;
        Self::ok(cards)
    }

    async fn character_get(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::character::CharacterCardManager;
        let path = self.project_path(params).await?;
        let id = req_str(params, "id")?;
        let card = CharacterCardManager::new(&path)
            .get_card(&id)
            .map_err(internal)?;
        Self::ok(card)
    }

    // -- prompts -----------------------------------------------------------

    async fn prompt_list(&self) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::PromptRepository;
        use housecat_core::models::TranslationPrompt;
        use std::collections::HashMap;

        let prompts = PromptRepository::new(&self.rt.db)
            .list_prompts()
            .map_err(internal)?;

        let mut latest: HashMap<String, &TranslationPrompt> = HashMap::new();
        for p in prompts.iter().filter(|p| !p.is_deleted) {
            latest
                .entry(p.name.clone())
                .and_modify(|best| {
                    if p.version > best.version {
                        *best = p;
                    }
                })
                .or_insert(p);
        }

        let mut summaries: Vec<_> = latest
            .values()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "version": p.version,
                    "model_target": p.model_target,
                    "updated_at": p.updated_at,
                })
            })
            .collect();
        summaries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));

        Self::json_response(Value::Array(summaries))
    }

    async fn prompt_render(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::PromptRepository;
        use housecat_core::models::PromptContext;

        let id = Uuid::parse_str(&req_str(params, "id")?).map_err(invalid)?;
        let source = req_str(params, "source")?;
        let prompt = PromptRepository::new(&self.rt.db)
            .get_prompt(&id)
            .map_err(internal)?
            .ok_or_else(|| invalid("Prompt not found"))?;

        let ctx = PromptContext::new(source)
            .with_target(opt_str(params, "target").unwrap_or_default())
            .with_character(opt_str(params, "character").unwrap_or_default())
            .with_context(
                opt_str(params, "context_before"),
                opt_str(params, "context_after"),
            );

        Self::json_response(json!({
            "system_prompt": prompt.system_prompt,
            "rendered_prompt": prompt.render_template(&ctx),
        }))
    }

    // -- pre-translation ---------------------------------------------------

    /// Thin wrapper over the shared service; the algorithm itself lives in
    /// `housecat_core::services::pretranslate` and must not be duplicated here.
    async fn pretranslate(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::pretranslate::{self, PreTranslationSettings};

        let project_id = self.project_id(params, &["project_id"]).await?;
        let tm_ids = parse_uuids(&str_list(params, "tm_ids"))?;

        let defaults = PreTranslationSettings::default();
        let settings = PreTranslationSettings {
            tm_threshold: opt_u64(params, "threshold")
                .map(|v| v as u8)
                .unwrap_or(defaults.tm_threshold),
            apply_exact_matches: opt_bool(params, "apply_exact_matches")
                .unwrap_or(defaults.apply_exact_matches),
            apply_fuzzy_matches: opt_bool(params, "apply_fuzzy_matches")
                .unwrap_or(defaults.apply_fuzzy_matches),
            // MT fallback is not wired into the service yet; keep it off so
            // the reported counts stay honest.
            apply_mt: false,
            mt_provider: None,
            only_untranslated: opt_bool(params, "only_untranslated")
                .unwrap_or(defaults.only_untranslated),
            lock_after: opt_bool(params, "lock").unwrap_or(defaults.lock_after),
            target_status: opt_str(params, "status").unwrap_or(defaults.target_status),
        };

        let result = pretranslate::pretranslate_project(&self.rt.db, project_id, &tm_ids, &settings)
            .map_err(internal)?;
        Self::ok(result)
    }

    // -- machine translation ----------------------------------------------

    async fn mt_translate(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::mt::{
            DeepLProvider, Formality, GlossaryHint, MtProvider, OllamaProvider, OpenAIProvider,
            TranslationRequest,
        };

        let provider_name = req_str(params, "provider")?;
        let text = req_str(params, "text")?;
        let source_lang = req_str(params, "source_lang")?;
        let target_lang = req_str(params, "target_lang")?;
        let model = opt_str(params, "model");
        let endpoint = opt_str(params, "endpoint");

        let supplied: Vec<GlossaryHint> = match params.get("glossary") {
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|e| invalid(format!("invalid `glossary`: {e}")))?,
            None => Vec::new(),
        };
        // Caller-supplied hints win. With none, the project's own terminology
        // fills them in through the one recognizer, so an MT provider is told
        // about exactly the terms QA will check. Without a project either, the
        // request carries no hints, as before.
        let glossary_hints = if supplied.is_empty() {
            match self.project_id(params, &["project_id"]).await {
                Err(_) => Vec::new(),
                Ok(project_id) => {
                    let db = Arc::clone(&self.rt.db);
                    let source = text.clone();
                    tokio::task::spawn_blocking(move || {
                        housecat_core::services::terminology::glossary_hints_for_source(
                            &db,
                            &project_id,
                            &source,
                        )
                    })
                    .await
                    .map_err(internal)?
                    .map_err(internal)?
                }
            }
        } else {
            supplied
        };

        let formality = opt_str(params, "formality").map(|f| match f.as_str() {
            "formal" => Formality::Formal,
            "informal" => Formality::Informal,
            _ => Formality::Default,
        });

        // An explicit key wins; otherwise fall back to the OS credential store
        // so a configured desktop install works without repeating secrets over
        // the wire.
        let api_key = match opt_str(params, "api_key") {
            Some(key) => Some(key),
            None => crate::keys::resolve_api_key(&provider_name).await,
        };

        let request = |formality| TranslationRequest {
            text: text.clone(),
            source_lang: source_lang.clone(),
            target_lang: target_lang.clone(),
            formality,
            context: None,
            glossary_hints: glossary_hints.clone(),
        };

        let response = match provider_name.as_str() {
            "deepl" => {
                let key = api_key.ok_or_else(|| {
                    invalid("DeepL requires `api_key` (or a stored DeepL key)")
                })?;
                DeepLProvider::new(key)
                    .translate(&request(formality))
                    .await
                    .map_err(internal)?
            }
            "openai" | "openai_compatible" => {
                let provider = OpenAIProvider::new(api_key.unwrap_or_default(), model);
                let provider = match endpoint {
                    Some(url) => provider.with_base_url(url),
                    None => provider,
                };
                provider
                    .translate(&request(None))
                    .await
                    .map_err(internal)?
            }
            "ollama" => OllamaProvider::new(endpoint, model)
                .translate(&request(None))
                .await
                .map_err(internal)?,
            other => {
                return Err(invalid(format!(
                    "unknown MT provider `{other}`; expected deepl, openai, openai_compatible or ollama"
                )))
            }
        };

        Self::ok(response)
    }

    // -- files -------------------------------------------------------------

    async fn file_import(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::file_io::{self, OutsidePlacement};

        let project_id = self.project_id(params, &["project_id"]).await?;
        let path = PathBuf::from(req_str(params, "file_path")?);
        // One implementation for desktop, CLI and MCP: an agent importing a
        // file reaches the same database state a human does. A path the
        // project already holds is reconciled, not duplicated.
        let outcome = file_io::import_file(
            &self.rt.db,
            project_id,
            &path,
            OutsidePlacement::ReferenceInPlace,
            "mcp:reimport",
        )
        .map_err(|error| match error {
            file_io::FileIoError::ProjectNotFound => invalid("Project not found"),
            other => internal(other),
        })?;
        Self::json_response(crate::cli::file::import_outcome_json(&outcome).map_err(internal)?)
    }

    async fn file_export(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::models::FileFormat;
        use housecat_core::parser::{segments_to_parsed_file, write_file_by_format};

        let file_id = Uuid::parse_str(&req_str(params, "file_id")?).map_err(invalid)?;
        let output_path = PathBuf::from(req_str(params, "output_path")?);

        let file_info = ProjectRepository::new(&self.rt.db)
            .get_file(&file_id)
            .map_err(internal)?
            .ok_or_else(|| invalid("File not found"))?;

        let format = match opt_str(params, "format") {
            Some(raw) => match raw.as_str() {
                // `from_extension` has no spelling for these two.
                "android_xml" => FileFormat::AndroidXml,
                "sdlxliff" => FileFormat::SdlXliff,
                other => match FileFormat::from_extension(other) {
                    FileFormat::Unknown => {
                        return Err(invalid(format!("unsupported export format `{other}`")))
                    }
                    known => known,
                },
            },
            None => file_info.format,
        };

        let segments = SegmentRepository::new(&self.rt.db)
            .list_segments_by_file(&file_id)
            .map_err(internal)?;

        // The stored template describes the document this file came from, so it
        // only applies when writing that same format back.
        let template = if format == file_info.format {
            file_info.metadata.clone()
        } else {
            Default::default()
        };
        let mut parsed = segments_to_parsed_file(&segments, format, &file_info.filename, &template)
            .map_err(internal)?;
        // A plural form is a variant row, not metadata.
        housecat_core::services::variant::project_file_variants(&self.rt.db, &segments, &mut parsed)
            .map_err(internal)?;
        // The project's declared pair covers a file imported before languages
        // were persisted, and a cross-format export, which drops the source
        // format's properties along with its template.
        if let Ok(Some(project)) =
            ProjectRepository::new(&self.rt.db).get_project(&file_info.project_id)
        {
            housecat_core::parser::apply_project_language_fallback(
                &mut parsed,
                project.source_lang.as_str(),
                project.target_lang.as_str(),
            );
        }
        write_file_by_format(&output_path, &parsed).map_err(internal)?;

        Self::json_response(json!({
            "exported": output_path.to_string_lossy(),
            "segment_count": segments.len(),
            "format": format,
        }))
    }

    /// L08-04: the third adapter over `services::variant`. Before this, a
    /// plural form beyond zero could not be written by anything at all.
    async fn segment_variants(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        let unit_id = req_uuid(params, "unit_id")?;
        let variants = housecat_core::services::variant::read_unit_variants(&self.rt.db, unit_id)
            .map_err(internal)?;
        Self::json_response(serde_json::to_value(variants).map_err(internal)?)
    }

    async fn segment_variant_edit(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::models::{
            ApplyOutcome, EditDocumentVariantRequest, OperationId, RevisionToken, VariantContent,
        };
        let unit_id = req_uuid(params, "unit_id")?;
        let variant_id = req_uuid(params, "variant_id")?;
        let operation_id = OperationId(req_uuid(params, "operation_id")?);
        let text = req_str(params, "text")?;
        let expected_variant_revision = opt_i64(params, "expected_variant_revision")
            .ok_or_else(|| invalid("missing required argument `expected_variant_revision`"))?;
        let expected_source_epoch = opt_i64(params, "expected_source_epoch")
            .ok_or_else(|| invalid("missing required argument `expected_source_epoch`"))?;
        // The unit read supplies the file the edit is scoped to, so a caller
        // never has to restate a file id it did not choose.
        let unit = housecat_core::services::variant::read_unit_variants(&self.rt.db, unit_id)
            .map_err(internal)?
            .ok_or_else(|| invalid(format!("segment {unit_id} has no editable variants")))?;
        let outcome = housecat_core::services::variant::edit_document_variant(
            &self.rt.db,
            &EditDocumentVariantRequest {
                operation_id,
                actor_id: mcp_actor(),
                file_id: unit.unit.file_id,
                unit_id,
                variant_id,
                content: VariantContent::text(text),
                expected_variant_revision: RevisionToken(expected_variant_revision),
                expected_source_epoch: RevisionToken(expected_source_epoch),
                draft_key: None,
            },
        )
        .map_err(internal)?;
        let applied = matches!(outcome, ApplyOutcome::Applied { .. });
        outcome_response(
            json!({
                "operation_id": operation_id,
                "outcome": serde_json::to_value(&outcome).map_err(internal)?,
            }),
            applied,
        )
    }

    /// L02-11: the third adapter over `services::reconcile`. Before this,
    /// neither headless surface could reimport at all.
    async fn file_reimport(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        let file_id = Uuid::parse_str(&req_str(params, "file_id")?).map_err(invalid)?;
        // The same body the CLI subcommand runs; the service does the work.
        let receipt =
            crate::cli::file::reconcile(&self.rt.db, file_id, "mcp:reimport").map_err(internal)?;
        Self::json_response(crate::cli::file::reimport_json(&receipt).map_err(internal)?)
    }

    async fn file_export_preserved(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        let file_id = Uuid::parse_str(&req_str(params, "file_id")?).map_err(invalid)?;
        let output_path = PathBuf::from(req_str(params, "output_path")?);
        // The same body the CLI subcommand runs; the service does the work.
        let receipt = crate::cli::file::export_preserved(&self.rt.db, file_id, &output_path)
            .map_err(internal)?;
        Self::json_response(serde_json::to_value(receipt).map_err(internal)?)
    }

    // -- archives ----------------------------------------------------------

    async fn project_backup(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        let project_id = self.project_id(params, &["project_id"]).await?;
        let destination = PathBuf::from(req_str(params, "destination")?);
        let store = housecat_core::db::archive_store::AssetStore::for_database(&self.rt.db);
        let receipt = housecat_core::services::archive::backup_project_v3(&self.rt.db, &store, project_id, &destination).map_err(internal)?;
        Self::json_response(json!({
            "project_id": project_id.to_string(),
            "destination": destination.to_string_lossy(),
            "snapshot_id": receipt.snapshot_id.to_string(),
            "members": receipt.members.len(),
        }))
    }

    async fn project_restore(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        let archive = PathBuf::from(req_str(params, "archive")?);
        let store = housecat_core::db::archive_store::AssetStore::for_database(&self.rt.db);
        // The archive's manifest decides the reader, never the caller.
        let project_id = if housecat_core::services::archive::is_successor_archive(&archive).map_err(internal)? {
            let root = self.rt.db.path().parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
            housecat_core::services::archive::restore_project_v3(&self.rt.db, &store, &archive, &root).map_err(internal)?.project_id
        } else {
            housecat_core::db::restore_project(&self.rt.db, &archive).map_err(internal)?
        };
        Self::json_response(json!({ "project_id": project_id.to_string(), "archive": archive.to_string_lossy() }))
    }

    async fn workspace_snapshot(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        let destination = PathBuf::from(req_str(params, "destination")?);
        let store = housecat_core::db::archive_store::AssetStore::for_database(&self.rt.db);
        housecat_core::services::workspace_snapshot::snapshot_workspace(&self.rt.db, &store, &destination).map_err(internal)?;
        Self::json_response(json!({ "destination": destination.to_string_lossy() }))
    }

    async fn workspace_restore(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        let archive = PathBuf::from(req_str(params, "archive")?);
        let workspace_dir = PathBuf::from(req_str(params, "workspace_dir")?);
        housecat_core::services::workspace_snapshot::restore_workspace_snapshot(&archive, &workspace_dir).map_err(internal)?;
        Self::json_response(json!({ "archive": archive.to_string_lossy(), "workspace_dir": workspace_dir.to_string_lossy(), "activated": false }))
    }

    // -- git ---------------------------------------------------------------

    async fn git_checkpoint_create(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::git::GitRepo;

        let path = self.project_path(params).await?;
        let message = req_str(params, "message")?;

        let repo = GitRepo::open(&path).map_err(internal)?;
        let commit = repo.create_checkpoint(&message).map_err(internal)?;

        Self::json_response(json!({ "commit": commit, "path": path.to_string_lossy() }))
    }

    // -- voice -------------------------------------------------------------
    //
    // Every tool below parses arguments, calls `housecat_core::services::voice`
    // or `::character`, and serializes what came back. No phase is decided, no
    // speaker is guessed and no boundary is derived here.

    async fn voice_list_characters(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::character;

        let whole_library = opt_bool(params, "all").unwrap_or(false);
        let project_id = self.optional_project_id(params, &["project_id"]).await?;

        let characters = match (whole_library, project_id) {
            (false, Some(id)) => {
                character::list_characters_for_project(&self.rt.db, &id).map_err(internal)?
            }
            _ => character::list_characters(&self.rt.db).map_err(internal)?,
        };
        Self::ok(characters)
    }

    async fn voice_create_character(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::character;

        let key = req_str(params, "key")?;
        let name = req_str(params, "name")?;
        let mut created = character::create_character(&self.rt.db, &key, &name).map_err(internal)?;

        let series = opt_str(params, "series");
        let description = opt_str(params, "description");
        let notes = opt_str(params, "notes");
        let is_placeholder = opt_bool(params, "is_placeholder");
        if series.is_some() || description.is_some() || notes.is_some() || is_placeholder.is_some() {
            created.series = series;
            created.description = description;
            created.notes = notes;
            created.is_placeholder = is_placeholder.unwrap_or(false);
            character::update_character(&self.rt.db, &created).map_err(internal)?;
        }

        // Characters are library-global; the link is what makes one show up in
        // a project's character list.
        let project_id = self.optional_project_id(params, &["project_id"]).await?;
        let linked = match (opt_bool(params, "link_project").unwrap_or(true), project_id) {
            (true, Some(id)) => {
                character::link_to_project(&self.rt.db, &id, &created.id, None).map_err(internal)?;
                Some(id.to_string())
            }
            _ => None,
        };

        Self::json_response(json!({
            "character": serde_json::to_value(&created).map_err(internal)?,
            "linked_to_project": linked,
        }))
    }

    async fn voice_list_phases(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::character;
        let character_id = req_uuid(params, "character_id")?;
        let phases = character::list_phases(&self.rt.db, &character_id).map_err(internal)?;
        Self::ok(phases)
    }

    async fn voice_import_card(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::character::{self, CardImport};

        let opts = CardImport {
            character_id: opt_uuid(params, "character_id")?,
            character_key: opt_str(params, "character_key"),
            character_name: opt_str(params, "character_name"),
            phase_key: opt_str(params, "phase_key"),
            phase_name: opt_str(params, "phase_name"),
            phase_index: opt_i64(params, "phase_index").map(|v| v as i32),
            // Explicit only, with no session fallback: linking here also
            // repoints `project_characters.default_phase_id` at the phase just
            // imported, which silently changes the voice every unbounded
            // segment of that character is matched in. A side effect that large
            // is not something an open session should imply.
            project_id: opt_uuid(params, "project_id")?,
            set_as_default_phase: opt_bool(params, "set_as_default_phase").unwrap_or(false),
        };

        // A model asked for "raw JSON" often supplies the object itself rather
        // than a string, so accept both spellings.
        let raw_json = match params.get("json") {
            Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
            Some(value @ Value::Object(_)) => Some(serde_json::to_string(value).map_err(internal)?),
            _ => None,
        };

        let imported = match (opt_str(params, "path"), raw_json) {
            (Some(path), _) => {
                character::import_sillytavern_file(&self.rt.db, std::path::Path::new(&path), &opts)
            }
            (None, Some(text)) => character::import_sillytavern_card(&self.rt.db, &text, &opts),
            (None, None) => return Err(invalid("supply either `path` or `json`")),
        }
        .map_err(internal)?;

        Self::json_response(json!({
            "character": serde_json::to_value(&imported.character).map_err(internal)?,
            "phase": serde_json::to_value(&imported.phase).map_err(internal)?,
            "created_character": imported.created_character,
        }))
    }

    async fn voice_mark_phase_boundary(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::voice;

        let project_id = self.project_id(params, &["project_id"]).await?;
        let request = mark_boundary_request(project_id, params)?;
        let result = voice::mark_phase_boundary(&self.rt.db, &request).map_err(internal)?;

        let mut value = serde_json::to_value(&result).map_err(internal)?;
        if let Value::Object(map) = &mut value {
            // Restated in the payload so the caller reports the truth: this
            // boundary is attributed to the agent, and it is undoable.
            map.insert("decided_by".into(), json!("agent"));
            map.insert(
                "reverse_with".into(),
                json!({
                    "tool": "voice_clear_phase_boundary",
                    "boundary_id": result.boundary_id.to_string(),
                }),
            );
        }
        Self::json_response(value)
    }

    async fn voice_list_boundaries(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::voice;

        let boundaries = match opt_uuid(params, "file_id")? {
            Some(file_id) => {
                voice::list_phase_boundaries_for_file(&self.rt.db, &file_id).map_err(internal)?
            }
            None => {
                let project_id = self.project_id(params, &["project_id"]).await?;
                voice::list_phase_boundaries(&self.rt.db, &project_id).map_err(internal)?
            }
        };
        Self::ok(boundaries)
    }

    async fn voice_clear_phase_boundary(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::voice;
        let boundary_id = req_uuid(params, "boundary_id")?;
        let result = voice::clear_phase_boundary(&self.rt.db, &boundary_id).map_err(internal)?;
        Self::ok(result)
    }

    async fn voice_unattributed_speakers(
        &self,
        params: &JsonObject,
    ) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::VoiceRepository;

        let repo = VoiceRepository::new(&self.rt.db);
        let queue = match opt_uuid(params, "file_id")? {
            Some(file_id) => repo
                .list_unattributed_speakers_in_file(&file_id)
                .map_err(internal)?,
            None => {
                let project_id = self.project_id(params, &["project_id"]).await?;
                repo.list_unattributed_speakers(&project_id)
                    .map_err(internal)?
            }
        };

        Self::json_response(json!({
            "total_tags": queue.len(),
            "total_segments": queue.iter().map(|t| t.count as u64).sum::<u64>(),
            "tags": serde_json::to_value(&queue).map_err(internal)?,
        }))
    }

    async fn voice_set_speaker(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::SegmentRepository;
        use housecat_core::models::AttributionSource;
        use housecat_core::services::voice;

        let segment_id = req_uuid(params, "segment_id")?;
        let character_id = opt_uuid(params, "character_id")?;

        let repo = SegmentRepository::new(&self.rt.db);
        let segment = repo
            .get_segment(&segment_id)
            .map_err(internal)?
            .ok_or_else(|| invalid("Segment not found"))?;

        repo.set_speaker(
            &segment_id,
            character_id.as_ref(),
            Some(AttributionSource::Manual),
        )
        .map_err(internal)?;

        // Attribution is what makes a phase applicable, so the file's phases are
        // re-projected; the materializer is idempotent and leaves manually set
        // phases alone.
        let pass = voice::rematerialize_file(&self.rt.db, &segment.project_id, &segment.file_id)
            .map_err(internal)?;

        Self::json_response(json!({
            "segment_id": segment_id.to_string(),
            "speaker_id": character_id.map(|id| id.to_string()),
            "speaker_source": "manual",
            "cleared": character_id.is_none(),
            "phases_restamped": pass.segments_restamped,
            "boundaries_needing_reanchor": pass
                .boundaries_needing_reanchor
                .iter()
                .map(Uuid::to_string)
                .collect::<Vec<_>>(),
        }))
    }

    async fn voice_add_alias(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::services::{character, voice};

        let character_id = req_uuid(params, "character_id")?;
        let alias = req_str(params, "alias")?;
        let global = opt_bool(params, "global").unwrap_or(false);
        let project_id = self.optional_project_id(params, &["project_id"]).await?;

        let scope = if global {
            None
        } else {
            Some(project_id.ok_or_else(|| {
                invalid(
                    "a project-scoped alias needs a project: pass project_id, call project_open, \
                     or pass global: true",
                )
            })?)
        };

        let record = character::add_alias(&self.rt.db, &character_id, scope, &alias)
            .map_err(internal)?;

        // A new alias is inert until resolution runs, so run it — a caller that
        // wants the alias recorded without touching segments passes
        // `resolve: false`.
        let resolved = match (opt_bool(params, "resolve").unwrap_or(true), project_id) {
            (true, Some(id)) => Some(voice::resolve_speakers(&self.rt.db, &id).map_err(internal)?),
            _ => None,
        };

        Self::json_response(json!({
            "alias": serde_json::to_value(&record).map_err(internal)?,
            "scope": if global { "global" } else { "project" },
            "resolved": serde_json::to_value(&resolved).map_err(internal)?,
        }))
    }

    async fn voice_few_shot(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::models::VoiceScope;
        use housecat_core::services::voice;

        let project_id = self.project_id(params, &["project_id"]).await?;
        let project = ProjectRepository::new(&self.rt.db)
            .get_project(&project_id)
            .map_err(internal)?
            .ok_or_else(|| invalid("Project not found"))?;

        let (scope, text) = match opt_uuid(params, "segment_id")? {
            Some(segment_id) => {
                let segment = SegmentRepository::new(&self.rt.db)
                    .get_segment(&segment_id)
                    .map_err(internal)?
                    .ok_or_else(|| invalid("Segment not found"))?;
                let scope = voice::scope_for_segment(&self.rt.db, &segment).map_err(internal)?;
                let text = opt_str(params, "text").unwrap_or_else(|| segment.source.clone());
                (scope, text)
            }
            None => {
                let character_key = opt_str(params, "character_key").ok_or_else(|| {
                    invalid("supply either `segment_id` or `character_key`")
                })?;
                let scope = VoiceScope {
                    character_key: Some(character_key),
                    phase_key: opt_str(params, "phase_key"),
                };
                (scope, req_str(params, "text")?)
            }
        };

        let examples = voice::few_shot_examples(
            &self.rt.db,
            &project,
            &scope,
            &text,
            opt_u64(params, "n").map(|v| v as usize),
        )
        .map_err(internal)?;

        Self::json_response(json!({
            "scope": serde_json::to_value(&scope).map_err(internal)?,
            "count": examples.len(),
            "examples": serde_json::to_value(&examples).map_err(internal)?,
        }))
    }
}

/// Build the boundary request from tool arguments.
///
/// Free-standing and pure so the `decided_by` rule can be tested without a
/// database: **`decided_by` is forced to [`DecidedBy::Agent`] and is never read
/// from `params`.** A model calling this tool must not be able to claim a human
/// made the judgement — that attribution is the whole point of recording it
/// (risk 9 of the milestone plan), and a caller-supplied value would launder an
/// agent's guess into a human decision.
fn mark_boundary_request(
    project_id: Uuid,
    params: &JsonObject,
) -> Result<housecat_core::services::voice::MarkPhaseBoundary, ErrorData> {
    use housecat_core::models::DecidedBy;
    use housecat_core::services::voice::MarkPhaseBoundary;

    Ok(MarkPhaseBoundary {
        project_id,
        character_id: req_uuid(params, "character_id")?,
        phase_id: req_uuid(params, "phase_id")?,
        file_id: req_uuid(params, "file_id")?,
        from_segment_id: req_uuid(params, "from_segment_id")?,
        note: opt_str(params, "note"),
        decided_by: DecidedBy::Agent,
    })
}

/// Map a parser failure onto the right JSON-RPC error class.
///
/// The dispatch table this shell used to carry its own copy of now lives in
/// `housecat_core::parser::parse_file_by_format`, alongside the write side, so
/// only the error translation is left here. A format core cannot read is the
/// caller's mistake (`invalid`); anything else is ours (`internal`).
#[allow(dead_code)]
fn parser_error(e: housecat_core::parser::ParserError) -> ErrorData {
    match e {
        housecat_core::parser::ParserError::Unsupported(message) => invalid(message),
        other => internal(other),
    }
}

// ---------------------------------------------------------------------------
// ServerHandler
// ---------------------------------------------------------------------------

impl ServerHandler for HousecatMcp {
    fn get_info(&self) -> ServerInfo {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                "housecat-mcp",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(
                "HouseCat CAT tool — translation memory, glossary, QA, machine translation, \
                 file import/export, git checkpoints and character cards for AI-driven \
                 translation workflows. Call `project_open` first to set a session project; \
                 later tools may then omit `project_id`. The `voice_*` tools model who \
                 speaks each line and which narrative phase of that character is speaking; \
                 HouseCat never infers a speaker or a phase boundary from text, so those \
                 are judgements you record explicitly, justify, and can reverse.",
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools().into_iter().find(|t| t.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.clone();
        let arguments = request.arguments.unwrap_or_default();
        self.dispatch(name.as_ref(), &arguments).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tool the CLI-facing surface promises, and nothing renamed by
    /// accident.
    const EXPECTED: &[&str] = &[
        "project_open",
        "project_list",
        "project_get",
        "project_create",
        "project_stats",
        "project_files",
        "segment_list",
        "segment_get",
        "segment_update",
        "segment_find",
        "tm_list",
        "tm_import_tmx",
        "tm_import_bilingual",
        "tm_export_tmx",
        "tm_find_matches",
        "tm_concordance",
        "glossary_list",
        "glossary_entries",
        "glossary_match",
        "glossary_import_tbx",
        "glossary_export_tbx",
        "qa_check",
        // L09-02: the segmentation engine, reachable at last.
        "segmentation_preview",
        "character_list",
        "character_get",
        "prompt_list",
        "prompt_render",
        "pretranslate",
        "mt_translate",
        "file_import",
        "file_export",
        // L02-11: source reconciliation, reachable headlessly at last.
        "file_reimport",
        // The action registry (housecat_core::services::actions).
        "file_set_aside",
        "file_restore_removed",
        "kit_import",
        "kit_list",
        "kit_diff",
        "kit_note_add",
        "kit_note_list",
        "kit_note_delete",
        "returns_export",
        // L08-04: a plural form is an editable thing with an identity.
        "segment_variants",
        "segment_variant_edit",
        // L07-03: preserved DOCX delivery.
        "file_export_preserved",
        "project_backup",
        "project_restore",
        "workspace_snapshot",
        "workspace_restore",
        "git_checkpoint_create",
        "voice_list_characters",
        "voice_create_character",
        "voice_list_phases",
        "voice_import_card",
        "voice_mark_phase_boundary",
        "voice_list_boundaries",
        "voice_clear_phase_boundary",
        "voice_unattributed_speakers",
        "voice_set_speaker",
        "voice_add_alias",
        "voice_few_shot",
        // L02-08: version-fixed V2 surface (explicit target presence).
        "segment_edit_v2",
        "segment_confirm",
        "segment_batch_v2",
        "segment_grid_v2",
        "segment_undo_v2",
        "segment_resume_v2",
        // L04-06: `project_tm_links` is the authority for a project's
        // memories, so linking one is an operation every adapter can reach.
        "project_tm_links",
        "project_tm_link",
        "project_tm_unlink",
        "project_tm_relink",
        // L05-04: the same, for a project's glossaries.
        "project_glossary_links",
        "project_glossary_link",
        "project_glossary_unlink",
        "project_glossary_reprioritise",
    ];

    /// The catalogue count is recorded here on purpose so a tool added or
    /// dropped by accident is a visible change. L02-08 raised it from 39 to
    /// 44; L07-03 added `file_export_preserved`: 45; L00-02 item 10 added the
    /// four archive tools: 49; L04-05 added `segment_confirm` and
    /// `tm_import_bilingual`: 51; L04-06 added the four project-TM link
    /// operations: 55; L05-04 added the four project-glossary link
    /// operations: 59; L02-11 added `file_reimport`: 60; L08-04 added
    /// `segment_variants` and `segment_variant_edit`: 62; L09-02 added
    /// `segmentation_preview`: 63; the merge with master brought
    /// `glossary_import_tbx` and `glossary_export_tbx`: 65; `file_set_aside`
    /// and `file_restore_removed`: 67; the action registry's seven Byron kit
    /// actions: 74.
    #[test]
    fn tool_catalogue_count_is_recorded() {
        assert_eq!(tools().len(), 74);
        assert_eq!(EXPECTED.len(), 74);
    }

    #[test]
    fn tool_catalogue_matches_expected_set() {
        let mut names: Vec<_> = tools().iter().map(|t| t.name.to_string()).collect();
        names.sort();
        let mut expected: Vec<String> = EXPECTED.iter().map(|s| s.to_string()).collect();
        expected.sort();
        assert_eq!(names, expected);
    }

    #[test]
    fn tool_names_are_unique() {
        let mut names: Vec<_> = tools().iter().map(|t| t.name.to_string()).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "duplicate tool name");
    }

    #[test]
    fn every_schema_has_an_object_root() {
        for tool in tools() {
            assert_eq!(
                tool.input_schema.get("type").and_then(Value::as_str),
                Some("object"),
                "tool {} has a non-object input schema",
                tool.name
            );
            assert!(
                tool.input_schema.contains_key("properties"),
                "tool {} has no properties",
                tool.name
            );
        }
    }

    #[test]
    fn session_backed_arguments_are_not_required() {
        // A tool that can fall back to the session project must not declare
        // project_id required, or a client will refuse to call it without one.
        for tool in tools() {
            if tool.name == "project_open" {
                continue;
            }
            let required: Vec<&str> = tool
                .input_schema
                .get("required")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            assert!(
                !required.contains(&"project_id"),
                "tool {} requires project_id but could use the session project",
                tool.name
            );
        }
    }

    #[test]
    fn str_list_accepts_arrays_and_comma_separated_strings() {
        let mut params = JsonObject::new();
        params.insert("ids".into(), json!(["a", "b"]));
        assert_eq!(str_list(&params, "ids"), vec!["a", "b"]);

        params.insert("ids".into(), json!("a, b ,"));
        assert_eq!(str_list(&params, "ids"), vec!["a", "b"]);

        params.insert("ids".into(), json!(null));
        assert!(str_list(&params, "ids").is_empty());
    }

    fn tool(name: &str) -> Tool {
        tools()
            .into_iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no tool named {name}"))
    }

    fn properties(tool: &Tool) -> &serde_json::Map<String, Value> {
        tool.input_schema
            .get("properties")
            .and_then(Value::as_object)
            .expect("object properties")
    }

    /// The description a model reads before marking a boundary. Its content is
    /// load-bearing: it is the only place the "never inferred" rule and the
    /// demand for a justification reach the caller.
    #[test]
    fn mark_phase_boundary_description_states_the_rule() {
        let description = tool("voice_mark_phase_boundary")
            .description
            .expect("description")
            .to_string();

        for required in [
            "never infers phase boundaries from text",
            "justify in `note`",
            "exact segment range restamped",
            "voice_clear_phase_boundary",
        ] {
            assert!(
                description.contains(required),
                "boundary description lost `{required}`: {description}"
            );
        }
        // A line-continuation typo silently produces doubled or missing spaces.
        assert!(!description.contains("  "), "doubled space: {description}");
    }

    /// `decided_by` is not in the schema, so a model has nothing to set...
    #[test]
    fn mark_phase_boundary_does_not_expose_decided_by() {
        let boundary = tool("voice_mark_phase_boundary");
        assert!(
            !properties(&boundary).contains_key("decided_by"),
            "decided_by must not be a caller-supplied argument"
        );
    }

    /// ...and even when one is supplied anyway, it is ignored.
    #[test]
    fn mark_phase_boundary_forces_decided_by_agent() {
        use housecat_core::models::DecidedBy;

        let id = Uuid::new_v4();
        let mut params = JsonObject::new();
        for key in ["character_id", "phase_id", "file_id", "from_segment_id"] {
            params.insert(key.into(), json!(id.to_string()));
        }
        params.insert("decided_by".into(), json!("human"));
        params.insert("note".into(), json!("act 3 begins here"));

        let request = mark_boundary_request(Uuid::new_v4(), &params).expect("request");
        assert_eq!(request.decided_by, DecidedBy::Agent);
        assert_eq!(request.note.as_deref(), Some("act 3 begins here"));
    }

    /// The anchor and the phase are what make a boundary a decision rather than
    /// a guess, so neither may be optional.
    #[test]
    fn mark_phase_boundary_requires_an_explicit_phase_and_anchor() {
        let boundary = tool("voice_mark_phase_boundary");
        let required: Vec<&str> = boundary
            .input_schema
            .get("required")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();

        for key in ["character_id", "phase_id", "file_id", "from_segment_id"] {
            assert!(required.contains(&key), "{key} must be required");
        }
    }

    #[test]
    fn tm_find_matches_takes_an_optional_segment_id() {
        let matches = tool("tm_find_matches");
        assert!(properties(&matches).contains_key("segment_id"));

        let required: Vec<&str> = matches
            .input_schema
            .get("required")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        assert!(
            !required.contains(&"segment_id"),
            "segment_id must stay optional so existing callers are unaffected"
        );
    }

    /// Every voice tool has to say what it does in terms of the voice model,
    /// not just its arguments — an empty or one-word description is what makes
    /// a model reach for the wrong tool.
    #[test]
    fn voice_tools_are_described_at_length() {
        for tool in tools().into_iter().filter(|t| t.name.starts_with("voice_")) {
            let description = tool
                .description
                .as_ref()
                .map(|d| d.to_string())
                .unwrap_or_default();
            assert!(
                description.len() > 120,
                "tool {} has a thin description: {description}",
                tool.name
            );
            assert!(
                !description.contains("  "),
                "tool {} has a doubled space (line-continuation typo): {description}",
                tool.name
            );
        }
    }

    #[test]
    fn parse_uuids_rejects_a_malformed_id() {
        let good = Uuid::new_v4().to_string();
        assert!(parse_uuids(&[good.clone()]).is_ok());
        assert!(parse_uuids(&[good, "nope".into()]).is_err());
    }

    // -----------------------------------------------------------------
    fn tmx_server() -> HousecatMcp {
        let rt = Runtime::in_memory();
        housecat_core::db::run_migrations(&rt.db).expect("migrate test database");
        HousecatMcp::new(rt)
    }

    fn create_memory(
        mcp: &HousecatMcp,
        name: &str,
        master: bool,
    ) -> housecat_core::models::TranslationMemory {
        use housecat_core::db::{ProjectRepository, TmRepository};
        use housecat_core::models::{Client, LanguageCode, TranslationMemory};

        let client = Client::new(format!("{name} client"));
        ProjectRepository::new(&mcp.rt.db)
            .create_client(&client)
            .expect("create memory's owning client");

        let mut tm = TranslationMemory::new_project(
            name.to_owned(),
            LanguageCode::new("en").expect("source language"),
            LanguageCode::new("ja").expect("target language"),
            client.id,
        );
        if master {
            tm.tm_type = housecat_core::models::TmType::Master;
            tm.client_id = None;
        }
        TmRepository::new(&mcp.rt.db)
            .create_tm(&tm)
            .expect("create translation memory");
        tm
    }

    fn tmx_params(tm_id: Uuid, path_key: &str, path: &std::path::Path) -> JsonObject {
        let mut params = JsonObject::new();
        params.insert("tm_id".into(), json!(tm_id));
        params.insert(path_key.into(), json!(path.to_string_lossy()));
        params
    }

    fn successful_body(response: CallToolResponse) -> Value {
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        assert!(
            !result.is_error.unwrap_or(false),
            "expected successful tool response"
        );
        let wire = serde_json::to_value(result).expect("tool response JSON");
        serde_json::from_str(wire["content"][0]["text"].as_str().expect("text response"))
            .expect("response body JSON")
    }

    #[test]
    fn tmx_tool_catalogue_declares_local_file_contracts() {
        for (name, required) in [
            ("tm_import_tmx", ["tm_id", "file_path"]),
            ("tm_export_tmx", ["tm_id", "output_path"]),
        ] {
            let tool = tool(name);
            let actual: Vec<&str> = tool.input_schema["required"]
                .as_array()
                .expect("required array")
                .iter()
                .map(|value| value.as_str().expect("required string"))
                .collect();
            assert_eq!(actual, required);
            assert!(
                tool.description
                    .as_ref()
                    .expect("description")
                    .to_ascii_lowercase()
                    .contains("local"),
                "{name} must identify the filesystem operation as local"
            );
        }
        assert!(
            tool("tm_export_tmx")
                .description
                .expect("description")
                .contains("Master"),
            "export policy must be visible in the catalogue"
        );
    }

    #[tokio::test]
    async fn mcp_tmx_round_trip_preserves_all_100001_units() {
        use housecat_core::db::TmRepository;
        use housecat_core::models::{LanguageCode, TranslationUnit};
        use housecat_core::parser::{TmParser, TmxParser};

        const REGULAR_COUNT: usize = 100_000;
        const FINAL_SOURCE: &str = "最終 & <unit> 100000";
        const FINAL_TARGET: &str = "終端 café & <訳>";

        let dir = TempDir::new("tmx-large-roundtrip");
        let mcp = tmx_server();
        let source_tm = create_memory(&mcp, "Large source", false);
        let destination_tm = create_memory(&mcp, "Large destination", false);
        let source_lang = LanguageCode::new("en").expect("source language");
        let target_lang = LanguageCode::new("ja").expect("target language");
        let mut units = Vec::with_capacity(REGULAR_COUNT + 1);
        for n in 0..=REGULAR_COUNT {
            let (source, target) = if n == REGULAR_COUNT {
                (FINAL_SOURCE.to_owned(), FINAL_TARGET.to_owned())
            } else {
                (format!("source-{n}"), format!("翻訳-{n}"))
            };
            let mut unit = TranslationUnit::new(
                source_tm.id,
                source_lang.clone(),
                target_lang.clone(),
                source,
                target,
            );
            unit.id = Uuid::from_u128((n + 1) as u128);
            units.push(unit);
        }
        TmRepository::new(&mcp.rt.db)
            .bulk_insert_tus(&units)
            .expect("seed all units");
        drop(units);

        let output = dir.path().join("all-units.tmx");
        let export = mcp
            .dispatch(
                "tm_export_tmx",
                &tmx_params(source_tm.id, "output_path", &output),
            )
            .await
            .expect("MCP export");
        assert_eq!(
            successful_body(export),
            json!({
                "tm_id": source_tm.id,
                "exported": output.to_string_lossy(),
            })
        );

        let raw = std::fs::read_to_string(&output).expect("exported TMX");
        assert!(raw.contains("&amp;") && raw.contains("&lt;unit&gt;"));
        let parsed = TmxParser::new().parse_file(&output).expect("parse export");
        assert_eq!(parsed.units.len(), REGULAR_COUNT + 1);
        let final_unit = parsed.units.last().expect("final exported unit");
        assert_eq!(final_unit.source, FINAL_SOURCE);
        assert_eq!(final_unit.target, FINAL_TARGET);
        drop(raw);
        drop(parsed);

        let import = mcp
            .dispatch(
                "tm_import_tmx",
                &tmx_params(destination_tm.id, "file_path", &output),
            )
            .await
            .expect("MCP import");
        assert_eq!(
            successful_body(import),
            json!({
                "tm_id": destination_tm.id,
                "imported": REGULAR_COUNT + 1,
            })
        );

        let (destination, imported) = TmRepository::new(&mcp.rt.db)
            .export_snapshot(&destination_tm.id)
            .expect("destination snapshot")
            .expect("destination memory");
        assert_eq!(destination.entry_count as usize, REGULAR_COUNT + 1);
        assert_eq!(imported.len(), REGULAR_COUNT + 1);
        let mut seen = vec![false; REGULAR_COUNT];
        let mut saw_final = false;
        for unit in imported {
            if unit.source == FINAL_SOURCE {
                assert_eq!(unit.target, FINAL_TARGET);
                assert!(!saw_final, "duplicate final unit");
                saw_final = true;
                continue;
            }
            let n: usize = unit
                .source
                .strip_prefix("source-")
                .expect("known source prefix")
                .parse()
                .expect("numeric source suffix");
            assert!(n < REGULAR_COUNT, "unexpected unit {}", unit.source);
            assert_eq!(unit.target, format!("翻訳-{n}"));
            assert!(!seen[n], "duplicate unit {n}");
            seen[n] = true;
        }
        assert!(saw_final);
        assert!(seen.into_iter().all(|present| present));
    }

    #[tokio::test]
    async fn mcp_tmx_master_export_denial_never_publishes_output() {
        let dir = TempDir::new("tmx-master-policy");
        let mcp = tmx_server();
        let master = create_memory(&mcp, "Protected", true);
        let existing = dir.path().join("existing.tmx");
        std::fs::write(&existing, b"sentinel").expect("write sentinel");

        assert!(
            mcp.dispatch(
                "tm_export_tmx",
                &tmx_params(master.id, "output_path", &existing),
            )
            .await
            .is_err(),
            "Master export must be an MCP error"
        );
        assert_eq!(
            std::fs::read(&existing).expect("read sentinel"),
            b"sentinel"
        );

        let absent = dir.path().join("absent.tmx");
        assert!(
            mcp.dispatch(
                "tm_export_tmx",
                &tmx_params(master.id, "output_path", &absent),
            )
            .await
            .is_err(),
            "Master export must be an MCP error"
        );
        assert!(!absent.exists());
    }

    #[tokio::test]
    async fn mcp_tmx_rejects_invalid_requests_without_output() {
        let dir = TempDir::new("tmx-invalid-requests");
        let mcp = tmx_server();
        let destination = create_memory(&mcp, "Import destination", false);
        let input = dir.path().join("valid.tmx");
        std::fs::write(
            &input,
            r#"<tmx version="1.4"><header srclang="en"/><body><tu><tuv xml:lang="en"><seg>source</seg></tuv><tuv xml:lang="ja"><seg>target</seg></tuv></tu></body></tmx>"#,
        )
        .expect("write valid TMX");

        let unknown = Uuid::new_v4();
        for (label, params) in [
            (
                "malformed export id",
                json!({"tm_id": "not-a-uuid", "output_path": dir.path().join("bad-id.tmx").to_string_lossy()}),
            ),
            (
                "unknown export id",
                json!({"tm_id": unknown, "output_path": dir.path().join("unknown.tmx").to_string_lossy()}),
            ),
            (
                "missing export id",
                json!({"output_path": dir.path().join("missing-id.tmx").to_string_lossy()}),
            ),
            ("missing output path", json!({"tm_id": destination.id})),
            (
                "non-string output path",
                json!({"tm_id": destination.id, "output_path": 42}),
            ),
        ] {
            let params = params.as_object().expect("object").clone();
            assert!(
                mcp.dispatch("tm_export_tmx", &params).await.is_err(),
                "{label} must be an MCP error"
            );
        }
        for name in ["bad-id.tmx", "unknown.tmx", "missing-id.tmx"] {
            assert!(!dir.path().join(name).exists(), "{name} was published");
        }

        for (label, params) in [
            (
                "malformed import id",
                json!({"tm_id": "not-a-uuid", "file_path": input.to_string_lossy()}),
            ),
            (
                "unknown import id",
                json!({"tm_id": unknown, "file_path": input.to_string_lossy()}),
            ),
            (
                "missing import id",
                json!({"file_path": input.to_string_lossy()}),
            ),
            ("missing file path", json!({"tm_id": destination.id})),
            (
                "non-string file path",
                json!({"tm_id": destination.id, "file_path": 42}),
            ),
        ] {
            let params = params.as_object().expect("object").clone();
            assert!(
                mcp.dispatch("tm_import_tmx", &params).await.is_err(),
                "{label} must be an MCP error"
            );
        }
        let (_, units) = housecat_core::db::TmRepository::new(&mcp.rt.db)
            .export_snapshot(&destination.id)
            .expect("destination snapshot")
            .expect("destination memory");
        assert!(units.is_empty());
    }

    #[tokio::test]
    async fn mcp_empty_tmx_rejects_an_unknown_destination() {
        let dir = TempDir::new("tmx-empty-unknown");
        let mcp = tmx_server();
        let input = dir.path().join("empty.tmx");
        std::fs::write(
            &input,
            r#"<tmx version="1.4"><header srclang="en"/><body></body></tmx>"#,
        )
        .expect("write empty TMX");

        assert!(
            mcp.dispatch(
                "tm_import_tmx",
                &tmx_params(Uuid::new_v4(), "file_path", &input),
            )
            .await
            .is_err(),
            "an empty import must not hide an unknown destination"
        );
    }

    #[tokio::test]
    async fn mcp_truncated_tmx_after_complete_unit_preserves_destination() {
        use housecat_core::db::TmRepository;
        use housecat_core::models::{LanguageCode, TranslationUnit};

        let dir = TempDir::new("tmx-truncated-import");
        let mcp = tmx_server();
        let destination = create_memory(&mcp, "Truncated destination", false);
        let original = TranslationUnit::new(
            destination.id,
            LanguageCode::new("en").expect("source language"),
            LanguageCode::new("ja").expect("target language"),
            "existing source".to_owned(),
            "existing target".to_owned(),
        );
        let repo = TmRepository::new(&mcp.rt.db);
        repo.add_tu(&original).expect("seed destination");

        let truncated = dir.path().join("truncated.tmx");
        std::fs::write(
            &truncated,
            r#"<tmx version="1.4"><header srclang="en"/><body>
              <tu><tuv xml:lang="en"><seg>complete source</seg></tuv><tuv xml:lang="ja"><seg>complete target</seg></tuv></tu>"#,
        )
        .expect("write truncated TMX");

        assert!(
            mcp.dispatch(
                "tm_import_tmx",
                &tmx_params(destination.id, "file_path", &truncated),
            )
            .await
            .is_err(),
            "truncated import must be an MCP error"
        );
        let (tm, units) = repo
            .export_snapshot(&destination.id)
            .expect("destination snapshot")
            .expect("destination memory");
        assert_eq!(tm.entry_count, 1);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].id, original.id);
        assert_eq!(units[0].source, "existing source");
        assert_eq!(units[0].target, "existing target");
    }

    #[tokio::test]
    async fn mcp_tmx_trailing_content_is_an_error_without_writes() {
        use housecat_core::db::TmRepository;
        use housecat_core::models::{LanguageCode, TranslationUnit};

        let dir = TempDir::new("tmx-trailing-content");
        let mcp = tmx_server();
        let destination = create_memory(&mcp, "Trailing content destination", false);
        let original = TranslationUnit::new(
            destination.id,
            LanguageCode::new("en").expect("source language"),
            LanguageCode::new("ja").expect("target language"),
            "existing source".to_owned(),
            "existing target".to_owned(),
        );
        let repo = TmRepository::new(&mcp.rt.db);
        repo.add_tu(&original).expect("seed destination");

        let malformed = dir.path().join("trailing-content.tmx");
        std::fs::write(
            &malformed,
            r#"<tmx version="1.4"><header srclang="en"/><body>
              <tu><tuv xml:lang="en"><seg>new source</seg></tuv><tuv xml:lang="ja"><seg>new target</seg></tuv></tu>
            </body></tmx>garbage"#,
        )
        .expect("write malformed TMX");

        assert!(
            mcp.dispatch(
                "tm_import_tmx",
                &tmx_params(destination.id, "file_path", &malformed),
            )
            .await
            .is_err(),
            "trailing content must be an MCP error"
        );
        let (tm, units) = repo
            .export_snapshot(&destination.id)
            .expect("destination snapshot")
            .expect("destination memory");
        assert_eq!(tm.entry_count, 1);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].id, original.id);
        assert_eq!(units[0].source, "existing source");
        assert_eq!(units[0].target, "existing target");
    }

    #[tokio::test]
    async fn mcp_malformed_tmx_import_is_atomic() {
        use housecat_core::db::TmRepository;
        use housecat_core::models::{LanguageCode, TranslationUnit};

        let dir = TempDir::new("tmx-atomic-import");
        let mcp = tmx_server();
        let destination = create_memory(&mcp, "Atomic destination", false);
        let original = TranslationUnit::new(
            destination.id,
            LanguageCode::new("en").expect("source language"),
            LanguageCode::new("ja").expect("target language"),
            "existing source".to_owned(),
            "existing target".to_owned(),
        );
        let repo = TmRepository::new(&mcp.rt.db);
        repo.add_tu(&original).expect("seed destination");

        let malformed = dir.path().join("malformed.tmx");
        std::fs::write(
            &malformed,
            r#"<tmx version="1.4"><header srclang="en"/><body>
              <tu><tuv xml:lang="en"><seg>first</seg></tuv><tuv xml:lang="ja"><seg>one</seg></tuv></tu>
              <tu><prop type="x-housecat:unit-v1">not-json</prop><tuv xml:lang="en"><seg>second</seg></tuv><tuv xml:lang="ja"><seg>two</seg></tuv></tu>
            </body></tmx>"#,
        )
        .expect("write malformed TMX");

        assert!(
            mcp.dispatch(
                "tm_import_tmx",
                &tmx_params(destination.id, "file_path", &malformed),
            )
            .await
            .is_err(),
            "malformed import must be an MCP error"
        );
        let (tm, units) = repo
            .export_snapshot(&destination.id)
            .expect("destination snapshot")
            .expect("destination memory");
        assert_eq!(tm.entry_count, 1);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].id, original.id);
        assert_eq!(units[0].source, "existing source");
        assert_eq!(units[0].target, "existing target");
    }

    // -----------------------------------------------------------------
    // file_import: the agent-facing import must reach the same state a
    // human's does
    // -----------------------------------------------------------------

    /// A uniquely named directory removed when the test finishes.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            use std::sync::atomic::{AtomicU32, Ordering};
            use std::time::{SystemTime, UNIX_EPOCH};

            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock before unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "housecat-mcp-{}-{}-{}-{}",
                tag,
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir_all(&path).expect("could not create temp directory");
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const VTT_WITH_SPEAKERS: &str = "WEBVTT\n\
        \n\
        1\n\
        00:00:01.000 --> 00:00:03.000\n\
        <v Miyako>おはよう。\n\
        \n\
        2\n\
        00:00:03.500 --> 00:00:05.000\n\
        The wind picked up.\n\
        \n\
        3\n\
        00:00:05.500 --> 00:00:07.000\n\
        <v Miyako>またね。\n";

    /// An MCP server over an in-memory database, plus a project to import into.
    fn server_with_project(dir: &std::path::Path) -> (HousecatMcp, Uuid) {
        use housecat_core::db::ProjectRepository;
        use housecat_core::models::{LanguageCode, Project};

        let rt = Runtime::in_memory();
        let project = Project::new(
            "MCP Import".to_string(),
            LanguageCode::new("ja").unwrap(),
            LanguageCode::new("en").unwrap(),
            dir.to_path_buf(),
        );
        ProjectRepository::new(&rt.db)
            .create_project(&project)
            .expect("create project");
        (HousecatMcp::new(rt), project.id)
    }

    fn import_params(project_id: &Uuid, file: &std::path::Path) -> JsonObject {
        let mut params = JsonObject::new();
        params.insert("project_id".into(), json!(project_id.to_string()));
        params.insert("file_path".into(), json!(file.to_string_lossy()));
        params
    }

    fn imported_segments(
        mcp: &HousecatMcp,
        project_id: &Uuid,
    ) -> Vec<housecat_core::models::Segment> {
        use housecat_core::db::SegmentRepository;

        let mut segments = SegmentRepository::new(&mcp.rt.db)
            .list_segments_by_project(project_id)
            .expect("list segments");
        segments.sort_by_key(|s| s.index);
        segments
    }

    async fn edit_fixture() -> (TempDir, HousecatMcp, Uuid, Uuid) {
        let dir = TempDir::new("edit-contract");
        let (mcp, project_id) = server_with_project(dir.path());
        housecat_core::db::run_migrations(&mcp.rt.db).unwrap();
        let file = dir.path().join("scene.vtt");
        std::fs::write(&file, VTT_WITH_SPEAKERS).unwrap();
        mcp.dispatch("file_import", &import_params(&project_id, &file)).await.unwrap();
        let segment_id = imported_segments(&mcp, &project_id)[0].id;
        (dir, mcp, project_id, segment_id)
    }

    // -- L04-05 item 3: segment_confirm -------------------------------------

    /// The units actually stored in `tm_id`, read straight back out of the
    /// memory rather than taken from the tool's receipt.
    fn stored_units(
        mcp: &HousecatMcp,
        tm_id: &Uuid,
    ) -> Vec<housecat_core::models::TranslationUnit> {
        housecat_core::db::TmRepository::new(&mcp.rt.db)
            .export_snapshot(tm_id)
            .unwrap()
            .map(|(_, units)| units)
            .unwrap_or_default()
    }

    /// A writable project TM linked to `project_id`.
    fn link_project_tm(mcp: &HousecatMcp, project_id: &Uuid) -> Uuid {
        use housecat_core::models::{LanguageCode, TmType, TranslationMemory};

        let mut tm = TranslationMemory::new_master(
            "Project TM".into(),
            LanguageCode::new_unchecked("ja"),
            LanguageCode::new_unchecked("en"),
        );
        tm.tm_type = TmType::Project;
        housecat_core::db::TmRepository::new(&mcp.rt.db)
            .create_tm(&tm)
            .unwrap();
        housecat_core::db::ProjectRepository::new(&mcp.rt.db)
            .link_tm(project_id, &tm.id, 0, false)
            .unwrap();
        tm.id
    }

    /// Give the fixture segment a target through the V2 edit tool, so its
    /// presence is stated rather than derived, and return the tool receipt.
    async fn set_target(mcp: &HousecatMcp, segment_id: &Uuid, revision: i64, text: &str) {
        let mut edit = JsonObject::new();
        edit.insert("segment_id".into(), json!(segment_id.to_string()));
        edit.insert("expected_revision".into(), json!(revision));
        edit.insert("operation_id".into(), json!(Uuid::new_v4().to_string()));
        edit.insert("patch".into(), json!({"target": {"set": text}}));
        let (failed, body) = structured_result(mcp, "segment_edit_v2", &edit).await;
        assert!(!failed, "{body}");
    }

    async fn confirm(mcp: &HousecatMcp, segment_id: &Uuid, revision: i64) -> Value {
        let mut params = JsonObject::new();
        params.insert("segment_id".into(), json!(segment_id.to_string()));
        params.insert("expected_revision".into(), json!(revision));
        params.insert("operation_id".into(), json!(Uuid::new_v4().to_string()));
        let response = mcp.dispatch("segment_confirm", &params).await.unwrap();
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        assert!(!result.is_error.unwrap_or(false));
        let wire = serde_json::to_value(&result).unwrap();
        serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    /// A project TM recorded the way every project in the wild records one:
    /// named in `settings.tm_ids`, with no `project_tm_links` row. Opening
    /// the database is what adopts it.
    fn legacy_project_tm(mcp: &HousecatMcp, project_id: &Uuid) -> Uuid {
        use housecat_core::models::{LanguageCode, TmType, TranslationMemory};

        let mut tm = TranslationMemory::new_master(
            "Project TM".into(),
            LanguageCode::new_unchecked("ja"),
            LanguageCode::new_unchecked("en"),
        );
        tm.tm_type = TmType::Project;
        housecat_core::db::TmRepository::new(&mcp.rt.db)
            .create_tm(&tm)
            .unwrap();
        {
            let conn = mcp.rt.db.get().unwrap();
            conn.execute(
                "UPDATE projects SET settings = ?2 WHERE id = ?1",
                [
                    project_id.to_string(),
                    json!({ "tm_ids": [tm.id.to_string()] }).to_string(),
                ],
            )
            .unwrap();
            let links: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM project_tm_links WHERE project_id = ?",
                    [project_id.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(links, 0, "before: no link rows at all");
        }
        housecat_core::db::run_migrations(&mcp.rt.db).unwrap();
        tm.id
    }

    /// The end-to-end assertion L04-05 could not make, through the MCP
    /// adapter: adoption on open, then a confirm that actually learns.
    #[tokio::test]
    async fn mcp_segment_confirm_learns_in_an_adopted_pre_existing_project() {
        let (_dir, mcp, project_id, segment_id) = edit_fixture().await;
        let tm = legacy_project_tm(&mcp, &project_id);
        set_target(&mcp, &segment_id, 0, "I hate you.").await;

        let receipt = confirm(&mcp, &segment_id, 1).await;

        assert_eq!(receipt["learned"], json!(true), "{receipt}");
        assert_eq!(receipt["tm"]["tm_id"], json!(tm.to_string()));
        let units = stored_units(&mcp, &tm);
        assert_eq!(units.len(), 1, "{units:?}");
        assert_eq!(units[0].target, "I hate you.");
        assert_eq!(units[0].created_by.as_deref(), Some("mcp:local"));
    }

    /// The MCP tool reaches the same confirm service, writes into the same
    /// resolved destination and leaves the same unit the desktop command and
    /// the CLI leave.
    #[tokio::test]
    async fn mcp_segment_confirm_learns_one_unit_in_the_project_tm() {
        let (_dir, mcp, project_id, segment_id) = edit_fixture().await;
        let tm = link_project_tm(&mcp, &project_id);
        set_target(&mcp, &segment_id, 0, "I hate you.").await;

        let receipt = confirm(&mcp, &segment_id, 1).await;
        assert_eq!(receipt["learned"], json!(true));
        assert_eq!(receipt["status"], json!("reviewed"));
        assert_eq!(receipt["not_learned"], Value::Null);
        assert_eq!(receipt["tm"]["tm_id"], json!(tm.to_string()));

        let units = stored_units(&mcp, &tm);
        assert_eq!(units.len(), 1, "{units:?}");
        assert_eq!(units[0].target, "I hate you.");
        assert_eq!(units[0].origin.as_deref(), Some("confirm"));
        assert_eq!(units[0].created_by.as_deref(), Some("mcp:local"));
        let props = &units[0].metadata.properties;
        assert_eq!(props["confirm.segment_id"], segment_id.to_string());
        assert_eq!(props["confirm.revision"], "2");
        assert!(props.contains_key("confirm.operation_id"));
        assert!(props.contains_key("confirm.file_id"));
    }

    /// Confirming the same segment again at the same revision is idempotent:
    /// one unit, `created: false`.
    #[tokio::test]
    async fn mcp_segment_confirm_is_idempotent_at_one_revision() {
        let (_dir, mcp, project_id, segment_id) = edit_fixture().await;
        let tm = link_project_tm(&mcp, &project_id);
        set_target(&mcp, &segment_id, 0, "I hate you.").await;

        let first = confirm(&mcp, &segment_id, 1).await;
        let second = confirm(&mcp, &segment_id, 2).await;

        assert_eq!(first["learned"], json!(true));
        assert_eq!(second["learned"], json!(false));
        assert_eq!(second["tm"]["tu_id"], first["tm"]["tu_id"]);
        assert_eq!(second["tm"]["created"], json!(false));
        assert_eq!(stored_units(&mcp, &tm).len(), 1);
    }

    /// A project with no eligible memory confirms and learns nothing, and the
    /// receipt names the reason instead of failing or falling back.
    #[tokio::test]
    async fn mcp_segment_confirm_without_a_project_tm_learns_nothing() {
        let (_dir, mcp, _project_id, segment_id) = edit_fixture().await;
        set_target(&mcp, &segment_id, 0, "I hate you.").await;

        let receipt = confirm(&mcp, &segment_id, 1).await;
        assert_eq!(receipt["learned"], json!(false));
        assert_eq!(receipt["not_learned"], json!("no_eligible_project_tm"));
        assert_eq!(receipt["tm"], Value::Null);
    }

    #[tokio::test]
    async fn mcp_qa_uses_stored_profile_and_selected_glossary() {
        use housecat_core::db::{GlossaryRepository, ProjectRepository, SegmentRepository};
        use housecat_core::models::{
            FileFormat, FileStats, Glossary, GlossaryEntry, LanguageCode, ProjectFile, QaCategory,
            QaProfile, QaRule, QaRuleSettings, QaSeverity, Segment,
        };

        let dir = TempDir::new("qa-contract");
        let (mcp, project_id) = server_with_project(dir.path());
        let glossary_id = Uuid::new_v4();

        let project_repo = ProjectRepository::new(&mcp.rt.db);
        let mut project = project_repo
            .get_project(&project_id)
            .expect("read project")
            .expect("project exists");
        project.settings.glossary_ids = vec![glossary_id];
        project.settings.qa_profile = QaProfile {
            name: "Stored QA".to_owned(),
            rules: vec![QaRule {
                id: "missing_terminology".to_owned(),
                name: "Stored terminology".to_owned(),
                category: QaCategory::Terminology,
                severity: QaSeverity::Error,
                enabled: true,
                settings: QaRuleSettings::default(),
            }],
            auto_check: true,
            block_on_error: true,
            block_on_warning: false,
        };
        project_repo
            .update_project(&project)
            .expect("update project");

        let now = chrono::Utc::now();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id,
            filename: "qa.txt".to_owned(),
            format: FileFormat::Txt,
            relative_path: PathBuf::from("qa.txt"),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: Default::default(),
        };
        project_repo.add_file(&file).expect("project file");

        let mut segment = Segment::new(file.id, project_id, 0, "猫".to_owned());
        segment.target = "kitten".to_owned();
        segment.target_present = true;
        SegmentRepository::new(&mcp.rt.db)
            .create_segment(&segment)
            .expect("segment");

        let mut glossary = Glossary::new(
            "Selected".to_owned(),
            LanguageCode::new("ja").expect("source locale"),
            LanguageCode::new("en").expect("target locale"),
        );
        glossary.id = glossary_id;
        let glossary_repo = GlossaryRepository::new(&mcp.rt.db);
        glossary_repo.create_glossary(&glossary).expect("glossary");
        glossary_repo
            .add_entry(&GlossaryEntry::new(
                glossary_id,
                "猫".to_owned(),
                "cat".to_owned(),
            ))
            .expect("glossary entry");
        // `project_glossary_links` is the authority for a project's
        // glossaries; this fixture writes the `settings.glossary_ids` mirror
        // the way a pre-L05-04 project does, and adoption is what a real open
        // makes of it.
        housecat_core::db::migrations::adopt_settings_glossary_links(
            &mcp.rt.db.get().expect("connection"),
        )
        .expect("adopt glossary links");

        let params = json!({"segment_id": segment.id.to_string()})
            .as_object()
            .expect("object")
            .clone();
        let response = mcp.dispatch("qa_check", &params).await.expect("MCP QA");
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        let wire = serde_json::to_value(result).expect("response JSON");
        let body: Value = serde_json::from_str(
            wire["content"][0]["text"]
                .as_str()
                .expect("text response"),
        )
        .expect("QA JSON");

        assert_eq!(body["issues"][0]["rule_id"], "missing_terminology");
        assert_eq!(body["issues"][0]["severity"], "error");
        assert_eq!(body["issues"][0]["suggestion"], "cat");
    }

    // -- L05-03: one recognizer, reached by every adapter -------------------

    /// The shared fixture corpus. The desktop adapter runs the same strings in
    /// `src-tauri/src/commands/glossary/glossary_tests.rs`.
    const LATIN_CORPUS: &[&str] = &[
        "the cat sleeps",
        "the feline sleeps",
        "a Feline and a CAT",
        "concatenate",
        "nothing to see here",
    ];
    const JAPANESE_CORPUS: &[&str] = &["猫です", "黒猫", "猫", "黒猫です"];

    fn recognition_fixture(
        source_locale: &str,
        target_locale: &str,
        term: &str,
        synonym: Option<&str>,
    ) -> (HousecatMcp, Uuid) {
        use housecat_core::db::{GlossaryRepository, ProjectRepository};
        use housecat_core::models::{Glossary, GlossaryEntry, LanguageCode, Project};

        let mcp = HousecatMcp::new(Runtime::in_memory());
        let glossary_id = Uuid::new_v4();
        let mut project = Project::new(
            "Adapter agreement".to_owned(),
            LanguageCode::new(source_locale).expect("source locale"),
            LanguageCode::new(target_locale).expect("target locale"),
            PathBuf::from("adapter-agreement"),
        );
        project.settings.glossary_ids = vec![glossary_id];
        let project_id = project.id;
        ProjectRepository::new(&mcp.rt.db)
            .create_project(&project)
            .expect("project");

        let mut glossary = Glossary::new(
            "Adapter agreement".to_owned(),
            LanguageCode::new(source_locale).expect("source locale"),
            LanguageCode::new(target_locale).expect("target locale"),
        );
        glossary.id = glossary_id;
        let repo = GlossaryRepository::new(&mcp.rt.db);
        repo.create_glossary(&glossary).expect("glossary");
        let mut entry =
            GlossaryEntry::new(glossary_id, term.to_owned(), "target".to_owned());
        if let Some(synonym) = synonym {
            entry.source_synonyms = vec![synonym.to_owned()];
        }
        repo.add_entry(&entry).expect("entry");
        // `project_glossary_links` is the authority for a project's
        // glossaries; this fixture writes the `settings.glossary_ids` mirror
        // the way a pre-L05-04 project does, and adoption is what a real open
        // makes of it.
        housecat_core::db::migrations::adopt_settings_glossary_links(
            &mcp.rt.db.get().expect("connection"),
        )
        .expect("adopt glossary links");
        (mcp, project_id)
    }

    async fn mcp_recognition(mcp: &HousecatMcp, project_id: Uuid, text: &str) -> Value {
        let params = json!({"project_id": project_id.to_string(), "text": text})
            .as_object()
            .expect("object")
            .clone();
        let response = mcp
            .dispatch("glossary_match", &params)
            .await
            .expect("glossary_match");
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        let wire = serde_json::to_value(result).expect("response JSON");
        serde_json::from_str(wire["content"][0]["text"].as_str().expect("text")).expect("body")
    }

    /// The lane's match-gate clause: recognition fixtures agree across
    /// adapters. Asserted on the whole result, not a summary count.
    #[tokio::test]
    async fn cli_mcp_and_core_recognition_agree_on_the_fixture_corpus() {
        for (source, target, term, synonym, corpus) in [
            ("en", "fr", "cat", Some("feline"), LATIN_CORPUS),
            ("ja", "en", "猫", None, JAPANESE_CORPUS),
        ] {
            let (mcp, project_id) = recognition_fixture(source, target, term, synonym);
            for text in corpus {
                let core = serde_json::to_value(
                    housecat_core::services::terminology::recognize_project_text(
                        &mcp.rt.db, &project_id, text, None,
                    )
                    .expect("core recognition"),
                )
                .expect("core JSON");
                let cli = serde_json::to_value(
                    crate::cli::glossary::recognize_terms(&mcp.rt.db, &project_id, text, None)
                        .expect("cli recognition"),
                )
                .expect("cli JSON");
                let mcp_body = mcp_recognition(&mcp, project_id, text).await;
                assert_eq!(cli, core, "CLI diverged from the service on {text:?}");
                assert_eq!(mcp_body, core, "MCP diverged from the service on {text:?}");
            }
        }
    }

    #[tokio::test]
    async fn a_source_synonym_activates_its_entry_through_cli_and_mcp() {
        let (mcp, project_id) = recognition_fixture("en", "fr", "cat", Some("feline"));
        let cli = crate::cli::glossary::recognize_terms(
            &mcp.rt.db,
            &project_id,
            "the feline sleeps",
            None,
        )
        .expect("cli recognition");
        assert_eq!(cli.source_hits.len(), 1);
        assert_eq!(cli.source_hits[0].matched_text, "feline");
        assert_eq!(cli.entries.len(), 1);

        let body = mcp_recognition(&mcp, project_id, "the feline sleeps").await;
        assert_eq!(body["source_hits"][0]["matched_text"], "feline");
        assert_eq!(body["source_hits"][0]["form"], json!({"synonym": {"index": 0}}));
    }

    #[tokio::test]
    async fn japanese_token_boundaries_hold_through_cli_and_mcp() {
        let (mcp, project_id) = recognition_fixture("ja", "en", "猫", None);
        let inside = crate::cli::glossary::recognize_terms(&mcp.rt.db, &project_id, "猫です", None)
            .expect("cli recognition");
        assert_eq!(inside.source_hits.len(), 1);
        let compound = crate::cli::glossary::recognize_terms(&mcp.rt.db, &project_id, "黒猫", None)
            .expect("cli recognition");
        assert!(compound.source_hits.is_empty());

        assert_eq!(
            mcp_recognition(&mcp, project_id, "猫です").await["source_hits"]
                .as_array()
                .expect("array")
                .len(),
            1
        );
        assert!(mcp_recognition(&mcp, project_id, "黒猫").await["source_hits"]
            .as_array()
            .expect("array")
            .is_empty());
    }

    fn edit_params(segment_id: Uuid, operation_id: Uuid) -> JsonObject {
        json!({"id": segment_id, "target": "Updated translation", "status": "translated",
            "operation_id": operation_id, "expected_revision": 0,
            "actor_id": "untrusted-caller"}).as_object().unwrap().clone()
    }

    async fn edit_result(mcp: &HousecatMcp, params: &JsonObject) -> (bool, Value) {
        let response = mcp.dispatch("segment_update", params).await.unwrap();
        let CallToolResponse::Complete(result) = response else { panic!("expected completed tool") };
        let wire = serde_json::to_value(&result).unwrap();
        let body: Value = serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(result.structured_content.as_ref(), Some(&body));
        (result.is_error.unwrap_or(false), body)
    }

    #[tokio::test]
    async fn mcp_edit_applies_and_replays_the_same_receipt_with_trusted_actor() {
        let (_dir, mcp, project_id, segment_id) = edit_fixture().await;
        let operation_id = Uuid::new_v4();
        let params = edit_params(segment_id, operation_id);
        let (failed, first) = edit_result(&mcp, &params).await;
        assert!(!failed);
        assert_eq!(first["operation_id"], json!(operation_id));
        assert_eq!(first["outcome"]["applied"]["value"]["segment"]["revision"], 1);
        assert_eq!(first["outcome"]["applied"]["value"]["segment"]["modified_by"], "mcp:local");
        assert_eq!(edit_result(&mcp, &params).await, (false, first));
        assert_eq!(imported_segments(&mcp, &project_id)[0].revision, 1);
    }

    #[tokio::test]
    async fn mcp_edit_stale_revision_and_reused_id_are_structured_tool_errors() {
        let (_dir, mcp, project_id, segment_id) = edit_fixture().await;
        let operation_id = Uuid::new_v4();
        let params = edit_params(segment_id, operation_id);
        let (_, applied) = edit_result(&mcp, &params).await;
        let stale_id = Uuid::new_v4();
        let mut stale = edit_params(segment_id, stale_id);
        stale.insert("target".into(), json!("Must not overwrite"));
        let (failed, conflict) = edit_result(&mcp, &stale).await;
        assert!(failed);
        assert_eq!(conflict["operation_id"], json!(stale_id));
        assert_eq!(conflict["outcome"]["conflict"]["entity_ids"], json!([segment_id]));
        assert_eq!(edit_result(&mcp, &stale).await, (true, conflict));
        stale.insert("operation_id".into(), json!(operation_id));
        let (failed, rejected) = edit_result(&mcp, &stale).await;
        assert!(failed);
        assert_eq!(rejected["operation_id"], json!(operation_id));
        assert_eq!(rejected["outcome"]["rejected"]["code"], "operation_id_reused");
        assert_eq!(edit_result(&mcp, &params).await, (false, applied));
        let segments = imported_segments(&mcp, &project_id);
        assert_eq!(segments[0].target, "Updated translation");
        assert_eq!(segments[0].revision, 1);
    }

    #[tokio::test]
    async fn mcp_edit_rejects_malformed_status_and_missing_caller_revision_without_writes() {
        let (_dir, mcp, project_id, segment_id) = edit_fixture().await;
        let params = edit_params(segment_id, Uuid::new_v4());
        for status in [json!("typo"), json!(""), json!(null), json!(42)] {
            let mut malformed = params.clone();
            malformed.insert("status".into(), status);
            assert!(mcp.dispatch("segment_update", &malformed).await.is_err());
        }
        for key in ["expected_revision", "operation_id"] {
            let mut missing = params.clone();
            missing.remove(key);
            assert!(mcp.dispatch("segment_update", &missing).await.is_err());
        }
        for revision in [json!("0"), json!(0.5), json!(null)] {
            let mut malformed = params.clone();
            malformed.insert("expected_revision".into(), revision);
            assert!(mcp.dispatch("segment_update", &malformed).await.is_err());
        }
        assert_eq!(imported_segments(&mcp, &project_id)[0].revision, 0);
    }

    #[test]
    fn mcp_edit_schema_requires_caller_revision_and_operation_identity() {
        let catalogue = tools();
        let tool = catalogue.iter().find(|t| t.name == "segment_update").unwrap();
        let required = tool.input_schema["required"].as_array().unwrap();
        assert!(required.contains(&json!("expected_revision")));
        assert!(required.contains(&json!("operation_id")));
        assert_eq!(tool.input_schema["properties"]["expected_revision"]["type"], "integer");
    }

    /// `file_import` used to build its segments inline, dropping `speaker` and
    /// `properties` and never resolving aliases — so a VTT imported by an agent
    /// produced no speaker data at all and `voice_unattributed_speakers` came
    /// back empty for the one caller that cannot open the file itself.
    #[tokio::test]
    async fn mcp_file_import_captures_speakers_and_properties() {
        use housecat_core::db::CharacterRepository;
        use housecat_core::models::{AttributionSource, Character, CharacterAlias};

        let tmp = TempDir::new("vtt");
        let (mcp, project_id) = server_with_project(tmp.path());

        // The alias exists first, so this also proves resolution runs.
        let char_repo = CharacterRepository::new(&mcp.rt.db);
        let miyako = Character::new("miyako".to_string(), "Miyako".to_string());
        char_repo.create_character(&miyako).unwrap();
        char_repo
            .add_alias(&CharacterAlias::new(miyako.id, None, "miyako".to_string()))
            .unwrap();

        let file = tmp.path().join("scene.vtt");
        std::fs::write(&file, VTT_WITH_SPEAKERS).unwrap();

        mcp.dispatch("file_import", &import_params(&project_id, &file))
            .await
            .expect("file_import failed");

        let segments = imported_segments(&mcp, &project_id);
        assert_eq!(segments.len(), 3);
        assert_eq!(
            segments
                .iter()
                .map(|s| s.speaker_raw.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("Miyako"), None, Some("Miyako")],
        );
        assert_eq!(
            segments
                .iter()
                .map(|s| s.speaker_id)
                .collect::<Vec<_>>(),
            vec![Some(miyako.id), None, Some(miyako.id)],
            "the agent-facing import never ran alias resolution",
        );
        assert_eq!(segments[0].speaker_source, Some(AttributionSource::Alias));

        // And the write-back context, without which export invents timings.
        assert_eq!(
            segments[0]
                .metadata
                .properties
                .get("timecode_start")
                .map(String::as_str),
            Some("00:00:01.000"),
        );
    }

    /// The shell's own dispatch copy knew nothing of CSV or TXT, so those files
    /// failed at import with "unsupported file format". Core's table covers
    /// them.
    #[tokio::test]
    async fn mcp_file_import_handles_formats_the_local_copy_lacked() {
        let tmp = TempDir::new("csv");
        let (mcp, project_id) = server_with_project(tmp.path());

        let file = tmp.path().join("script.csv");
        std::fs::write(&file, "source,target\nHello,\nGoodbye,\n").unwrap();

        mcp.dispatch("file_import", &import_params(&project_id, &file))
            .await
            .expect("CSV import failed");

        let segments = imported_segments(&mcp, &project_id);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].source, "Hello");
    }

    /// Round trip through the agent surface: import, then `file_export` back to
    /// disk. Both halves go through core's projections, so what the parser
    /// observed is what lands on disk.
    #[tokio::test]
    async fn mcp_round_trip_preserves_speaker_spans_and_timecodes() {
        use housecat_core::db::ProjectRepository;

        let tmp = TempDir::new("roundtrip");
        let (mcp, project_id) = server_with_project(tmp.path());

        let file = tmp.path().join("scene.vtt");
        std::fs::write(&file, VTT_WITH_SPEAKERS).unwrap();
        mcp.dispatch("file_import", &import_params(&project_id, &file))
            .await
            .expect("file_import failed");

        let file_id = ProjectRepository::new(&mcp.rt.db)
            .list_files(&project_id)
            .unwrap()[0]
            .id;
        let out = tmp.path().join("exported.vtt");

        let mut params = JsonObject::new();
        params.insert("file_id".into(), json!(file_id.to_string()));
        params.insert("output_path".into(), json!(out.to_string_lossy()));
        mcp.dispatch("file_export", &params)
            .await
            .expect("file_export failed");

        let written = std::fs::read_to_string(&out).unwrap();
        assert!(written.contains("<v Miyako>おはよう。"), "{written}");
        assert!(
            written.contains("00:00:01.000 --> 00:00:03.000")
                && written.contains("00:00:05.500 --> 00:00:07.000"),
            "the export invented timings instead of using the file's own:\n{written}",
        );
    }

    /// `file_reimport` reaches the reconciliation service, and reconciles the
    /// same way the desktop command does: same service, same fixture, same
    /// outcome. Before L02-11 no headless surface could reimport at all.
    #[tokio::test]
    async fn file_reimport_reaches_the_reconciliation_service_and_preserves_work() {
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::models::{SegmentStatus, TargetState};

        const V1: &str = "msgid \"\"\nmsgstr \"\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo\"\nmsgstr \"\"\n";
        const V2: &str = "msgid \"\"\nmsgstr \"\"\n\n\
msgctxt \"key.b\"\nmsgid \"Bravo\"\nmsgstr \"\"\n\n\
msgctxt \"key.a\"\nmsgid \"Alpha\"\nmsgstr \"\"\n\n\
msgctxt \"key.c\"\nmsgid \"Charlie\"\nmsgstr \"\"\n";

        let tmp = TempDir::new("mcp-reimport");
        let (mcp, project_id) = server_with_project(tmp.path());
        let source = tmp.path().join("strings.po");
        std::fs::write(&source, V1).unwrap();
        mcp.dispatch("file_import", &import_params(&project_id, &source))
            .await
            .expect("file_import");

        let file_id = ProjectRepository::new(&mcp.rt.db)
            .list_files(&project_id)
            .unwrap()[0]
            .id;
        let segments = SegmentRepository::new(&mcp.rt.db);
        let a = segments
            .list_segments_by_file(&file_id)
            .unwrap()
            .into_iter()
            .find(|segment| segment.metadata.original_id.as_deref() == Some("key.a"))
            .expect("key.a");
        segments
            .update_segment_target_state(
                &a.id,
                &TargetState::present("アルファ".into()),
                SegmentStatus::Approved,
            )
            .unwrap();

        // The source is reordered and gains a unit.
        std::fs::write(&source, V2).unwrap();
        let mut params = JsonObject::new();
        params.insert("file_id".into(), json!(file_id.to_string()));
        let response = mcp.dispatch("file_reimport", &params).await.expect("file_reimport");
        let receipt = successful_body(response);
        assert_eq!(receipt["preserved"], 2);
        assert_eq!(receipt["added"], 1);
        assert_eq!(receipt["changed_source"], 0);
        assert_eq!(receipt["removed_retained"], 0);

        let after = segments
            .list_segments_by_file(&file_id)
            .unwrap()
            .into_iter()
            .find(|segment| segment.metadata.original_id.as_deref() == Some("key.a"))
            .expect("key.a survives");
        assert_eq!(after.id, a.id, "the segment id survives a headless reimport");
        assert_eq!(after.target, "アルファ");
        assert!(after.target_present);
        assert_eq!(after.status, SegmentStatus::Approved);
        assert_eq!(after.index, 1, "and it followed its key");

        // An unknown file is the service's file_not_found, not a panic; a
        // missing argument is invalid params, before the service.
        let mut unknown = JsonObject::new();
        unknown.insert("file_id".into(), json!(Uuid::new_v4().to_string()));
        let error = mcp.dispatch("file_reimport", &unknown).await.unwrap_err();
        assert!(error.message.starts_with("file_not_found: "), "{}", error.message);
        assert!(mcp.dispatch("file_reimport", &JsonObject::new()).await.is_err());
    }

    /// `file_export_preserved` reaches the service: a legacy DOCX import is
    /// refused with `legacy_project` naming the conversion entry and nothing
    /// is written; `file_export` still refuses DOCX through the core writer.
    #[tokio::test]
    async fn file_export_preserved_reaches_the_service_and_file_export_is_untouched() {
        use housecat_core::db::ProjectRepository;
        const DOCX: &[u8] =
            include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");

        use housecat_core::db::SegmentRepository;
        use housecat_core::models::{FileFormat, FileStats, ProjectFile};
        use housecat_core::parser::BilingualParser;

        let tmp = TempDir::new("docx-preserved");
        let (mcp, project_id) = server_with_project(tmp.path());
        let file = tmp.path().join("legacy.docx");
        std::fs::write(&file, DOCX).unwrap();
        // A project imported before preserved delivery: the legacy string
        // parser's rows, seeded directly. `file_import` no longer produces
        // them (L00-02, item 2); the scenario it proved is unchanged.
        let parsed = housecat_core::parser::DocxParser::new().parse_bytes(DOCX).unwrap();
        let project_file = ProjectFile {
            id: Uuid::new_v4(),
            project_id,
            filename: "legacy.docx".into(),
            format: FileFormat::Docx,
            relative_path: PathBuf::from("legacy.docx"),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats::default(),
            metadata: parsed.metadata.properties.clone(),
        };
        ProjectRepository::new(&mcp.rt.db).add_file(&project_file).unwrap();
        SegmentRepository::new(&mcp.rt.db)
            .bulk_insert_segments(&crate::cli::file::parsed_to_segments(&parsed, project_file.id, project_id))
            .unwrap();
        let file_id = project_file.id;
        let out = tmp.path().join("out.docx");
        let mut params = JsonObject::new();
        params.insert("file_id".into(), json!(file_id.to_string()));
        params.insert("output_path".into(), json!(out.to_string_lossy()));

        let error = mcp
            .dispatch("file_export_preserved", &params)
            .await
            .unwrap_err();
        assert!(error.message.starts_with("legacy_project: "), "{}", error.message);
        assert!(error.message.contains("convert_legacy_docx_project"), "{}", error.message);
        assert!(!out.exists());

        let error = mcp.dispatch("file_export", &params).await.unwrap_err();
        assert!(error.message.contains("not supported"), "{}", error.message);
        assert!(!out.exists());
        // A required argument missing is invalid params, before the service.
        let mut incomplete = JsonObject::new();
        incomplete.insert("file_id".into(), json!(file_id.to_string()));
        assert!(mcp.dispatch("file_export_preserved", &incomplete).await.is_err());
    }

    // -- V2 (explicit target presence) ---------------------------------------

    const V2_TOOLS: &[&str] = &[
        "segment_edit_v2",
        "segment_confirm",
        "segment_batch_v2",
        "segment_grid_v2",
        "segment_undo_v2",
        "segment_resume_v2",
    ];

    /// Dispatch a tool and return `(is_error, structured body)`, asserting the
    /// text content and the structured content carry the same JSON.
    async fn structured_result(
        mcp: &HousecatMcp,
        name: &str,
        params: &JsonObject,
    ) -> (bool, Value) {
        let response = mcp
            .dispatch(name, params)
            .await
            .unwrap_or_else(|error| panic!("{name} returned a protocol error: {error:?}"));
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        let wire = serde_json::to_value(&result).unwrap();
        let body: Value =
            serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(result.structured_content.as_ref(), Some(&body));
        (result.is_error.unwrap_or(false), body)
    }

    fn object(value: Value) -> JsonObject {
        value.as_object().unwrap().clone()
    }

    // ====================================================================
    // L04-06 item 2: a project's memories, through the MCP adapter
    // ====================================================================

    /// `Self::ok` returns text content only, so a link tool's body is read
    /// out of the text block rather than through `structured_result`.
    async fn text_body(mcp: &HousecatMcp, name: &str, params: &JsonObject) -> Value {
        let response = mcp
            .dispatch(name, params)
            .await
            .unwrap_or_else(|error| panic!("{name} returned a protocol error: {error:?}"));
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        let wire = serde_json::to_value(&result).unwrap();
        serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    /// The shared script — link A appended, link B read-only at priority 0,
    /// move A to priority 5, unlink B — run identically in
    /// `src-tauri/src/commands/tm.rs` and `crates/housecat-headless/src/cli/tm.rs`.
    /// All three assert these same rows and this same mirror.
    #[tokio::test]
    async fn mcp_link_unlink_and_relink_write_the_links_and_the_mirror() {
        use housecat_core::db::TmRepository;
        use housecat_core::models::{LanguageCode, TmType, TranslationMemory};

        let dir = TempDir::new("project-tm-links");
        let (mcp, project_id) = server_with_project(dir.path());
        housecat_core::db::run_migrations(&mcp.rt.db).unwrap();

        let memory = |name: &str| {
            let mut tm = TranslationMemory::new_master(
                name.to_owned(),
                LanguageCode::new_unchecked("ja-JP"),
                LanguageCode::new_unchecked("en-US"),
            );
            tm.tm_type = TmType::Project;
            TmRepository::new(&mcp.rt.db).create_tm(&tm).unwrap();
            tm.id
        };
        let a = memory("A");
        let b = memory("B");

        text_body(&mcp, "project_tm_link", &object(json!({
            "project_id": project_id.to_string(), "tm_id": a.to_string(),
        }))).await;
        text_body(&mcp, "project_tm_link", &object(json!({
            "project_id": project_id.to_string(), "tm_id": b.to_string(),
            "priority": 0, "read_only": true,
        }))).await;
        text_body(&mcp, "project_tm_relink", &object(json!({
            "project_id": project_id.to_string(), "tm_id": a.to_string(), "priority": 5,
        }))).await;
        text_body(&mcp, "project_tm_unlink", &object(json!({
            "project_id": project_id.to_string(), "tm_id": b.to_string(),
        }))).await;

        let conn = mcp.rt.db.get().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT tm_id, priority, read_only FROM project_tm_links
                 WHERE project_id = ? ORDER BY priority, tm_id",
            )
            .unwrap();
        let rows: Vec<(String, i32, i64)> = stmt
            .query_map([project_id.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows, vec![(a.to_string(), 5, 0)]);

        let raw: String = conn
            .query_row(
                "SELECT settings FROM projects WHERE id = ?",
                [project_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&raw).unwrap()["tm_ids"],
            json!([a.to_string()]),
            "the mirror follows the links"
        );
        drop(stmt);
        drop(conn);

        let listed = text_body(&mcp, "project_tm_links", &object(json!({
            "project_id": project_id.to_string(),
        }))).await;
        assert_eq!(listed["links"][0]["tm_id"], a.to_string());
        assert_eq!(listed["links"][0]["priority"], 5);
        assert_eq!(listed["links"][0]["read_only"], false);
    }

    #[tokio::test]
    async fn mcp_double_linking_and_unknown_memories_fail_by_name() {
        use housecat_core::db::TmRepository;
        use housecat_core::models::{LanguageCode, TmType, TranslationMemory};

        let dir = TempDir::new("project-tm-links-errors");
        let (mcp, project_id) = server_with_project(dir.path());
        housecat_core::db::run_migrations(&mcp.rt.db).unwrap();
        let mut tm = TranslationMemory::new_master(
            "A".to_owned(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        tm.tm_type = TmType::Project;
        TmRepository::new(&mcp.rt.db).create_tm(&tm).unwrap();

        text_body(&mcp, "project_tm_link", &object(json!({
            "project_id": project_id.to_string(), "tm_id": tm.id.to_string(),
        }))).await;

        let repeat = mcp
            .dispatch("project_tm_link", &object(json!({
                "project_id": project_id.to_string(), "tm_id": tm.id.to_string(),
            })))
            .await;
        assert!(format!("{repeat:?}").contains("already linked"), "{repeat:?}");

        let ghost = mcp
            .dispatch("project_tm_link", &object(json!({
                "project_id": project_id.to_string(), "tm_id": Uuid::new_v4().to_string(),
            })))
            .await;
        assert!(format!("{ghost:?}").contains("not found"), "{ghost:?}");
    }

    // ====================================================================
    // L05-04 item 2: a project's glossaries, through the MCP adapter
    // ====================================================================

    /// The shared script — link A appended, link B at priority 0, move A to
    /// priority 5, unlink B — run identically in
    /// `src-tauri/src/commands/glossary.rs` and
    /// `crates/housecat-headless/src/cli/glossary.rs`. All three assert these
    /// same rows and this same mirror.
    #[tokio::test]
    async fn mcp_glossary_link_unlink_and_reprioritise_write_the_links_and_the_mirror() {
        use housecat_core::db::GlossaryRepository;
        use housecat_core::models::{Glossary, LanguageCode};

        let dir = TempDir::new("project-glossary-links");
        let (mcp, project_id) = server_with_project(dir.path());
        housecat_core::db::run_migrations(&mcp.rt.db).unwrap();

        let glossary = |name: &str| {
            let glossary = Glossary::new(
                name.to_owned(),
                LanguageCode::new_unchecked("ja-JP"),
                LanguageCode::new_unchecked("en-US"),
            );
            GlossaryRepository::new(&mcp.rt.db)
                .create_glossary(&glossary)
                .unwrap();
            glossary.id
        };
        let a = glossary("A");
        let b = glossary("B");

        text_body(&mcp, "project_glossary_link", &object(json!({
            "project_id": project_id.to_string(), "glossary_id": a.to_string(),
        }))).await;
        text_body(&mcp, "project_glossary_link", &object(json!({
            "project_id": project_id.to_string(), "glossary_id": b.to_string(), "priority": 0,
        }))).await;
        text_body(&mcp, "project_glossary_reprioritise", &object(json!({
            "project_id": project_id.to_string(), "glossary_id": a.to_string(), "priority": 5,
        }))).await;
        text_body(&mcp, "project_glossary_unlink", &object(json!({
            "project_id": project_id.to_string(), "glossary_id": b.to_string(),
        }))).await;

        let conn = mcp.rt.db.get().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT glossary_id, priority FROM project_glossary_links
                 WHERE project_id = ? ORDER BY priority, glossary_id",
            )
            .unwrap();
        let rows: Vec<(String, i32)> = stmt
            .query_map([project_id.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows, vec![(a.to_string(), 5)]);

        let raw: String = conn
            .query_row(
                "SELECT settings FROM projects WHERE id = ?",
                [project_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&raw).unwrap()["glossary_ids"],
            json!([a.to_string()]),
            "the mirror follows the links"
        );
        drop(stmt);
        drop(conn);

        let listed = text_body(&mcp, "project_glossary_links", &object(json!({
            "project_id": project_id.to_string(),
        }))).await;
        assert_eq!(listed["links"][0]["glossary_id"], a.to_string());
        assert_eq!(listed["links"][0]["priority"], 5);
        assert_eq!(listed["links"][0]["name"], "A");
    }

    #[tokio::test]
    async fn mcp_double_linking_and_unknown_glossaries_fail_by_name() {
        use housecat_core::db::GlossaryRepository;
        use housecat_core::models::{Glossary, LanguageCode};

        let dir = TempDir::new("project-glossary-links-errors");
        let (mcp, project_id) = server_with_project(dir.path());
        housecat_core::db::run_migrations(&mcp.rt.db).unwrap();
        let glossary = Glossary::new(
            "A".to_owned(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        GlossaryRepository::new(&mcp.rt.db)
            .create_glossary(&glossary)
            .unwrap();

        text_body(&mcp, "project_glossary_link", &object(json!({
            "project_id": project_id.to_string(), "glossary_id": glossary.id.to_string(),
        }))).await;

        let repeat = mcp
            .dispatch("project_glossary_link", &object(json!({
                "project_id": project_id.to_string(), "glossary_id": glossary.id.to_string(),
            })))
            .await;
        assert!(format!("{repeat:?}").contains("already linked"), "{repeat:?}");

        let ghost = mcp
            .dispatch("project_glossary_link", &object(json!({
                "project_id": project_id.to_string(), "glossary_id": Uuid::new_v4().to_string(),
            })))
            .await;
        assert!(format!("{ghost:?}").contains("not found"), "{ghost:?}");
    }

    /// A project with one file and three segments sharing a source, all absent.
    fn repeated_fixture() -> (TempDir, HousecatMcp, Uuid, Uuid, Vec<Uuid>) {
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::models::{FileFormat, FileStats, ProjectFile, Segment};

        let dir = TempDir::new("v2-contract");
        let (mcp, project_id) = server_with_project(dir.path());
        housecat_core::db::run_migrations(&mcp.rt.db).unwrap();
        let now = chrono::Utc::now();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id,
            filename: "repeated.txt".to_owned(),
            format: FileFormat::Txt,
            relative_path: PathBuf::from("repeated.txt"),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: Default::default(),
        };
        ProjectRepository::new(&mcp.rt.db).add_file(&file).unwrap();
        let repo = SegmentRepository::new(&mcp.rt.db);
        let ids = (0..3)
            .map(|index| {
                let segment = Segment::new(file.id, project_id, index, "Repeated line".to_owned());
                repo.create_segment(&segment).unwrap();
                segment.id
            })
            .collect();
        (dir, mcp, project_id, file.id, ids)
    }

    #[test]
    fn mcp_v2_tools_are_catalogued_and_state_explicit_presence() {
        for name in V2_TOOLS {
            let tool = tool(name);
            let description = tool.description.as_deref().unwrap_or_default();
            assert!(
                description.contains("presence"),
                "{name} must tell the model it takes an explicit target presence: {description}"
            );
            let required: Vec<&str> = tool.input_schema["required"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            assert!(required.contains(&"operation_id"), "{name} must require operation_id");
            assert!(
                !properties(&tool).contains_key("actor_id"),
                "{name} must not expose actor_id"
            );
        }
        let edit = tool("segment_edit_v2");
        let required = edit.input_schema["required"].as_array().unwrap();
        assert!(required.contains(&json!("expected_revision")));
        assert!(required.contains(&json!("patch")));
        assert_eq!(edit.input_schema["properties"]["expected_revision"]["type"], "integer");
    }

    /// Packet L00-02, item 2: `file_import` of a `.docx` reaches the
    /// preserved service; the rows say so.
    #[tokio::test]
    async fn mcp_file_import_routes_docx_to_the_preserved_service() {
        const DOCX: &[u8] = include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");
        let dir = TempDir::new("docx-import");
        let (mcp, project_id) = server_with_project(dir.path());
        let source = dir.path().join("doc.docx");
        std::fs::write(&source, DOCX).unwrap();
        let response = mcp.dispatch("file_import", &import_params(&project_id, &source)).await.unwrap();
        let CallToolResponse::Complete(result) = response else { panic!("expected completed tool") };
        assert!(!result.is_error.unwrap_or(false));
        let wire = serde_json::to_value(&result).unwrap();
        let body: Value = serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap();
        let file_id = body["file_id"].as_str().unwrap().to_string();
        let conn = mcp.rt.db.get().unwrap();
        let current: i64 = conn
            .query_row("SELECT COUNT(*) FROM preserved_documents WHERE file_id = ? AND role = 'current'", [&file_id], |r| r.get(0))
            .unwrap();
        assert_eq!(current, 1);
        let unbound_or_present: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM segments WHERE file_id = ? AND (target_present <> 0 OR metadata NOT LIKE '%housecat:docx-unit%')",
                [&file_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unbound_or_present, 0, "every segment is absent and bound; no legacy row");
        assert_eq!(body["unit_count"].as_i64().unwrap(), conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM segments WHERE file_id = ?", [&file_id], |r| r.get(0)).unwrap());
        drop(conn);
        let error = mcp.dispatch("file_import", &import_params(&project_id, &source)).await.unwrap_err();
        assert!(error.message.contains("already_imported"), "{error:?}");
    }

    /// Packet L00-02, item 1: `segment_find` with `replace` persists the
    /// pair through the shared service as journaled schema-2 edits.
    #[tokio::test]
    async fn mcp_segment_find_replace_persists_present_empty_through_journaled_edits() {
        let (_dir, mcp, project_id, _file, ids) = repeated_fixture();
        let conn = mcp.rt.db.get().unwrap();
        conn.execute(
            "UPDATE segments SET target = 'x', target_present = 1 WHERE id = ?",
            [ids[0].to_string()],
        )
        .unwrap();
        drop(conn);
        let params = object(json!({
            "project_id": project_id, "find": "x", "replace": "", "case_sensitive": true
        }));
        let response = mcp.dispatch("segment_find", &params).await.unwrap();
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        assert!(!result.is_error.unwrap_or(false));
        let wire = serde_json::to_value(&result).unwrap();
        let body: Value =
            serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(body["replaced"], 1);
        assert_eq!(body["replacements"][0]["after_target"], "");
        assert_eq!(body["replacements"][0]["after_target_present"], true);
        assert_eq!(body["skipped"].as_array().unwrap().len(), 0);
        let conn = mcp.rt.db.get().unwrap();
        let rows: Vec<(i64, String, i64, i64)> = conn
            .prepare("SELECT idx, target, target_present, edit_revision FROM segments WHERE project_id = ? ORDER BY idx")
            .unwrap()
            .query_map([project_id.to_string()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            vec![(0, String::new(), 1, 1), (1, String::new(), 0, 0), (2, String::new(), 0, 0)]
        );
        let (count, actor, schema): (i64, String, i64) = conn
            .query_row(
                "SELECT COUNT(*), MIN(actor_id), MIN(request_schema) FROM operations",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((count, actor.as_str(), schema), (1, "mcp:local", 2));
    }

    #[tokio::test]
    async fn mcp_edit_v2_set_empty_is_present_and_v1_name_still_dispatches_v1() {
        let (_dir, mcp, project_id, _file, ids) = repeated_fixture();
        let operation_id = Uuid::new_v4();
        let params = object(json!({
            "segment_id": ids[0], "operation_id": operation_id, "expected_revision": 0,
            "patch": {"target": {"set": ""}}
        }));
        let (failed, first) = structured_result(&mcp, "segment_edit_v2", &params).await;
        assert!(!failed);
        assert_eq!(first["operation_id"], json!(operation_id));
        let snapshot = &first["outcome"]["applied"]["value"]["segment"];
        assert_eq!(snapshot["revision"], 1);
        assert_eq!(snapshot["target"], "");
        assert_eq!(snapshot["target_present"], true);
        assert_eq!(snapshot["modified_by"], "mcp:local");
        assert_eq!(
            structured_result(&mcp, "segment_edit_v2", &params).await,
            (false, first.clone())
        );

        let stale_id = Uuid::new_v4();
        let mut stale = params.clone();
        stale.insert("operation_id".into(), json!(stale_id));
        stale.insert("patch".into(), json!({"target": "unset"}));
        let (failed, conflict) = structured_result(&mcp, "segment_edit_v2", &stale).await;
        assert!(failed);
        assert_eq!(conflict["operation_id"], json!(stale_id));
        assert_eq!(conflict["outcome"]["conflict"]["entity_ids"], json!([ids[0]]));

        // Forged actor and missing revision are protocol errors before any write.
        let mut forged = params.clone();
        forged.insert("actor_id".into(), json!("mcp:forged"));
        assert!(mcp.dispatch("segment_edit_v2", &forged).await.is_err());
        let mut missing = params.clone();
        missing.remove("expected_revision");
        assert!(mcp.dispatch("segment_edit_v2", &missing).await.is_err());
        let mut bare = params.clone();
        bare.insert("patch".into(), json!({"target": ""}));
        assert!(mcp.dispatch("segment_edit_v2", &bare).await.is_err());
        assert_eq!(imported_segments(&mcp, &project_id)[0].revision, 1);

        // The V1 name still runs V1: a V1 receipt carries no presence field.
        let v1 = object(json!({"id": ids[1], "target": "V1 text", "status": "translated",
            "operation_id": Uuid::new_v4(), "expected_revision": 0}));
        let (failed, body) = edit_result(&mcp, &v1).await;
        assert!(!failed);
        let snapshot = &body["outcome"]["applied"]["value"]["segment"];
        assert_eq!(snapshot["target"], "V1 text");
        assert!(snapshot.get("target_present").is_none());
        // ...and a V2-shaped request sent to the V1 name is an argument error
        // (no scalar `target`), never a silent V1 apply.
        let mut v2_to_v1 = params.clone();
        v2_to_v1.insert("operation_id".into(), json!(Uuid::new_v4()));
        v2_to_v1.insert("expected_revision".into(), json!(1));
        assert!(mcp.dispatch("segment_update", &v2_to_v1).await.is_err());
        assert_eq!(imported_segments(&mcp, &project_id)[0].revision, 1);
    }

    #[tokio::test]
    async fn mcp_batch_grid_undo_and_resume_v2_return_presence_receipts() {
        let (_dir, mcp, project_id, file_id, ids) = repeated_fixture();
        let donor = object(json!({
            "segment_id": ids[0], "operation_id": Uuid::new_v4(), "expected_revision": 0,
            "patch": {"target": {"set": "Shared translation"}, "status": {"set": "translated"}}
        }));
        let (failed, _) = structured_result(&mcp, "segment_edit_v2", &donor).await;
        assert!(!failed);

        // batch_v2 resolves the project from the session when omitted.
        mcp.dispatch("project_open", &object(json!({"project_id": project_id})))
            .await
            .unwrap();
        let batch_id = Uuid::new_v4();
        let batch = object(json!({
            "operation_id": batch_id,
            "intent": {"kind": "propagation", "source_segment_id": ids[0],
                "source_expected_revision": 1, "scope_file_id": null},
            "changes": [{"segment_id": ids[1], "expected_revision": 0,
                "patch": {"target": {"set": "Shared translation"}, "status": {"set": "draft"}}}]
        }));
        let (failed, applied) = structured_result(&mcp, "segment_batch_v2", &batch).await;
        assert!(!failed, "{applied}");
        assert_eq!(applied["operation_id"], json!(batch_id));
        let change = &applied["outcome"]["applied"]["value"]["changes"][0];
        assert_eq!(change["before"]["target_present"], false);
        assert_eq!(change["after"]["target_present"], true);
        assert_eq!(change["after"]["modified_by"], "mcp:local");
        assert_eq!(
            structured_result(&mcp, "segment_batch_v2", &batch).await,
            (false, applied.clone())
        );
        let mut forged = batch.clone();
        forged.insert("actor_id".into(), json!("mcp:forged"));
        assert!(mcp.dispatch("segment_batch_v2", &forged).await.is_err());

        let grid_id = Uuid::new_v4();
        let grid = object(json!({
            "operation_id": grid_id, "project_id": project_id, "scope_file_id": null,
            "groups": [{"donor_file_id": file_id, "donor_segment_id": ids[0],
                "donor_expected_revision": 1, "donor_expected_source": "Repeated line",
                "targets": [{"file_id": file_id, "segment_id": ids[2], "expected_revision": 0}]}]
        }));
        let (failed, grid_applied) = structured_result(&mcp, "segment_grid_v2", &grid).await;
        assert!(!failed, "{grid_applied}");
        let change = &grid_applied["outcome"]["applied"]["value"]["changes"][0];
        assert_eq!(change["segment_id"], json!(ids[2]));
        assert_eq!(change["after"]["target_present"], true);
        assert_eq!(change["after"]["modified_by"], "mcp:local");

        let resume = object(json!({"operation_id": grid_id}));
        let (failed, resumed) = structured_result(&mcp, "segment_resume_v2", &resume).await;
        assert!(!failed, "{resumed}");
        assert_eq!(resumed["operation_id"], json!(grid_id));
        assert_eq!(resumed["outcome"]["schema"], "v2");
        assert_eq!(resumed["outcome"]["outcome"], grid_applied["outcome"]);

        let undo_id = Uuid::new_v4();
        let undo = object(json!({"operation_id": undo_id, "original_operation_id": grid_id}));
        let (failed, undone) = structured_result(&mcp, "segment_undo_v2", &undo).await;
        assert!(!failed, "{undone}");
        let change = &undone["outcome"]["applied"]["value"]["changes"][0];
        assert_eq!(change["before"]["target_present"], true);
        assert_eq!(change["after"]["target_present"], false);
        assert_eq!(change["after"]["target"], "");
        assert_eq!(change["after"]["modified_by"], "mcp:local");

        // A stale grid is a structured tool error carrying the conflict outcome.
        let mut stale = grid.clone();
        stale.insert("operation_id".into(), json!(Uuid::new_v4()));
        let (failed, conflict) = structured_result(&mcp, "segment_grid_v2", &stale).await;
        assert!(failed);
        assert!(conflict["outcome"]["conflict"].is_object(), "{conflict}");

        let segments = imported_segments(&mcp, &project_id);
        assert!(segments[1].target_present);
        assert!(!segments[2].target_present);
    }

    // ---- the action registry, through the tool dispatch

    fn structured(response: CallToolResponse) -> (bool, Value) {
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        (
            result.is_error.unwrap_or(false),
            result.structured_content.clone().expect("structured content"),
        )
    }

    #[test]
    fn every_registry_action_is_a_tool_with_the_registry_schema() {
        use housecat_core::services::actions;
        let catalogue = tools();
        for action in actions::all() {
            let tool = catalogue
                .iter()
                .find(|tool| tool.name == action.spec.id)
                .unwrap_or_else(|| panic!("{} is not a tool", action.spec.id));
            // Identical to the registry's schema, except that a project the
            // session can supply is not required.
            let mut expected = actions::input_schema(&action.spec);
            if let Some(required) = expected["required"].as_array_mut() {
                let session_backed = action.spec.params.iter().any(|param| {
                    param.name == "project_id" && param.context == Some(actions::Context::Project)
                });
                if session_backed {
                    required.retain(|name| name != "project_id");
                }
            }
            assert_eq!(Value::Object((*tool.input_schema).clone()), expected, "{}", action.spec.id);
            assert_eq!(tool.description.as_deref(), Some(action.spec.about));
        }
    }

    #[tokio::test]
    async fn a_registry_action_reports_refusals_as_error_and_next_and_uses_the_session_project() {
        let tmp = TempDir::new("mcp-actions");
        let (mcp, project_id) = server_with_project(tmp.path());

        // A refusal is a tool result, not a protocol error.
        let mut params = JsonObject::new();
        params.insert("project_id".into(), json!(project_id.to_string()));
        let (is_error, body) =
            structured(mcp.dispatch("kit_import", &params).await.expect("a tool result"));
        assert!(is_error);
        assert_eq!(body["error"], "`kit_import` needs `path`.");
        assert!(body["next"].as_str().unwrap().starts_with("Add `path`"), "{body}");

        let mut params = JsonObject::new();
        params.insert("file_id".into(), json!(Uuid::new_v4().to_string()));
        params.insert("dry_run".into(), json!(true));
        let (is_error, body) = structured(
            mcp.dispatch("file_restore_removed", &params).await.expect("a tool result"),
        );
        assert!(is_error);
        assert!(body["next"].as_str().unwrap().contains("project_files"), "{body}");

        // With no project_id and no session project, the registry says so...
        let (is_error, body) = structured(
            mcp.dispatch("kit_list", &JsonObject::new()).await.expect("a tool result"),
        );
        assert!(is_error);
        assert_eq!(body["error"], "`kit_list` needs `project_id`.");

        // ...and after project_open the session project stands in.
        let mut open = JsonObject::new();
        open.insert("project_id".into(), json!(project_id.to_string()));
        mcp.dispatch("project_open", &open).await.expect("project_open");
        let (is_error, body) = structured(
            mcp.dispatch("kit_list", &JsonObject::new()).await.expect("a tool result"),
        );
        assert!(!is_error, "{body}");
        assert_eq!(body["count"], 0);
    }
}
