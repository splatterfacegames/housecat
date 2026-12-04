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
//! Most tools are not written here at all: every action in
//! `housecat_core::services::actions` is a tool, with the schema, the
//! description, the dry run and the `{ error, next }` refusals the registry
//! gives it (`run_action`). What is written here is `project_open` (session
//! state) and the tools that have not moved yet.
//!
//! Business logic lives in `housecat_core::services`. The tools here parse
//! arguments, call a service or a repository, and serialize the result — they
//! do not reimplement orchestration. In particular `pretranslate` calls
//! [`housecat_core::services::pretranslate::pretranslate_project`] rather than
//! keeping its own copy of the algorithm.

use std::sync::Arc;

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

fn p_str(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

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
    opt_str(params, key).ok_or_else(|| {
        ErrorData::invalid_params(format!("missing required argument `{key}`"), None)
    })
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
        use housecat_core::services::actions;

        let mut arguments = params.clone();
        if let Some(param) = session_project_param(spec) {
            // Absent, null and the empty string all mean "not given", under
            // the parameter's own name or any older spelling of it.
            let given = std::iter::once(param.name)
                .chain(param.aliases.iter().copied())
                .any(|name| {
                    arguments
                        .get(name)
                        .is_some_and(|value| !value.is_null() && value.as_str() != Some(""))
                });
            if !given {
                if let Some(project_id) = self.session.read().await.project_id {
                    arguments.insert(param.name.into(), Value::String(project_id.to_string()));
                }
            }
        }
        // An action is synchronous and may be long (a 100,000-unit TMX
        // import), so it runs off the async workers.
        let db = Arc::clone(&self.rt.db);
        let id = spec.id;
        let outcome = tokio::task::spawn_blocking(move || {
            actions::run_with_host(&db, id, &arguments, "mcp:local", &crate::keys::StoredKeys)
        })
        .await
        .map_err(internal)?;
        match outcome {
            Ok(value) => Self::json_response(value),
            Err(failure) => Ok(CallToolResult::structured_error(
                serde_json::to_value(&failure).map_err(internal)?,
            )
            .into()),
        }
    }

    /// A successful result. A JSON object is returned as structured content
    /// with the same JSON as text, so a client may read either; MCP allows
    /// only an object as structured content, so an array (`project_list`,
    /// `tm_list`, ...) is text alone.
    fn json_response(value: Value) -> Result<CallToolResponse, ErrorData> {
        if value.is_object() {
            return Ok(CallToolResult::structured(value).into());
        }
        let text = serde_json::to_string_pretty(&value).map_err(internal)?;
        Ok(CallToolResult::success(vec![ContentBlock::text(text)]).into())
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
        tools.push(Tool::new(
            spec.id,
            spec.about,
            Arc::new(action_schema(spec)),
        ));
    }
    tools
}

/// The registry's schema for an action, with one MCP-specific difference: a
/// `project_id` the session project can stand in for is not `required`,
/// because after `project_open` a caller may leave it out.
fn action_schema(spec: &housecat_core::services::actions::Spec) -> JsonObject {
    use housecat_core::services::actions::input_schema;
    let mut schema = match input_schema(spec) {
        Value::Object(map) => map,
        _ => JsonObject::new(),
    };
    if let Some(param) = session_project_param(spec) {
        if let Some(Value::Array(required)) = schema.get_mut("required") {
            required.retain(|name| name != param.name);
        }
    }
    schema
}

/// The parameter of an action that the session project (`project_open`) can
/// stand in for: the one the registry says the open project supplies. It is
/// `project_id` everywhere except `project_get`, which has always called it
/// `id`.
fn session_project_param(
    spec: &housecat_core::services::actions::Spec,
) -> Option<&'static housecat_core::services::actions::Param> {
    use housecat_core::services::actions::Context;
    spec.params
        .iter()
        .find(|param| param.context == Some(Context::Project))
}

/// The one session-state tool that lives on the MCP server itself; every
/// domain tool comes from `housecat_core::services::actions`.
fn hand_written_tools() -> Vec<Tool> {
    vec![Tool::new(
        "project_open",
        "Open a project for this session. Later tools may then omit project_id.",
        schema(
            json!({ "project_id": p_str("Project UUID to make current") }),
            &["project_id"],
        ),
    )]
}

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
    use std::path::PathBuf;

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
        "qa_findings",
        "qa_finding_ignore",
        "qa_finding_restore",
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
        "kit_segment_list",
        "kit_record_list",
        "kit_story_lines",
        "kit_upgrade",
        "kit_qa_check",
        "kit_relocate",
        "kit_deliver_byron",
        "obsidian_export",
        "obsidian_import",
        "package_import",
        "package_export",
        "segment_ask_llm",
        "segment_draft_in_character",
        "card_branch_create",
        "card_branch_list",
        "card_branch_diff",
        "card_branch_merge",
        "segment_review_set",
        "lqa_issue_add",
        "lqa_issue_resolve",
        "lqa_report",
        "lqa_report_export",
        "segment_context_cues",
        "segment_context_cue_set",
        "sync_bundle_export",
        "sync_bundle_inspect",
        "sync_bundle_import",
        "project_folder_scan",
        "project_alert_dismiss",
        "tm_create",
        "glossary_create",
        // Journey H-19: character cards.
        "card_list",
        "card_get",
        "card_create",
        "card_import",
        "card_save",
        "card_revision_list",
        "card_revision_compare",
        "card_export",
        // L08-04: a plural form is an editable thing with an identity.
        "segment_variants",
        "segment_variant_edit",
        // H-10: the plural check and one ICU branch edit.
        "file_plural_check",
        "segment_icu_branch_edit",
        // H-42: editor settings; never a key.
        "settings_get",
        "settings_set",
        "settings_test_provider",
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
        "segment_mt_draft",
        "card_stale_lines",
        "card_rework_queue",
        "segment_voice_check",
        "project_voice_set",
        "segment_replace_all",
        "file_pretranslate",
        "segment_fill_repeats",
        "batch_history",
        "batch_undo",
        "checkpoint_create",
        "checkpoint_list",
        "checkpoint_compare",
        "checkpoint_rollback",
        "work_recovered",
        "draft_restore",
        "draft_discard",
        "batch_finish",
        "project_start",
        "segment_search",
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
        // The old file-based card store, brought into the database.
        "card_migrate_files",
        // Schema 11: speaker mapping through aliases (H-20) and the upgrade report.
        "speaker_list",
        "speaker_map",
        "speaker_unmap",
        "schema_report",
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
    /// actions: 74; `kit_segment_list`, `kit_record_list`, `tm_create` and
    /// `glossary_create`: 78 (`file_export` moved into the registry, which
    /// does not change the count; nor did moving the thirty project, segment,
    /// memory, glossary, link, QA and file tools of the Ship journey, which
    /// left 34 written by hand; nor the eighteen of the second move, which
    /// left 16: `project_open`, `mt_translate`, the eleven `voice_*` tools,
    /// `file_export_preserved`, `project_backup` and `project_restore`); the
    /// eight card actions of journey H-19: 86. The third move (the eleven
    /// `voice_*` tools and `mt_translate`) left four written by hand:
    /// `project_open`, `file_export_preserved`, `project_backup` and
    /// `project_restore`. `card_migrate_files` (the card files of the old
    /// project-folder store, brought into the database): 87. The three QA
    /// review actions of journey H-16 (`qa_findings`, `qa_finding_ignore`,
    /// `qa_finding_restore`) and schema 11's `speaker_list`, `speaker_map`,
    /// `speaker_unmap` and `schema_report`: 94; the four cast-review actions
    /// of H-20, H-21 and H-24: 98; `segment_mt_draft` (H-17): 99; the fifteen
    /// batch, checkpoint, recovery and project-start actions of H-01, H-02,
    /// H-13, H-14, H-26 and H-30: 114; H-10's `file_plural_check`: 115; H-42's
    /// `settings_get`, `settings_set` and `settings_test_provider`: 118. H-10's
    /// `segment_icu_branch_edit`: 145 registry actions (146 tools).
    #[test]
    fn tool_catalogue_count_is_recorded() {
        assert_eq!(tools().len(), 146);
        assert_eq!(EXPECTED.len(), 146);
        assert_eq!(hand_written_tools().len(), 1);
        assert_eq!(housecat_core::services::actions::all().len(), 145);
    }

    /// A tool is described in exactly one place: nothing the registry holds
    /// is also written by hand.
    #[test]
    fn no_registry_action_is_also_hand_written() {
        for tool in hand_written_tools() {
            assert!(
                housecat_core::services::actions::find(&tool.name).is_none(),
                "{} is in the registry and still hand-written",
                tool.name
            );
        }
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

    /// ...and one supplied anyway is refused before anything runs: who
    /// decided is what the front end is, never what a caller says. (That a
    /// boundary marked over MCP is recorded as an agent's is checked on the
    /// row, in `housecat-core/tests/actions_registry.rs`.)
    #[tokio::test]
    async fn mark_phase_boundary_refuses_a_caller_supplied_decided_by() {
        let mcp = tmx_server();
        let id = Uuid::new_v4().to_string();
        let mut params = JsonObject::new();
        for key in [
            "project_id",
            "character_id",
            "phase_id",
            "file_id",
            "from_segment_id",
        ] {
            params.insert(key.into(), json!(id));
        }
        params.insert("decided_by".into(), json!("human"));
        let refused = refusal(&mcp, "voice_mark_phase_boundary", &params).await;
        assert!(
            refused["error"].as_str().unwrap().contains("`decided_by`"),
            "{refused}"
        );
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

    /// A list of ids may be a JSON array or one comma-separated string
    /// (which is what a model most often produces), and is parsed strictly: a
    /// typo'd id silently searching fewer memories than asked for would
    /// report "no match" for text that is in fact there.
    #[tokio::test]
    async fn id_lists_take_arrays_or_comma_separated_strings_and_are_strict() {
        let dir = TempDir::new("id-lists");
        let (mcp, project_id) = server_with_project(dir.path());
        let (a, b) = (Uuid::new_v4().to_string(), Uuid::new_v4().to_string());
        let call = |tm_ids: Value| {
            object(json!({
                "project_id": project_id.to_string(), "text": "hello",
                "source_lang": "ja", "target_lang": "en", "tm_ids": tm_ids,
            }))
        };
        for accepted in [json!([a, b]), json!(format!("{a}, {b} ,"))] {
            let matches = text_body(&mcp, "tm_find_matches", &call(accepted)).await;
            assert!(matches.as_array().is_some_and(Vec::is_empty), "{matches}");
        }
        let refused = refusal(&mcp, "tm_find_matches", &call(json!([a, "nope"]))).await;
        assert!(
            refused["error"].as_str().unwrap().contains("UUID"),
            "{refused}"
        );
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
                "units": REGULAR_COUNT + 1,
                "changed": true,
                "dry_run": false,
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
                "skipped": 0,
                "read": REGULAR_COUNT + 1,
                "changed": true,
                "dry_run": false,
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

        let refused = refusal(
            &mcp,
            "tm_export_tmx",
            &tmx_params(master.id, "output_path", &existing),
        )
        .await;
        assert!(
            refused["next"]
                .as_str()
                .unwrap()
                .contains("`project` memory"),
            "{refused}"
        );
        assert_eq!(
            std::fs::read(&existing).expect("read sentinel"),
            b"sentinel"
        );

        let absent = dir.path().join("absent.tmx");
        let refused = refusal(
            &mcp,
            "tm_export_tmx",
            &tmx_params(master.id, "output_path", &absent),
        )
        .await;
        assert!(
            refused["next"]
                .as_str()
                .unwrap()
                .contains("`project` memory"),
            "{refused}"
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
            let refused = refusal(&mcp, "tm_export_tmx", &params).await;
            assert!(
                refused.get("exported").is_none(),
                "{label} exported something: {refused}"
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
            let refused = refusal(&mcp, "tm_import_tmx", &params).await;
            assert!(
                refused.get("imported").is_none(),
                "{label} imported something: {refused}"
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

        refusal(
            &mcp,
            "tm_import_tmx",
            &tmx_params(Uuid::new_v4(), "file_path", &input),
        )
        .await;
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

        refusal(
            &mcp,
            "tm_import_tmx",
            &tmx_params(destination.id, "file_path", &truncated),
        )
        .await;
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

        refusal(
            &mcp,
            "tm_import_tmx",
            &tmx_params(destination.id, "file_path", &malformed),
        )
        .await;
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

        refusal(
            &mcp,
            "tm_import_tmx",
            &tmx_params(destination.id, "file_path", &malformed),
        )
        .await;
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
        mcp.dispatch("file_import", &import_params(&project_id, &file))
            .await
            .unwrap();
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
        let body: Value =
            serde_json::from_str(wire["content"][0]["text"].as_str().expect("text response"))
                .expect("QA JSON");

        assert_eq!(body["issues"][0]["rule_id"], "missing_terminology");
        assert_eq!(body["issues"][0]["severity"], "error");
        assert_eq!(body["issues"][0]["suggestion"], "cat");
    }

    // -- L05-03: one recognizer, reached by every adapter -------------------

    /// The shared fixture corpus.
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
        let mut entry = GlossaryEntry::new(glossary_id, term.to_owned(), "target".to_owned());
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
                        &mcp.rt.db,
                        &project_id,
                        text,
                        None,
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
        assert_eq!(
            body["source_hits"][0]["form"],
            json!({"synonym": {"index": 0}})
        );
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
        assert!(
            mcp_recognition(&mcp, project_id, "黒猫").await["source_hits"]
                .as_array()
                .expect("array")
                .is_empty()
        );
    }

    fn edit_params(segment_id: Uuid, operation_id: Uuid) -> JsonObject {
        json!({"id": segment_id, "target": "Updated translation", "status": "translated",
            "operation_id": operation_id, "expected_revision": 0})
        .as_object()
        .unwrap()
        .clone()
    }

    async fn edit_result(mcp: &HousecatMcp, params: &JsonObject) -> (bool, Value) {
        let response = mcp.dispatch("segment_update", params).await.unwrap();
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        let wire = serde_json::to_value(&result).unwrap();
        let body: Value =
            serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(result.structured_content.as_ref(), Some(&body));
        (result.is_error.unwrap_or(false), body)
    }

    #[tokio::test]
    async fn mcp_edit_applies_and_replays_the_same_receipt_with_trusted_actor() {
        let (_dir, mcp, project_id, segment_id) = edit_fixture().await;
        let operation_id = Uuid::new_v4();
        let params = edit_params(segment_id, operation_id);
        // A caller cannot name the actor: the tool has no such argument, and
        // the call is refused before anything is written (it used to be
        // ignored). The write is attributed to the adapter.
        let mut forged = params.clone();
        forged.insert("actor_id".into(), json!("untrusted-caller"));
        let refused = refusal(&mcp, "segment_update", &forged).await;
        assert!(
            refused["error"].as_str().unwrap().contains("`actor_id`"),
            "{refused}"
        );
        assert_eq!(imported_segments(&mcp, &project_id)[0].revision, 0);
        let (failed, first) = edit_result(&mcp, &params).await;
        assert!(!failed);
        assert_eq!(first["operation_id"], json!(operation_id));
        assert_eq!(
            first["outcome"]["applied"]["value"]["segment"]["revision"],
            1
        );
        assert_eq!(
            first["outcome"]["applied"]["value"]["segment"]["modified_by"],
            "mcp:local"
        );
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
        assert_eq!(
            conflict["outcome"]["conflict"]["entity_ids"],
            json!([segment_id])
        );
        assert_eq!(edit_result(&mcp, &stale).await, (true, conflict));
        stale.insert("operation_id".into(), json!(operation_id));
        let (failed, rejected) = edit_result(&mcp, &stale).await;
        assert!(failed);
        assert_eq!(rejected["operation_id"], json!(operation_id));
        assert_eq!(
            rejected["outcome"]["rejected"]["code"],
            "operation_id_reused"
        );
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
            refusal(&mcp, "segment_update", &malformed).await;
        }
        for key in ["expected_revision", "operation_id"] {
            let mut missing = params.clone();
            missing.remove(key);
            refusal(&mcp, "segment_update", &missing).await;
        }
        for revision in [json!("0"), json!(0.5), json!(null)] {
            let mut malformed = params.clone();
            malformed.insert("expected_revision".into(), revision);
            refusal(&mcp, "segment_update", &malformed).await;
        }
        assert_eq!(imported_segments(&mcp, &project_id)[0].revision, 0);
    }

    #[test]
    fn mcp_edit_schema_requires_caller_revision_and_operation_identity() {
        let catalogue = tools();
        let tool = catalogue
            .iter()
            .find(|t| t.name == "segment_update")
            .unwrap();
        let required = tool.input_schema["required"].as_array().unwrap();
        assert!(required.contains(&json!("expected_revision")));
        assert!(required.contains(&json!("operation_id")));
        assert_eq!(
            tool.input_schema["properties"]["expected_revision"]["type"],
            "integer"
        );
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
            segments.iter().map(|s| s.speaker_id).collect::<Vec<_>>(),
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
        let response = mcp
            .dispatch("file_reimport", &params)
            .await
            .expect("file_reimport");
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
        assert_eq!(
            after.id, a.id,
            "the segment id survives a headless reimport"
        );
        assert_eq!(after.target, "アルファ");
        assert!(after.target_present);
        assert_eq!(after.status, SegmentStatus::Approved);
        assert_eq!(after.index, 1, "and it followed its key");

        // An unknown file is the service's file_not_found, not a panic; a
        // missing argument is invalid params, before the service.
        let mut unknown = JsonObject::new();
        unknown.insert("file_id".into(), json!(Uuid::new_v4().to_string()));
        let refused = refusal(&mcp, "file_reimport", &unknown).await;
        assert!(
            refused["error"]
                .as_str()
                .unwrap()
                .starts_with("file_not_found: "),
            "{refused}"
        );
        assert!(
            refused["next"].as_str().unwrap().contains("project_files"),
            "{refused}"
        );
        refusal(&mcp, "file_reimport", &JsonObject::new()).await;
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
        let parsed = housecat_core::parser::DocxParser::new()
            .parse_bytes(DOCX)
            .unwrap();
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
        ProjectRepository::new(&mcp.rt.db)
            .add_file(&project_file)
            .unwrap();
        SegmentRepository::new(&mcp.rt.db)
            .bulk_insert_segments(&crate::cli::file::parsed_to_segments(
                &parsed,
                project_file.id,
                project_id,
            ))
            .unwrap();
        let file_id = project_file.id;
        let out = tmp.path().join("out.docx");
        let mut params = JsonObject::new();
        params.insert("file_id".into(), json!(file_id.to_string()));
        params.insert("output_path".into(), json!(out.to_string_lossy()));

        let (is_error, body) = structured_result(&mcp, "file_export_preserved", &params).await;
        assert!(is_error, "{body}");
        assert!(
            body["error"]
                .as_str()
                .unwrap()
                .starts_with("legacy_project: "),
            "{body}"
        );
        assert!(
            body["error"]
                .as_str()
                .unwrap()
                .contains("convert_legacy_docx_project"),
            "{body}"
        );
        assert!(!out.exists());

        // `file_export` is a registry action: its refusal is a tool result
        // with `error` and `next`, not a protocol error.
        let (is_error, body) = structured_result(&mcp, "file_export", &params).await;
        assert!(is_error, "{body}");
        // A Word document goes to the same preserved engine, so a legacy one
        // is refused the same way, naming its conversion.
        assert!(
            body["error"]
                .as_str()
                .unwrap()
                .starts_with("legacy_project: "),
            "{body}"
        );
        assert!(
            body["error"]
                .as_str()
                .unwrap()
                .contains("convert_legacy_docx_project"),
            "{body}"
        );
        assert!(body["next"].as_str().unwrap().contains("xliff"), "{body}");
        assert!(!out.exists());
        // A required argument missing is refused with { error, next } before the service.
        let mut incomplete = JsonObject::new();
        incomplete.insert("file_id".into(), json!(file_id.to_string()));
        let (is_error, body) = structured_result(&mcp, "file_export_preserved", &incomplete).await;
        assert!(is_error, "{body}");
        assert!(
            body["error"].as_str().unwrap().contains("output_path"),
            "{body}"
        );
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

    /// A registry tool's refusal: a tool result with `isError` and structured
    /// `{ error, next }`, never a protocol error.
    async fn refusal(mcp: &HousecatMcp, name: &str, params: &JsonObject) -> Value {
        let (failed, body) = structured_result(mcp, name, params).await;
        assert!(failed, "{name} should have been refused: {body}");
        for key in ["error", "next"] {
            assert!(
                body[key].as_str().is_some_and(|text| !text.is_empty()),
                "{name}: no `{key}` in {body}"
            );
        }
        body
    }

    fn object(value: Value) -> JsonObject {
        value.as_object().unwrap().clone()
    }

    // ====================================================================
    // L04-06 item 2: a project's memories, through the MCP adapter
    // ====================================================================

    /// A link tool's body, read out of the text block. (An array result has
    /// no structured content, so this works for every tool.)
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
    /// `crates/housecat-headless/src/cli/tm.rs`. Both assert these same rows and
    /// this same mirror.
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

        text_body(
            &mcp,
            "project_tm_link",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": a.to_string(),
            })),
        )
        .await;
        text_body(
            &mcp,
            "project_tm_link",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": b.to_string(),
                "priority": 0, "read_only": true,
            })),
        )
        .await;
        text_body(
            &mcp,
            "project_tm_relink",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": a.to_string(), "priority": 5,
            })),
        )
        .await;
        text_body(
            &mcp,
            "project_tm_unlink",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": b.to_string(),
            })),
        )
        .await;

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

        let listed = text_body(
            &mcp,
            "project_tm_links",
            &object(json!({
                "project_id": project_id.to_string(),
            })),
        )
        .await;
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

        text_body(
            &mcp,
            "project_tm_link",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": tm.id.to_string(),
            })),
        )
        .await;

        // The same link again is safe to repeat: the links as they are, and
        // nothing changed.
        let (failed, repeat) = structured_result(
            &mcp,
            "project_tm_link",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": tm.id.to_string(),
            })),
        )
        .await;
        assert!(!failed, "{repeat}");
        assert_eq!(repeat["changed"], false, "{repeat}");
        assert_eq!(repeat["links"].as_array().unwrap().len(), 1, "{repeat}");

        // Linking it again differently would discard what the link says, so
        // it is still refused by name, with the tool that changes a link.
        let different = refusal(
            &mcp,
            "project_tm_link",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": tm.id.to_string(), "priority": 9,
            })),
        )
        .await;
        assert!(
            different["error"]
                .as_str()
                .unwrap()
                .contains("already linked"),
            "{different}"
        );
        assert!(
            different["next"]
                .as_str()
                .unwrap()
                .contains("project_tm_relink"),
            "{different}"
        );

        let ghost = refusal(
            &mcp,
            "project_tm_link",
            &object(json!({
                "project_id": project_id.to_string(), "tm_id": Uuid::new_v4().to_string(),
            })),
        )
        .await;
        assert!(
            ghost["error"].as_str().unwrap().contains("not found"),
            "{ghost}"
        );
    }

    // ====================================================================
    // L05-04 item 2: a project's glossaries, through the MCP adapter
    // ====================================================================

    /// The shared script — link A appended, link B at priority 0, move A to
    /// priority 5, unlink B — run identically in
    /// `crates/housecat-headless/src/cli/glossary.rs`. Both assert these same
    /// rows and this same mirror.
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

        text_body(
            &mcp,
            "project_glossary_link",
            &object(json!({
                "project_id": project_id.to_string(), "glossary_id": a.to_string(),
            })),
        )
        .await;
        text_body(
            &mcp,
            "project_glossary_link",
            &object(json!({
                "project_id": project_id.to_string(), "glossary_id": b.to_string(), "priority": 0,
            })),
        )
        .await;
        text_body(
            &mcp,
            "project_glossary_reprioritise",
            &object(json!({
                "project_id": project_id.to_string(), "glossary_id": a.to_string(), "priority": 5,
            })),
        )
        .await;
        text_body(
            &mcp,
            "project_glossary_unlink",
            &object(json!({
                "project_id": project_id.to_string(), "glossary_id": b.to_string(),
            })),
        )
        .await;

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

        let listed = text_body(
            &mcp,
            "project_glossary_links",
            &object(json!({
                "project_id": project_id.to_string(),
            })),
        )
        .await;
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

        text_body(
            &mcp,
            "project_glossary_link",
            &object(json!({
                "project_id": project_id.to_string(), "glossary_id": glossary.id.to_string(),
            })),
        )
        .await;

        // The same link again is safe to repeat: the links as they are, and
        // nothing changed.
        let (failed, repeat) = structured_result(
            &mcp,
            "project_glossary_link",
            &object(json!({
                "project_id": project_id.to_string(), "glossary_id": glossary.id.to_string(),
            })),
        )
        .await;
        assert!(!failed, "{repeat}");
        assert_eq!(repeat["changed"], false, "{repeat}");
        assert_eq!(repeat["links"].as_array().unwrap().len(), 1, "{repeat}");

        // Linking it again differently would discard what the link says, so
        // it is still refused by name, with the tool that changes a link.
        let different = refusal(&mcp, "project_glossary_link", &object(json!({
            "project_id": project_id.to_string(), "glossary_id": glossary.id.to_string(), "priority": 9,
        }))).await;
        assert!(
            different["error"]
                .as_str()
                .unwrap()
                .contains("already linked"),
            "{different}"
        );
        assert!(
            different["next"]
                .as_str()
                .unwrap()
                .contains("project_glossary_reprioritise"),
            "{different}"
        );

        let ghost = refusal(
            &mcp,
            "project_glossary_link",
            &object(json!({
                "project_id": project_id.to_string(), "glossary_id": Uuid::new_v4().to_string(),
            })),
        )
        .await;
        assert!(
            ghost["error"].as_str().unwrap().contains("not found"),
            "{ghost}"
        );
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
            assert!(
                required.contains(&"operation_id"),
                "{name} must require operation_id"
            );
            assert!(
                !properties(&tool).contains_key("actor_id"),
                "{name} must not expose actor_id"
            );
        }
        let edit = tool("segment_edit_v2");
        let required = edit.input_schema["required"].as_array().unwrap();
        assert!(required.contains(&json!("expected_revision")));
        assert!(required.contains(&json!("patch")));
        assert_eq!(
            edit.input_schema["properties"]["expected_revision"]["type"],
            "integer"
        );
    }

    /// Packet L00-02, item 2: `file_import` of a `.docx` reaches the
    /// preserved service; the rows say so.
    #[tokio::test]
    async fn mcp_file_import_routes_docx_to_the_preserved_service() {
        const DOCX: &[u8] =
            include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");
        let dir = TempDir::new("docx-import");
        let (mcp, project_id) = server_with_project(dir.path());
        let source = dir.path().join("doc.docx");
        std::fs::write(&source, DOCX).unwrap();
        let response = mcp
            .dispatch("file_import", &import_params(&project_id, &source))
            .await
            .unwrap();
        let CallToolResponse::Complete(result) = response else {
            panic!("expected completed tool")
        };
        assert!(!result.is_error.unwrap_or(false));
        let wire = serde_json::to_value(&result).unwrap();
        let body: Value =
            serde_json::from_str(wire["content"][0]["text"].as_str().unwrap()).unwrap();
        let file_id = body["file_id"].as_str().unwrap().to_string();
        let conn = mcp.rt.db.get().unwrap();
        let current: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM preserved_documents WHERE file_id = ? AND role = 'current'",
                [&file_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(current, 1);
        let unbound_or_present: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM segments WHERE file_id = ? AND (target_present <> 0 OR metadata NOT LIKE '%housecat:docx-unit%')",
                [&file_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            unbound_or_present, 0,
            "every segment is absent and bound; no legacy row"
        );
        assert_eq!(
            body["unit_count"].as_i64().unwrap(),
            conn.query_row::<i64, _, _>(
                "SELECT COUNT(*) FROM segments WHERE file_id = ?",
                [&file_id],
                |r| r.get(0)
            )
            .unwrap()
        );
        drop(conn);
        let refused = refusal(&mcp, "file_import", &import_params(&project_id, &source)).await;
        assert!(
            refused["error"]
                .as_str()
                .unwrap()
                .contains("already_imported"),
            "{refused}"
        );
        assert_eq!(
            refused["file_id"],
            file_id.as_str(),
            "the refusal names the file it already is"
        );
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
            vec![
                (0, String::new(), 1, 1),
                (1, String::new(), 0, 0),
                (2, String::new(), 0, 0)
            ]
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
        assert_eq!(
            conflict["outcome"]["conflict"]["entity_ids"],
            json!([ids[0]])
        );

        // A forged actor and a missing revision are refused before any write.
        let mut forged = params.clone();
        forged.insert("actor_id".into(), json!("mcp:forged"));
        refusal(&mcp, "segment_edit_v2", &forged).await;
        let mut missing = params.clone();
        missing.remove("expected_revision");
        refusal(&mcp, "segment_edit_v2", &missing).await;
        let mut bare = params.clone();
        bare.insert("patch".into(), json!({"target": ""}));
        refusal(&mcp, "segment_edit_v2", &bare).await;
        assert_eq!(imported_segments(&mcp, &project_id)[0].revision, 1);

        // The V1 name still runs V1: a V1 receipt carries no presence field.
        let v1 = object(
            json!({"id": ids[1], "target": "V1 text", "status": "translated",
            "operation_id": Uuid::new_v4(), "expected_revision": 0}),
        );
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
        refusal(&mcp, "segment_update", &v2_to_v1).await;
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
        let refused = refusal(&mcp, "segment_batch_v2", &forged).await;
        assert!(
            refused["error"].as_str().unwrap().contains("`actor_id`"),
            "{refused}"
        );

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
        assert!(
            conflict["next"].as_str().unwrap().contains("segment_get"),
            "{conflict}"
        );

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
            result
                .structured_content
                .clone()
                .expect("structured content"),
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
            let session_backed = action
                .spec
                .params
                .iter()
                .find(|param| param.context == Some(actions::Context::Project));
            if let (Some(param), Some(required)) =
                (session_backed, expected["required"].as_array_mut())
            {
                required.retain(|name| name != param.name);
            }
            assert_eq!(
                Value::Object((*tool.input_schema).clone()),
                expected,
                "{}",
                action.spec.id
            );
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
        let (is_error, body) = structured(
            mcp.dispatch("kit_import", &params)
                .await
                .expect("a tool result"),
        );
        assert!(is_error);
        assert_eq!(body["error"], "`kit_import` needs `path`.");
        assert!(
            body["next"].as_str().unwrap().starts_with("Add `path`"),
            "{body}"
        );

        let mut params = JsonObject::new();
        params.insert("file_id".into(), json!(Uuid::new_v4().to_string()));
        params.insert("dry_run".into(), json!(true));
        let (is_error, body) = structured(
            mcp.dispatch("file_restore_removed", &params)
                .await
                .expect("a tool result"),
        );
        assert!(is_error);
        assert!(
            body["next"].as_str().unwrap().contains("project_files"),
            "{body}"
        );

        // With no project_id and no session project, the registry says so...
        let (is_error, body) = structured(
            mcp.dispatch("kit_list", &JsonObject::new())
                .await
                .expect("a tool result"),
        );
        assert!(is_error);
        assert_eq!(body["error"], "`kit_list` needs `project_id`.");

        // ...and after project_open the session project stands in.
        let mut open = JsonObject::new();
        open.insert("project_id".into(), json!(project_id.to_string()));
        mcp.dispatch("project_open", &open)
            .await
            .expect("project_open");
        let (is_error, body) = structured(
            mcp.dispatch("kit_list", &JsonObject::new())
                .await
                .expect("a tool result"),
        );
        assert!(!is_error, "{body}");
        assert_eq!(body["count"], 0);
    }
}
