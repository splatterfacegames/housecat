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
            "Update a segment's target translation",
            schema(
                json!({
                    "id": p_str("Segment UUID"),
                    "target": p_str("Translated text"),
                    "status": p_str("draft, translated, reviewed, approved"),
                }),
                &["id", "target"],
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
        Tool::new("tm_list", "List all translation memories", no_args()),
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
            "Find matching glossary terms in text",
            schema(
                json!({
                    "text": p_str("Text to search"),
                    "glossary_ids": p_str_array("Glossary UUIDs"),
                }),
                &["text", "glossary_ids"],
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
                    "glossary": json!({
                        "type": "array",
                        "description": "Glossary hints",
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
    ]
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
            "tm_list" => self.tm_list().await,
            "tm_find_matches" => self.tm_find_matches(params).await,
            "tm_concordance" => self.tm_concordance(params).await,
            "glossary_list" => self.glossary_list().await,
            "glossary_entries" => self.glossary_entries(params).await,
            "glossary_match" => self.glossary_match(params).await,
            "qa_check" => self.qa_check(params).await,
            "character_list" => self.character_list(params).await,
            "character_get" => self.character_get(params).await,
            "prompt_list" => self.prompt_list().await,
            "prompt_render" => self.prompt_render(params).await,
            "pretranslate" => self.pretranslate(params).await,
            "mt_translate" => self.mt_translate(params).await,
            "file_import" => self.file_import(params).await,
            "file_export" => self.file_export(params).await,
            "git_checkpoint_create" => self.git_checkpoint_create(params).await,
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
            .get_project(&id)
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
        let translated = segments
            .iter()
            .filter(|s| !s.target.trim().is_empty())
            .count() as u32;
        let total_words: u32 = segments.iter().map(|s| word_count(&s.source) as u32).sum();
        let translated_words: u32 = segments
            .iter()
            .filter(|s| !s.target.trim().is_empty())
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
        use housecat_core::db::SegmentRepository;

        let id = Uuid::parse_str(&req_str(params, "id")?).map_err(invalid)?;
        let target = params
            .get("target")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("missing required argument `target`"))?
            .to_string();
        // Defaulting rather than requiring `status` keeps the common
        // "write a translation" call to two arguments.
        let status = match opt_str(params, "status") {
            Some(raw) => parse_status(&raw)?,
            None => housecat_core::models::SegmentStatus::Translated,
        };

        SegmentRepository::new(&self.rt.db)
            .update_segment_target(&id, &target, status)
            .map_err(internal)?;

        Self::json_response(json!({ "updated": id.to_string(), "status": status }))
    }

    async fn segment_find(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::db::SegmentRepository;

        let project_id = self.project_id(params, &["project_id"]).await?;
        let find = req_str(params, "find")?;
        let replace = opt_str(params, "replace");
        let use_regex = opt_bool(params, "regex").unwrap_or(false);
        let case_sensitive = opt_bool(params, "case_sensitive").unwrap_or(false);

        let body = if use_regex {
            find.clone()
        } else {
            regex::escape(&find)
        };
        let pattern = if case_sensitive {
            regex::Regex::new(&body)
        } else {
            regex::Regex::new(&format!("(?i){body}"))
        }
        .map_err(|e| invalid(format!("Invalid pattern: {e}")))?;

        let repo = SegmentRepository::new(&self.rt.db);
        let segments = repo
            .list_segments_by_project(&project_id)
            .map_err(internal)?;

        let mut matches = Vec::new();
        let mut replaced = 0u32;

        for segment in &segments {
            for m in pattern.find_iter(&segment.target) {
                matches.push(json!({
                    "segment_id": segment.id.to_string(),
                    "segment_index": segment.index,
                    "matched": m.as_str(),
                }));
            }
            if let Some(ref repl) = replace {
                if pattern.is_match(&segment.target) {
                    let new_target = pattern.replace_all(&segment.target, repl.as_str()).to_string();
                    repo.update_segment_target(&segment.id, &new_target, segment.status)
                        .map_err(internal)?;
                    replaced += 1;
                }
            }
        }

        Self::json_response(json!({
            "total_matches": matches.len(),
            "replaced": replaced,
            "matches": matches,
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
            // The tool schema does not expose voice scoping yet; step B14 adds it.
            segment_id: None,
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
        use housecat_core::db::GlossaryRepository;
        let text = req_str(params, "text")?;
        let ids = parse_uuids(&str_list(params, "glossary_ids"))?;
        let entries = GlossaryRepository::new(&self.rt.db)
            .find_matching_entries(&ids, &text)
            .map_err(internal)?;
        Self::ok(entries)
    }

    // -- QA ----------------------------------------------------------------

    async fn qa_check(&self, params: &JsonObject) -> Result<CallToolResponse, ErrorData> {
        use housecat_core::core::QaEngine;
        use housecat_core::db::SegmentRepository;
        use housecat_core::models::QaProfile;

        let repo = SegmentRepository::new(&self.rt.db);
        let engine = QaEngine::new(QaProfile::default());

        if let Some(raw) = opt_str(params, "segment_id") {
            let id = Uuid::parse_str(&raw).map_err(invalid)?;
            let segment = repo
                .get_segment(&id)
                .map_err(internal)?
                .ok_or_else(|| invalid("Segment not found"))?;
            return Self::ok(engine.check_segment(&segment));
        }

        let project_id = self.project_id(params, &["project_id"]).await?;
        let segments = repo
            .list_segments_by_project(&project_id)
            .map_err(internal)?;
        Self::ok(engine.check_batch(&segments))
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

        let glossary_hints: Vec<GlossaryHint> = match params.get("glossary") {
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|e| invalid(format!("invalid `glossary`: {e}")))?,
            None => Vec::new(),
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
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::models::{FileStats, ProjectFile, Segment, SegmentStatus};
        use housecat_core::parser::detect_format;

        let project_id = self.project_id(params, &["project_id"]).await?;
        let path = PathBuf::from(req_str(params, "file_path")?);
        let format = detect_format(&path);
        let parsed = parse_file_by_format(&path, format)?;

        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        let project_repo = ProjectRepository::new(&self.rt.db);
        let project = project_repo
            .get_project(&project_id)
            .map_err(internal)?
            .ok_or_else(|| invalid("Project not found"))?;

        // Store the path relative to the project when the file lives inside
        // it, so the project stays relocatable.
        let project_path = PathBuf::from(&project.path);
        let canonical_file = path.canonicalize().unwrap_or_else(|_| path.clone());
        let canonical_project = project_path
            .canonicalize()
            .unwrap_or_else(|_| project_path.clone());
        let relative_path = canonical_file
            .strip_prefix(&canonical_project)
            .map(|rel| rel.to_path_buf())
            .unwrap_or(canonical_file);

        let now = chrono::Utc::now();
        let project_file = ProjectFile {
            id: Uuid::new_v4(),
            project_id,
            filename: filename.clone(),
            format,
            relative_path,
            imported_at: now,
            modified_at: now,
            stats: FileStats {
                total_segments: parsed.segments.len() as u32,
                translated_segments: parsed
                    .segments
                    .iter()
                    .filter(|s| !s.target.is_empty())
                    .count() as u32,
                total_words: 0,
                translated_words: 0,
            },
        };
        project_repo.add_file(&project_file).map_err(internal)?;

        let segments: Vec<Segment> = parsed
            .segments
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut segment =
                    Segment::new(project_file.id, project_id, i as u32, s.source.clone());
                segment.target = s.target.clone();
                if !s.target.is_empty() {
                    segment.status = SegmentStatus::Translated;
                }
                segment.metadata.resname = s.context.clone();
                segment.metadata.original_id = s.id.clone();
                segment.metadata.max_length = s.max_length;
                segment
            })
            .collect();

        SegmentRepository::new(&self.rt.db)
            .bulk_insert_segments(&segments)
            .map_err(internal)?;

        Self::json_response(json!({
            "file_id": project_file.id.to_string(),
            "filename": filename,
            "segment_count": segments.len(),
            "source_lang": parsed.source_lang,
        }))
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

        let parsed = segments_to_parsed_file(&segments, format, &file_info.filename);
        write_file_by_format(&output_path, &parsed).map_err(internal)?;

        Self::json_response(json!({
            "exported": output_path.to_string_lossy(),
            "segment_count": segments.len(),
            "format": format,
        }))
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
}

/// Read a localization file with the parser matching its detected format.
///
/// The write side of this lives in `housecat_core::parser::write_file_by_format`;
/// there is no read equivalent in core yet, so the dispatch is spelled out here.
fn parse_file_by_format(
    path: &std::path::Path,
    format: housecat_core::models::FileFormat,
) -> Result<housecat_core::parser::ParsedFile, ErrorData> {
    use housecat_core::models::FileFormat;
    use housecat_core::parser::{
        AndroidXmlParser, BilingualParser, DocxParser, JsonI18nParser, MarkdownParser, PoParser,
        PropertiesParser, ResxParser, SdlXliffParser, SrtParser, VttParser, XliffParser,
        YamlParser,
    };

    let parsed = match format {
        FileFormat::Xliff | FileFormat::Xliff2 => XliffParser::new().parse_file(path),
        FileFormat::SdlXliff => SdlXliffParser::new().parse_file(path),
        FileFormat::Docx => DocxParser::new().parse_file(path),
        FileFormat::Json => JsonI18nParser::new().parse_file(path),
        FileFormat::Srt => SrtParser::new().parse_file(path),
        FileFormat::Vtt => VttParser::new().parse_file(path),
        FileFormat::Markdown => MarkdownParser::new().parse_file(path),
        FileFormat::Yaml => YamlParser::new().parse_file(path),
        FileFormat::AndroidXml | FileFormat::Xml => AndroidXmlParser::new().parse_file(path),
        FileFormat::Po => PoParser::new().parse_file(path),
        FileFormat::Resx => ResxParser::new().parse_file(path),
        FileFormat::Properties => PropertiesParser::new().parse_file(path),
        other => {
            return Err(invalid(format!(
                "unsupported file format for import: {other:?}"
            )))
        }
    };

    parsed.map_err(internal)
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
                 later tools may then omit `project_id`.",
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
        "tm_find_matches",
        "tm_concordance",
        "glossary_list",
        "glossary_entries",
        "glossary_match",
        "qa_check",
        "character_list",
        "character_get",
        "prompt_list",
        "prompt_render",
        "pretranslate",
        "mt_translate",
        "file_import",
        "file_export",
        "git_checkpoint_create",
    ];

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

    #[test]
    fn parse_uuids_rejects_a_malformed_id() {
        let good = Uuid::new_v4().to_string();
        assert!(parse_uuids(&[good.clone()]).is_ok());
        assert!(parse_uuids(&[good, "nope".into()]).is_err());
    }
}
