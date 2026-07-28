use std::borrow::Cow;
use std::sync::Arc;

use rmcp::handler::server::tool::ToolCallContext;
use rmcp::handler::server::wrapper::Json;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, Content, Implementation,
    JsonObject, ListToolsResult, MetaObject, ServerCapabilities, ServerInfo, Tool,
};
use rmcp::service::{RequestContext, RoleServer, serve_server};
use rmcp::transport::io::StdioTransport;
use rmcp::ErrorData as McpError;

use crate::cli::Runtime;

pub async fn serve(rt: &Runtime) -> anyhow::Result<()> {
    let handler = HousecatMcp::new(rt.clone());
    let info = ServerInfo {
        protocol_version: Default::default(),
        capabilities: ServerCapabilities {
            tools: Some(rmcp::model::ServerCapabilitiesTools {
                list_changed: Some(true),
            }),
            ..Default::default()
        },
        server_info: Implementation {
            name: "housecat-mcp".into(),
            version: "0.1.0".into(),
        },
        instructions: Some("HouseCat CAT tool — translation memory, glossary, QA, MT, and character cards for AI-driven translation workflows.".into()),
        meta: None,
        icons: None,
    };
    let service = handler.with_info(info);
    let transport = StdioTransport::default();
    serve_server(service, transport).await?;
    Ok(())
}

fn object_schema() -> Arc<JsonObject> {
    Arc::new(JsonObject::new())
}

fn schema_with(props: serde_json::Value, required: Vec<&str>) -> Arc<JsonObject> {
    let mut map = serde_json::Map::new();
    map.insert("type".into(), "object".into());
    map.insert("properties".into(), props);
    map.insert("required".into(), serde_json::Value::Array(required.into_iter().map(|s| serde_json::Value::String(s.into())).collect()));
    Arc::new(map)
}

fn schema_str_prop(name: &str, desc: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("type".into(), "string".into());
    map.insert("description".into(), desc.into());
    serde_json::Value::Object(map)
}

fn schema_int_prop(name: &str, desc: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("type".into(), "integer".into());
    map.insert("description".into(), desc.into());
    serde_json::Value::Object(map)
}

fn schema_bool_prop(name: &str, desc: &str) -> serde_json::Value {
    let _ = name;
    let mut map = serde_json::Map::new();
    map.insert("type".into(), "boolean".into());
    map.insert("description".into(), desc.into());
    serde_json::Value::Object(map)
}

fn schema_array_prop(name: &str, desc: &str, items_type: &str) -> serde_json::Value {
    let mut items = serde_json::Map::new();
    items.insert("type".into(), items_type.into());
    let mut map = serde_json::Map::new();
    map.insert("type".into(), "array".into());
    map.insert("items".into(), serde_json::Value::Object(items));
    map.insert("description".into(), desc.into());
    serde_json::Value::Object(map)
}

#[derive(Clone)]
struct HousecatMcp {
    rt: crate::cli::Runtime,
}

impl HousecatMcp {
    fn new(rt: crate::cli::Runtime) -> Self {
        Self { rt }
    }
}

fn param_str(params: &JsonObject, key: &str) -> String {
    params.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn param_opt_str(params: &JsonObject, key: &str) -> Option<String> {
    params.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn param_opt_u64(params: &JsonObject, key: &str) -> Option<u64> {
    params.get(key).and_then(|v| v.as_u64())
}

fn param_str_array(params: &JsonObject, key: &str) -> Vec<String> {
    params.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default()
}

fn list_tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "project_list",
            "List all translation projects",
            object_schema(),
        ),
        Tool::new(
            "project_get",
            "Get a project by ID",
            schema_with(
                serde_json::json!({"id": schema_str_prop("id", "Project UUID")}),
                vec!["id"],
            ),
        ),
        Tool::new(
            "project_create",
            "Create a new translation project",
            schema_with(
                serde_json::json!({
                    "name": schema_str_prop("name", "Project name"),
                    "source_lang": schema_str_prop("source_lang", "Source language code (e.g. ja-JP)"),
                    "target_lang": schema_str_prop("target_lang", "Target language code (e.g. en-US)"),
                    "path": schema_str_prop("path", "Directory path for the project"),
                }),
                vec!["name", "source_lang", "target_lang", "path"],
            ),
        ),
        Tool::new(
            "project_stats",
            "Get detailed project statistics",
            schema_with(
                serde_json::json!({"project_id": schema_str_prop("project_id", "Project UUID")}),
                vec!["project_id"],
            ),
        ),
        Tool::new(
            "project_files",
            "List files in a project",
            schema_with(
                serde_json::json!({"project_id": schema_str_prop("project_id", "Project UUID")}),
                vec!["project_id"],
            ),
        ),
        Tool::new(
            "segment_list",
            "List segments in a project with optional status filter",
            schema_with(
                serde_json::json!({
                    "project_id": schema_str_prop("project_id", "Project UUID"),
                    "status": schema_str_prop("status", "Filter: draft, translated, reviewed, approved"),
                    "limit": schema_int_prop("limit", "Max results (default 20)"),
                }),
                vec!["project_id"],
            ),
        ),
        Tool::new(
            "segment_get",
            "Get a segment with context",
            schema_with(
                serde_json::json!({"id": schema_str_prop("id", "Segment UUID")}),
                vec!["id"],
            ),
        ),
        Tool::new(
            "segment_update",
            "Update a segment's target translation",
            schema_with(
                serde_json::json!({
                    "id": schema_str_prop("id", "Segment UUID"),
                    "target": schema_str_prop("target", "Translated text"),
                    "status": schema_str_prop("status", "draft, translated, reviewed, approved"),
                }),
                vec!["id", "target", "status"],
            ),
        ),
        Tool::new(
            "segment_find",
            "Find and optionally replace text in project segments",
            schema_with(
                serde_json::json!({
                    "project_id": schema_str_prop("project_id", "Project UUID"),
                    "find": schema_str_prop("find", "Text to find"),
                    "replace": schema_str_prop("replace", "Text to replace with"),
                    "regex": schema_bool_prop("regex", "Use regex"),
                    "case_sensitive": schema_bool_prop("case_sensitive", "Case sensitive"),
                }),
                vec!["project_id", "find"],
            ),
        ),
        Tool::new(
            "tm_list",
            "List all translation memories",
            object_schema(),
        ),
        Tool::new(
            "tm_find_matches",
            "Find TM matches for a source text",
            schema_with(
                serde_json::json!({
                    "text": schema_str_prop("text", "Source text to match"),
                    "source_lang": schema_str_prop("source_lang", "Source language code"),
                    "target_lang": schema_str_prop("target_lang", "Target language code"),
                    "tm_ids": schema_array_prop("tm_ids", "TM UUIDs to search", "string"),
                    "project_id": schema_str_prop("project_id", "Project UUID"),
                    "threshold": schema_int_prop("threshold", "Fuzzy threshold (default 75)"),
                }),
                vec!["text", "source_lang", "target_lang", "tm_ids", "project_id"],
            ),
        ),
        Tool::new(
            "tm_concordance",
            "Full-text search across translation memories",
            schema_with(
                serde_json::json!({
                    "query": schema_str_prop("query", "Search query"),
                    "source_lang": schema_str_prop("source_lang", "Source language code"),
                    "target_lang": schema_str_prop("target_lang", "Target language code"),
                    "tm_ids": schema_array_prop("tm_ids", "TM UUIDs to search", "string"),
                    "limit": schema_int_prop("limit", "Max results (default 50)"),
                }),
                vec!["query", "source_lang", "target_lang", "tm_ids"],
            ),
        ),
        Tool::new(
            "glossary_list",
            "List all glossaries",
            object_schema(),
        ),
        Tool::new(
            "glossary_entries",
            "List entries in a glossary",
            schema_with(
                serde_json::json!({"glossary_id": schema_str_prop("glossary_id", "Glossary UUID")}),
                vec!["glossary_id"],
            ),
        ),
        Tool::new(
            "glossary_match",
            "Find matching glossary terms in text",
            schema_with(
                serde_json::json!({
                    "text": schema_str_prop("text", "Text to search"),
                    "glossary_ids": schema_array_prop("glossary_ids", "Glossary UUIDs", "string"),
                }),
                vec!["text", "glossary_ids"],
            ),
        ),
        Tool::new(
            "qa_check",
            "Run QA checks on a segment or project",
            schema_with(
                serde_json::json!({
                    "segment_id": schema_str_prop("segment_id", "Segment UUID"),
                    "project_id": schema_str_prop("project_id", "Project UUID"),
                }),
                vec![],
            ),
        ),
        Tool::new(
            "character_list",
            "List character cards in a project",
            schema_with(
                serde_json::json!({"project_path": schema_str_prop("project_path", "Project directory path")}),
                vec!["project_path"],
            ),
        ),
        Tool::new(
            "character_get",
            "Get a character card by ID",
            schema_with(
                serde_json::json!({
                    "project_path": schema_str_prop("project_path", "Project directory path"),
                    "id": schema_str_prop("id", "Character card short ID"),
                }),
                vec!["project_path", "id"],
            ),
        ),
        Tool::new(
            "prompt_list",
            "List versioned translation prompts",
            object_schema(),
        ),
        Tool::new(
            "prompt_render",
            "Render a translation prompt template",
            schema_with(
                serde_json::json!({
                    "id": schema_str_prop("id", "Prompt UUID"),
                    "source": schema_str_prop("source", "Source text"),
                    "target": schema_str_prop("target", "Existing target"),
                    "character": schema_str_prop("character", "Character voice context"),
                    "context_before": schema_str_prop("context_before", "Preceding source"),
                    "context_after": schema_str_prop("context_after", "Following source"),
                }),
                vec!["id", "source"],
            ),
        ),
        Tool::new(
            "pretranslate",
            "Pre-translate project segments using TM matches",
            schema_with(
                serde_json::json!({
                    "project_id": schema_str_prop("project_id", "Project UUID"),
                    "tm_ids": schema_array_prop("tm_ids", "TM UUIDs to use", "string"),
                    "threshold": schema_int_prop("threshold", "Fuzzy threshold (default 75)"),
                    "only_untranslated": schema_bool_prop("only_untranslated", "Skip translated segments"),
                    "lock": schema_bool_prop("lock", "Lock after pre-translation"),
                    "status": schema_str_prop("status", "Target status: draft, translated, reviewed"),
                }),
                vec!["project_id", "tm_ids"],
            ),
        ),
    ]
}

impl HousecatMcp {
    async fn dispatch(&self, name: &str, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        match name {
            "project_list" => self.project_list(params).await,
            "project_get" => self.project_get(params).await,
            "project_create" => self.project_create(params).await,
            "project_stats" => self.project_stats(params).await,
            "project_files" => self.project_files(params).await,
            "segment_list" => self.segment_list(params).await,
            "segment_get" => self.segment_get(params).await,
            "segment_update" => self.segment_update(params).await,
            "segment_find" => self.segment_find(params).await,
            "tm_list" => self.tm_list(params).await,
            "tm_find_matches" => self.tm_find_matches(params).await,
            "tm_concordance" => self.tm_concordance(params).await,
            "glossary_list" => self.glossary_list(params).await,
            "glossary_entries" => self.glossary_entries(params).await,
            "glossary_match" => self.glossary_match(params).await,
            "qa_check" => self.qa_check(params).await,
            "character_list" => self.character_list(params).await,
            "character_get" => self.character_get(params).await,
            "prompt_list" => self.prompt_list(params).await,
            "prompt_render" => self.prompt_render(params).await,
            "pretranslate" => self.pretranslate(params).await,
            _ => Err(McpError::method_not_found::<&str>()).map(|_: ()| unreachable!()),
        }
    }

    fn json_response(val: serde_json::Value) -> Result<CallToolResponse, McpError> {
        Ok(CallToolResult::success(vec![Content::text(serde_json::to_string_pretty(&val).unwrap_or_default())]).into())
    }

    fn text_response(s: String) -> Result<CallToolResponse, McpError> {
        Ok(CallToolResult::success(vec![Content::text(s)]).into())
    }

    async fn project_list(&self, _: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::ProjectRepository;
        let repo = ProjectRepository::new(&self.rt.db);
        let projects = repo.list_projects().map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(projects).unwrap())
    }

    async fn project_get(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::ProjectRepository;
        let id = param_str(params, "id");
        let uuid = uuid::Uuid::parse_str(&id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let repo = ProjectRepository::new(&self.rt.db);
        let project = repo.get_project(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(project).unwrap())
    }

    async fn project_create(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::ProjectRepository;
        use housecat_core::models::{LanguageCode, Project};

        let name = param_str(params, "name");
        let source_lang = param_str(params, "source_lang");
        let target_lang = param_str(params, "target_lang");
        let path = param_str(params, "path");

        let source = LanguageCode::new(&source_lang).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let target = LanguageCode::new(&target_lang).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let project_path = std::path::PathBuf::from(&path);
        if !project_path.exists() {
            std::fs::create_dir_all(&project_path).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        }
        if !housecat_core::git::GitRepo::is_repo(&project_path) {
            housecat_core::git::GitRepo::init(&project_path).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        }
        let project = Project::new(name, source, target, project_path);
        let repo = ProjectRepository::new(&self.rt.db);
        repo.create_project(&project).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(project).unwrap())
    }

    async fn project_stats(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::core::segmentation::word_count;

        let project_id = param_str(params, "project_id");
        let uuid = uuid::Uuid::parse_str(&project_id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;

        let project_repo = ProjectRepository::new(&self.rt.db);
        let _project = project_repo.get_project(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?.ok_or_else(|| McpError::invalid_params("Project not found".to_string(), None))?;

        let segment_repo = SegmentRepository::new(&self.rt.db);
        let segments = segment_repo.list_segments_by_project(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;

        let total = segments.len() as u32;
        let translated = segments.iter().filter(|s| !s.target.trim().is_empty()).count() as u32;
        let approved = segments.iter().filter(|s| matches!(s.status, housecat_core::models::SegmentStatus::Approved)).count() as u32;
        let locked = segments.iter().filter(|s| s.locked).count() as u32;
        let total_words: u32 = segments.iter().map(|s| word_count(&s.source) as u32).sum();
        let translated_words: u32 = segments.iter().filter(|s| !s.target.trim().is_empty()).map(|s| word_count(&s.source) as u32).sum();
        let progress = if total > 0 { (translated as f32 / total as f32) * 100.0 } else { 0.0 };

        Self::json_response(serde_json::json!({
            "total_segments": total,
            "translated": translated,
            "approved": approved,
            "locked": locked,
            "draft": segments.iter().filter(|s| matches!(s.status, housecat_core::models::SegmentStatus::Draft)).count(),
            "reviewed": segments.iter().filter(|s| matches!(s.status, housecat_core::models::SegmentStatus::Reviewed)).count(),
            "total_source_words": total_words,
            "translated_source_words": translated_words,
            "segment_progress": progress,
        }))
    }

    async fn project_files(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::ProjectRepository;
        let project_id = param_str(params, "project_id");
        let uuid = uuid::Uuid::parse_str(&project_id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let repo = ProjectRepository::new(&self.rt.db);
        let files = repo.list_files(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(files).unwrap())
    }

    async fn segment_list(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::SegmentRepository;
        let project_id = param_str(params, "project_id");
        let status = param_opt_str(params, "status");
        let limit = param_opt_u64(params, "limit").unwrap_or(20) as usize;

        let p_uuid = uuid::Uuid::parse_str(&project_id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let repo = SegmentRepository::new(&self.rt.db);

        let segments = if let Some(s) = status {
            let st = match s.as_str() {
                "draft" => housecat_core::models::SegmentStatus::Draft,
                "translated" => housecat_core::models::SegmentStatus::Translated,
                "reviewed" => housecat_core::models::SegmentStatus::Reviewed,
                "approved" => housecat_core::models::SegmentStatus::Approved,
                _ => return Err(McpError::invalid_params(format!("Unknown status: {}", s), None)),
            };
            repo.list_segments_by_status(&p_uuid, st).map_err(|e| McpError::internal_error(e.to_string(), None))?
        } else {
            repo.list_segments_by_project(&p_uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?
        };

        let total = segments.len();
        let displayed: Vec<_> = segments.into_iter().take(limit).collect();

        Self::json_response(serde_json::json!({
            "total": total,
            "count": displayed.len(),
            "segments": displayed,
        }))
    }

    async fn segment_get(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::SegmentRepository;
        let id = param_str(params, "id");
        let uuid = uuid::Uuid::parse_str(&id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let repo = SegmentRepository::new(&self.rt.db);
        let result = repo.get_segment_with_context(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        match result {
            Some((prev, curr, next)) => Self::json_response(serde_json::json!({"previous": prev, "current": curr, "next": next})),
            None => Self::text_response("Segment not found".into()),
        }
    }

    async fn segment_update(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::SegmentRepository;
        let id = param_str(params, "id");
        let target = param_str(params, "target");
        let status = param_str(params, "status");

        let uuid = uuid::Uuid::parse_str(&id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let segment_status = match status.as_str() {
            "draft" => housecat_core::models::SegmentStatus::Draft,
            "translated" => housecat_core::models::SegmentStatus::Translated,
            "reviewed" => housecat_core::models::SegmentStatus::Reviewed,
            "approved" => housecat_core::models::SegmentStatus::Approved,
            _ => return Err(McpError::invalid_params(format!("Unknown status: {}", status), None)),
        };
        let repo = SegmentRepository::new(&self.rt.db);
        repo.update_segment_target(&uuid, &target, segment_status).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::text_response(format!(r#"{{"updated": "{}"}}"#, id))
    }

    async fn segment_find(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::SegmentRepository;
        let project_id = param_str(params, "project_id");
        let find = param_str(params, "find");
        let replace = param_opt_str(params, "replace");
        let use_regex = params.get("regex").and_then(|v| v.as_bool()).unwrap_or(false);
        let case_sensitive = params.get("case_sensitive").and_then(|v| v.as_bool()).unwrap_or(false);

        let p_uuid = uuid::Uuid::parse_str(&project_id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let repo = SegmentRepository::new(&self.rt.db);
        let segments = repo.list_segments_by_project(&p_uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;

        let pattern = if use_regex {
            if case_sensitive { regex::Regex::new(&find) } else { regex::Regex::new(&format!("(?i){}", find)) }
        } else {
            if case_sensitive { regex::Regex::new(&regex::escape(&find)) } else { regex::Regex::new(&format!("(?i){}", &regex::escape(&find))) }
        }.map_err(|e| McpError::invalid_params(format!("Invalid pattern: {}", e), None))?;

        let mut matches = Vec::new();
        let mut replaced = 0u32;

        for segment in &segments {
            for m in pattern.find_iter(&segment.target) {
                matches.push(serde_json::json!({
                    "segment_id": segment.id.to_string(),
                    "segment_index": segment.index,
                    "matched": m.as_str(),
                }));
            }
            if let Some(ref repl) = replace {
                if pattern.is_match(&segment.target) {
                    let new_target = pattern.replace_all(&segment.target, repl.as_str()).to_string();
                    repo.update_segment_target(&segment.id, &new_target, segment.status.clone())
                        .map_err(|e| McpError::internal_error(e.to_string(), None))?;
                    replaced += 1;
                }
            }
        }

        Self::json_response(serde_json::json!({"total_matches": matches.len(), "replaced": replaced, "matches": matches}))
    }

    async fn tm_list(&self, _: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::TmRepository;
        let repo = TmRepository::new(&self.rt.db);
        let tms = repo.list_tms().map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(tms).unwrap())
    }

    async fn tm_find_matches(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::core::{TmEngine, TmEngineConfig, TmContext};
        use housecat_core::models::LanguageCode;

        let text = param_str(params, "text");
        let source_lang = param_str(params, "source_lang");
        let target_lang = param_str(params, "target_lang");
        let project_id = param_str(params, "project_id");
        let threshold = param_opt_u64(params, "threshold").unwrap_or(75) as u8;
        let tm_ids: Vec<String> = param_str_array(params, "tm_ids");

        let source = LanguageCode::new(&source_lang).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let target = LanguageCode::new(&target_lang).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let p_uuid = uuid::Uuid::parse_str(&project_id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let tm_uuids: Vec<uuid::Uuid> = tm_ids.iter().filter_map(|s| uuid::Uuid::parse_str(s).ok()).collect();

        let config = TmEngineConfig { fuzzy_threshold: threshold, ..Default::default() };
        let engine = TmEngine::new(std::sync::Arc::clone(&self.rt.db), config);
        let context = TmContext {
            preceding_source: param_opt_str(params, "preceding"),
            following_source: param_opt_str(params, "following"),
            project_id: p_uuid,
            include_project_tm: true,
            fuzzy_threshold: Some(threshold),
            max_results: Some(10),
        };

        let matches = engine.find_matches(&text, &source, &target, &tm_uuids, &context)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(matches).unwrap())
    }

    async fn tm_concordance(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::core::{TmEngine, TmEngineConfig};
        use housecat_core::models::LanguageCode;

        let query = param_str(params, "query");
        let source_lang = param_str(params, "source_lang");
        let target_lang = param_str(params, "target_lang");
        let limit = param_opt_u64(params, "limit").unwrap_or(50) as usize;
        let tm_ids: Vec<String> = param_str_array(params, "tm_ids");

        let source = LanguageCode::new(&source_lang).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let target = LanguageCode::new(&target_lang).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let tm_uuids: Vec<uuid::Uuid> = tm_ids.iter().filter_map(|s| uuid::Uuid::parse_str(s).ok()).collect();

        let config = TmEngineConfig::default();
        let engine = TmEngine::new(std::sync::Arc::clone(&self.rt.db), config);
        let results = engine.concordance_search(&query, &source, &target, &tm_uuids, limit)
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(results).unwrap())
    }

    async fn glossary_list(&self, _: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::GlossaryRepository;
        let repo = GlossaryRepository::new(&self.rt.db);
        let glossaries = repo.list_glossaries().map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(glossaries).unwrap())
    }

    async fn glossary_entries(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::GlossaryRepository;
        let glossary_id = param_str(params, "glossary_id");
        let uuid = uuid::Uuid::parse_str(&glossary_id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let repo = GlossaryRepository::new(&self.rt.db);
        let entries = repo.list_entries(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(entries).unwrap())
    }

    async fn glossary_match(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::GlossaryRepository;
        let text = param_str(params, "text");
        let glossary_ids: Vec<String> = param_str_array(params, "glossary_ids");
        let uuids: Vec<uuid::Uuid> = glossary_ids.iter().filter_map(|s| uuid::Uuid::parse_str(s).ok()).collect();
        let repo = GlossaryRepository::new(&self.rt.db);
        let entries = repo.find_matching_entries(&uuids, &text).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(entries).unwrap())
    }

    async fn qa_check(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::SegmentRepository;
        use housecat_core::core::QaEngine;
        use housecat_core::models::QaProfile;

        let segment_id = param_opt_str(params, "segment_id");
        let project_id = param_opt_str(params, "project_id");

        let repo = SegmentRepository::new(&self.rt.db);
        let profile = QaProfile::default();
        let engine = QaEngine::new(profile);

        if let Some(sid) = segment_id {
            let uuid = uuid::Uuid::parse_str(&sid).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
            let segment = repo.get_segment(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?.ok_or_else(|| McpError::invalid_params("Segment not found".into(), None))?;
            let result = engine.check_segment(&segment);
            Self::json_response(serde_json::to_value(result).unwrap())
        } else if let Some(pid) = project_id {
            let uuid = uuid::Uuid::parse_str(&pid).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
            let segments = repo.list_segments_by_project(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;
            let result = engine.check_batch(&segments);
            Self::json_response(serde_json::to_value(result).unwrap())
        } else {
            Err(McpError::invalid_params("Either segment_id or project_id is required".into(), None))
        }
    }

    async fn character_list(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::character::CharacterCardManager;
        let project_path = param_str(params, "project_path");
        let manager = CharacterCardManager::new(std::path::Path::new(&project_path));
        let cards = manager.list_cards(None).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(cards).unwrap())
    }

    async fn character_get(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::character::CharacterCardManager;
        let project_path = param_str(params, "project_path");
        let id = param_str(params, "id");
        let manager = CharacterCardManager::new(std::path::Path::new(&project_path));
        let card = manager.get_card(&id).map_err(|e| McpError::internal_error(e.to_string(), None))?;
        Self::json_response(serde_json::to_value(card).unwrap())
    }

    async fn prompt_list(&self, _: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::PromptRepository;
        let repo = PromptRepository::new(&self.rt.db);
        let prompts = repo.list_prompts().map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let mut latest: std::collections::HashMap<String, &housecat_core::models::TranslationPrompt> = std::collections::HashMap::new();
        for p in &prompts {
            if !p.is_deleted {
                let entry = latest.entry(p.name.clone()).or_insert(p);
                if p.version > entry.version {
                    *entry = p;
                }
            }
        }
        let summaries: Vec<_> = latest.values().map(|p| serde_json::json!({
            "id": p.id, "name": p.name, "version": p.version,
            "model_target": p.model_target, "updated_at": p.updated_at,
        })).collect();
        Self::json_response(serde_json::to_value(summaries).unwrap())
    }

    async fn prompt_render(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::PromptRepository;
        use housecat_core::models::PromptContext;

        let id = param_str(params, "id");
        let source = param_str(params, "source");
        let uuid = uuid::Uuid::parse_str(&id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let repo = PromptRepository::new(&self.rt.db);
        let prompt = repo.get_prompt(&uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?.ok_or_else(|| McpError::invalid_params("Prompt not found".into(), None))?;

        let ctx = PromptContext::new(source)
            .with_target(param_opt_str(params, "target").unwrap_or_default())
            .with_character(param_opt_str(params, "character").unwrap_or_default())
            .with_context(param_opt_str(params, "context_before"), param_opt_str(params, "context_after"));

        let rendered = prompt.render_template(&ctx);
        Self::json_response(serde_json::json!({"system_prompt": prompt.system_prompt, "rendered_prompt": rendered}))
    }

    async fn pretranslate(&self, params: &JsonObject) -> Result<CallToolResponse, McpError> {
        use housecat_core::db::{ProjectRepository, SegmentRepository};
        use housecat_core::core::{TmEngine, TmEngineConfig, TmContext};
        use housecat_core::models::{SegmentStatus, MatchInfo, MatchType};
        use housecat_core::models::translation_unit::TmMatchType;

        let project_id = param_str(params, "project_id");
        let threshold = param_opt_u64(params, "threshold").unwrap_or(75) as u8;
        let only_untranslated = params.get("only_untranslated").and_then(|v| v.as_bool()).unwrap_or(false);
        let lock = params.get("lock").and_then(|v| v.as_bool()).unwrap_or(false);
        let status = param_str(params, "status");
        let tm_ids: Vec<String> = param_str_array(params, "tm_ids");

        let project_uuid = uuid::Uuid::parse_str(&project_id).map_err(|e| McpError::invalid_params(e.to_string(), None))?;
        let tm_uuids: Vec<uuid::Uuid> = tm_ids.iter().filter_map(|s| uuid::Uuid::parse_str(s).ok()).collect();

        let project_repo = ProjectRepository::new(&self.rt.db);
        let project = project_repo.get_project(&project_uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?.ok_or_else(|| McpError::invalid_params("Project not found".into(), None))?;

        let segment_repo = SegmentRepository::new(&self.rt.db);
        let segments = segment_repo.list_segments_by_project(&project_uuid).map_err(|e| McpError::internal_error(e.to_string(), None))?;

        let target_status = match status.as_str() {
            "translated" => SegmentStatus::Translated,
            "reviewed" => SegmentStatus::Reviewed,
            _ => SegmentStatus::Draft,
        };

        let config = TmEngineConfig { fuzzy_threshold: threshold, ..Default::default() };
        let engine = TmEngine::new(std::sync::Arc::clone(&self.rt.db), config);

        let mut result = serde_json::json!({
            "total_segments": segments.len(),
            "processed": 0,
            "exact_matches": 0,
            "fuzzy_matches": 0,
            "skipped": 0,
            "errors": [],
        });

        let mut processed = 0;
        let mut exact = 0;
        let mut fuzzy = 0;
        let mut skipped = 0;
        let mut errors: Vec<String> = Vec::new();

        for segment in &segments {
            if only_untranslated && !segment.target.trim().is_empty() { skipped += 1; continue; }
            if segment.locked { skipped += 1; continue; }

            let context = TmContext {
                preceding_source: None, following_source: None,
                project_id: project_uuid, include_project_tm: true,
                fuzzy_threshold: Some(threshold), max_results: Some(1),
            };

            let matches = engine.find_matches(&segment.source, &project.source_lang, &project.target_lang, &tm_uuids, &context).unwrap_or_default();

            if let Some(best) = matches.first() {
                let is_exact = best.score >= 100;
                if is_exact || best.score >= threshold {
                    let match_type = match best.match_type {
                        TmMatchType::ContextDouble => MatchType::ContextDouble,
                        TmMatchType::ContextSingle => MatchType::ContextSingle,
                        TmMatchType::Exact => MatchType::Exact,
                        TmMatchType::Fuzzy => MatchType::Fuzzy,
                    };
                    let match_info = MatchInfo {
                        match_type, score: best.score, tu_id: best.tu.id, tm_id: best.tu.tm_id,
                        from_client_tm: best.from_project_tm,
                        original_source: if !is_exact { Some(best.tu.source.clone()) } else { None },
                    };
                    if let Err(e) = segment_repo.update_segment_with_match(&segment.id, &best.tu.target, target_status.clone(), Some(match_info)) {
                        errors.push(format!("Segment {}: {}", segment.index, e));
                        continue;
                    }
                    processed += 1;
                    if is_exact { exact += 1; } else { fuzzy += 1; }
                    if lock { let _ = segment_repo.set_segment_locked(&segment.id, true); }
                } else { skipped += 1; }
            } else { skipped += 1; }
        }

        result["processed"] = processed.into();
        result["exact_matches"] = exact.into();
        result["fuzzy_matches"] = fuzzy.into();
        result["skipped"] = skipped.into();
        result["errors"] = errors.into();

        Self::json_response(result)
    }
}

impl rmcp::handler::server::ServerHandler for HousecatMcp {
    fn supported_protocol_versions(&self) -> Cow<'static, [rmcp::model::ProtocolVersion]> {
        Cow::Borrowed(&[rmcp::model::ProtocolVersion::V_2025_06_18])
    }

    fn list_tools(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl std::future::Future<Output = Result<ListToolsResult, McpError>> + rmcp::service::MaybeSendFuture + '_ {
        async move {
            Ok(ListToolsResult {
                tools: list_tools(),
                next_cursor: None,
                meta: None,
            })
        }
    }

    fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> impl std::future::Future<Output = Result<CallToolResponse, McpError>> + rmcp::service::MaybeSendFuture + '_ {
        let name = request.name.to_string();
        let arguments = request.arguments.unwrap_or_default();
        async move {
            self.dispatch(&name, &arguments).await
        }
    }
}
