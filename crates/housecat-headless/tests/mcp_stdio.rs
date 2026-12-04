//! End-to-end test of the MCP server over a real stdio JSON-RPC session.
//!
//! Spawns the built `housecat-headless mcp` binary against a throwaway
//! database (`--db` into a temp directory — never the user's real one), then
//! drives `initialize`, `tools/list`, and a `project_open` → `segment_list`
//! pair that exercises the session project fallback.
//!
//! Every line read from the child's stdout must parse as JSON: stdout is the
//! protocol transport, so a stray `println!` anywhere in the binary or in core
//! shows up here as a hard failure rather than as a mysterious client bug.

#![cfg(feature = "mcp")]

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// The complete tool surface the server promises.
const EXPECTED_TOOLS: &[&str] = &[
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
    // L04-06: `project_tm_links` is the authority for which memories a
    // project has, so linking one is an operation every adapter can reach.
    "project_tm_links",
    "project_tm_link",
    "project_tm_unlink",
    "project_tm_relink",
    "glossary_list",
    "glossary_entries",
    "glossary_match",
    "glossary_import_tbx",
    "glossary_export_tbx",
    // L05-04: `project_glossary_links` is the authority for which glossaries a
    // project has, and QA resolves its terminology scope from it.
    "project_glossary_links",
    "project_glossary_link",
    "project_glossary_unlink",
    "project_glossary_reprioritise",
    "qa_check",
    "qa_findings",
    "qa_finding_ignore",
    "qa_finding_restore",
    "character_list",
    "character_get",
    "prompt_list",
    "prompt_render",
    "pretranslate",
    "mt_translate",
    "file_import",
    "file_export",
    // L07-03: preserved DOCX delivery.
    "file_reimport",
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
    "segmentation_preview",
    "segment_variants",
    "segment_variant_edit",
    "file_plural_check",
    "segment_icu_branch_edit",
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
    "settings_get",
    "settings_set",
    "settings_test_provider",
    "segment_resume_v2",
    "card_migrate_files",
    // Schema 11: speaker mapping through aliases (H-20) and the upgrade report.
    "speaker_list",
    "speaker_map",
    "speaker_unmap",
    "schema_report",
];

/// One untranslated unit, so the V2 edit below starts from an absent target.
const XLIFF_ONE_UNIT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="ja" target-language="en" datatype="plaintext" original="one.txt">
    <body>
      <trans-unit id="a"><source>おはよう</source></trans-unit>
      <trans-unit id="b"><source>またね</source></trans-unit>
    </body>
  </file>
</xliff>
"#;

/// No single request should take anywhere near this long; the cap exists so a
/// hung server fails the test instead of hanging CI forever.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// How long the server may take to answer its first request.
///
/// Starting is not a request: before the first reply the process has to be
/// loaded (a 245 MB debug binary) and a new database created and migrated
/// from schema 1 to the current one, and three scenarios do that at once. On
/// a machine at full load, with the test run at below-normal priority, that
/// alone went past thirty seconds: every scenario in the run died at 30.2 s
/// waiting for `initialize`, with the servers' "Database initialized" lines
/// only then arriving on stderr. Requests after that were never the slow
/// part, so they keep [`REQUEST_TIMEOUT`]; start-up gets its own allowance.
/// It is still a hard bound: a server that never starts fails the test.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(300);

/// Both limits multiplied by `HOUSECAT_TEST_TIMEOUT_SCALE` (a whole number,
/// 1 when unset), for a machine known to be slower still.
fn scaled(limit: Duration) -> Duration {
    let scale = std::env::var("HOUSECAT_TEST_TIMEOUT_SCALE")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|scale| *scale >= 1)
        .unwrap_or(1);
    limit * scale
}

/// A temp directory removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("housecat-mcp-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct McpServer {
    child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    next_id: i64,
    /// Whether the server has answered anything yet. Until it has, a wait is
    /// a wait for it to start.
    answered: bool,
    /// What the last request sent was, to name it if its reply never comes.
    waiting_for: String,
}

impl McpServer {
    async fn spawn(db_path: &PathBuf) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_housecat-headless"))
            .arg("--db")
            .arg(db_path)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Inherited on purpose: diagnostics must not go to stdout, and if
            // the server logs anything we want to see it in the test output.
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .expect("spawn housecat-headless mcp");

        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout")).lines();

        Self {
            child,
            stdin,
            stdout,
            next_id: 0,
            answered: false,
            waiting_for: "nothing yet".to_string(),
        }
    }

    async fn send(&mut self, message: Value) {
        let line = format!("{}\n", serde_json::to_string(&message).unwrap());
        self.stdin
            .write_all(line.as_bytes())
            .await
            .expect("write request");
        self.stdin.flush().await.expect("flush request");
    }

    /// Read the next protocol frame, failing loudly on non-JSON output.
    async fn read_frame(&mut self) -> Value {
        let limit = scaled(if self.answered {
            REQUEST_TIMEOUT
        } else {
            STARTUP_TIMEOUT
        });
        let line = match tokio::time::timeout(limit, self.stdout.next_line()).await {
            Ok(line) => line,
            Err(_) => {
                let state = match self.child.try_wait() {
                    Ok(Some(status)) => format!("the server has exited ({status})"),
                    Ok(None) => "the server is still running".to_string(),
                    Err(error) => format!("the server's state is unknown ({error})"),
                };
                panic!(
                    "timed out after {limit:?} waiting for the reply to {} ({}); {state}",
                    self.waiting_for,
                    if self.answered {
                        "a request"
                    } else {
                        "start-up: nothing has been answered yet"
                    },
                );
            }
        }
        .expect("read stdout")
        .expect("server closed stdout unexpectedly");
        self.answered = true;

        serde_json::from_str(&line).unwrap_or_else(|e| {
            panic!(
                "stdout is the JSON-RPC transport but a non-JSON line was written to it \
                 ({e}): {line:?}"
            )
        })
    }

    /// Send a request and return `Ok(result)` or `Err(error)`, skipping any
    /// interleaved notifications or unrelated responses.
    async fn try_request(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.waiting_for = match params.get("name").and_then(Value::as_str) {
            Some(tool) => format!("`{method}` of `{tool}` (request {id})"),
            None => format!("`{method}` (request {id})"),
        };
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
        .await;

        loop {
            let frame = self.read_frame().await;
            if frame.get("id").and_then(Value::as_i64) != Some(id) {
                continue;
            }
            if let Some(error) = frame.get("error") {
                return Err(error.clone());
            }
            return Ok(frame
                .get("result")
                .cloned()
                .unwrap_or_else(|| panic!("{method} response had no result: {frame}")));
        }
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        self.try_request(method, params)
            .await
            .unwrap_or_else(|e| panic!("{method} failed: {e}"))
    }

    async fn notify(&mut self, method: &str) {
        self.send(json!({ "jsonrpc": "2.0", "method": method }))
            .await;
    }

    /// Call a tool and decode its JSON text content.
    async fn call_tool(&mut self, name: &str, arguments: Value) -> Value {
        let result = self
            .request(
                "tools/call",
                json!({ "name": name, "arguments": arguments }),
            )
            .await;

        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("tool {name} returned no text content: {result}"));

        assert_ne!(
            result.get("isError").and_then(Value::as_bool),
            Some(true),
            "tool {name} reported an error: {text}"
        );

        serde_json::from_str(text)
            .unwrap_or_else(|e| panic!("tool {name} returned non-JSON text ({e}): {text}"))
    }

    /// Call a tool and return `(isError, decoded JSON text)` without asserting
    /// success: an edit conflict is a structured tool error that still carries
    /// its outcome.
    async fn call_tool_outcome(&mut self, name: &str, arguments: Value) -> (bool, Value) {
        let result = self
            .request(
                "tools/call",
                json!({ "name": name, "arguments": arguments }),
            )
            .await;
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("tool {name} returned no text content: {result}"));
        let body: Value = serde_json::from_str(text)
            .unwrap_or_else(|e| panic!("tool {name} returned non-JSON text ({e}): {text}"));
        assert_eq!(
            result.get("structuredContent"),
            Some(&body),
            "text and structured content must agree: {result}"
        );
        (
            result
                .get("isError")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            body,
        )
    }

    async fn shutdown(mut self) {
        drop(self.stdin);
        let _ = tokio::time::timeout(Duration::from_secs(10), self.child.wait()).await;
        let _ = self.child.kill().await;
    }
}

#[tokio::test]
async fn stdio_handshake_lists_tools_and_honors_the_session_project() {
    let dir = TempDir::new();
    let db_path = dir.join("housecat-test.db");
    let project_path = dir.join("project");
    std::fs::create_dir_all(&project_path).expect("create project dir");

    let mut server = McpServer::spawn(&db_path).await;

    // --- initialize -------------------------------------------------------
    let init = server
        .request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "housecat-mcp-test", "version": "0.0.0" },
            }),
        )
        .await;

    assert_eq!(
        init["serverInfo"]["name"].as_str(),
        Some("housecat-mcp"),
        "unexpected serverInfo: {init}"
    );
    assert!(
        init["capabilities"]["tools"].is_object(),
        "server did not advertise the tools capability: {init}"
    );
    assert!(
        init["protocolVersion"].is_string(),
        "server did not negotiate a protocol version: {init}"
    );

    server.notify("notifications/initialized").await;

    // --- tools/list -------------------------------------------------------
    let listed = server.request("tools/list", json!({})).await;
    let tools = listed["tools"].as_array().expect("tools array");
    let names: Vec<&str> = tools
        .iter()
        .map(|t| t["name"].as_str().expect("tool name"))
        .collect();

    for expected in EXPECTED_TOOLS {
        assert!(
            names.contains(expected),
            "tools/list is missing `{expected}`; got {names:?}"
        );
    }
    assert_eq!(
        names.len(),
        EXPECTED_TOOLS.len(),
        "unexpected tool count; got {names:?}"
    );

    for tool in tools {
        assert_eq!(
            tool["inputSchema"]["type"].as_str(),
            Some("object"),
            "tool {} has a non-object input schema",
            tool["name"]
        );
    }

    // --- project_create ---------------------------------------------------
    let project = server
        .call_tool(
            "project_create",
            json!({
                "name": "MCP Test Project",
                "source_lang": "ja",
                "target_lang": "en",
                "path": project_path.to_string_lossy(),
            }),
        )
        .await;
    let project_id = project["id"]
        .as_str()
        .expect("created project id")
        .to_string();

    // The project must be visible through a second tool, i.e. it really hit
    // the temp database.
    let projects = server.call_tool("project_list", json!({})).await;
    assert!(
        projects
            .as_array()
            .expect("project list")
            .iter()
            .any(|p| p["id"].as_str() == Some(project_id.as_str())),
        "project_list did not contain the project just created: {projects}"
    );

    // --- project_open then segment_list without a project_id --------------
    // Without a session project and without an explicit id there is nothing
    // to resolve, so the call is refused rather than guessed at: a tool
    // result with `isError` that says what to pass, not a protocol error.
    let (failed, rejected) = server.call_tool_outcome("segment_list", json!({})).await;
    assert!(
        failed,
        "segment_list should fail before project_open: {rejected}"
    );
    assert_eq!(rejected["error"], "`segment_list` needs `project_id`.");
    assert!(
        rejected["next"]
            .as_str()
            .is_some_and(|next| next.contains("project_list")),
        "{rejected}"
    );

    let opened = server
        .call_tool("project_open", json!({ "project_id": project_id }))
        .await;
    assert_eq!(opened["opened"].as_str(), Some(project_id.as_str()));

    // ...and succeed afterwards, resolving the project from session state.
    let segments = server.call_tool("segment_list", json!({})).await;
    assert_eq!(
        segments["total"].as_u64(),
        Some(0),
        "a freshly created project should have no segments: {segments}"
    );
    assert!(
        segments["segments"]
            .as_array()
            .expect("segments array")
            .is_empty(),
        "expected an empty segment list: {segments}"
    );

    // project_stats should resolve the same session project.
    let stats = server.call_tool("project_stats", json!({})).await;
    assert_eq!(stats["total_segments"].as_u64(), Some(0));

    server.shutdown().await;
}

/// `segment_edit_v2` over the real transport returns the V2 outcome (with
/// `target_present`) as the tool's value; a stale retry is a structured tool
/// error, not a protocol error; and the V1 name still dispatches V1.
#[tokio::test]
async fn stdio_segment_edit_v2_returns_the_outcome_and_v1_stays_v1() {
    let dir = TempDir::new();
    let db_path = dir.join("housecat-v2.db");
    let project_path = dir.join("project");
    std::fs::create_dir_all(&project_path).expect("create project dir");
    let source = project_path.join("one.xlf");
    std::fs::write(&source, XLIFF_ONE_UNIT).expect("write fixture");

    let mut server = McpServer::spawn(&db_path).await;
    server
        .request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "housecat-mcp-test", "version": "0.0.0" },
            }),
        )
        .await;
    server.notify("notifications/initialized").await;

    let project = server
        .call_tool(
            "project_create",
            json!({
                "name": "MCP V2",
                "source_lang": "ja",
                "target_lang": "en",
                "path": project_path.to_string_lossy(),
            }),
        )
        .await;
    let project_id = project["id"].as_str().expect("project id").to_string();
    server
        .call_tool(
            "file_import",
            json!({ "project_id": project_id, "file_path": source.to_string_lossy() }),
        )
        .await;
    let listed = server
        .call_tool("segment_list", json!({ "project_id": project_id }))
        .await;
    let segments = listed["segments"].as_array().expect("segments");
    assert_eq!(segments.len(), 2);
    let first = segments[0]["id"].as_str().unwrap().to_string();
    let second = segments[1]["id"].as_str().unwrap().to_string();
    assert_eq!(segments[0]["target_present"], false);

    let operation_id = uuid::Uuid::new_v4().to_string();
    let args = json!({
        "segment_id": first,
        "operation_id": operation_id,
        "expected_revision": 0,
        "patch": { "target": { "set": "" } },
    });
    let (failed, applied) = server
        .call_tool_outcome("segment_edit_v2", args.clone())
        .await;
    assert!(!failed, "{applied}");
    assert_eq!(applied["operation_id"], operation_id);
    let snapshot = &applied["outcome"]["applied"]["value"]["segment"];
    assert_eq!(snapshot["revision"], 1);
    assert_eq!(snapshot["target"], "");
    assert_eq!(snapshot["target_present"], true);
    assert_eq!(snapshot["modified_by"], "mcp:local");

    let (failed, replay) = server.call_tool_outcome("segment_edit_v2", args).await;
    assert!(!failed);
    assert_eq!(replay, applied, "same-ID retry must replay the receipt");

    let (failed, conflict) = server
        .call_tool_outcome(
            "segment_edit_v2",
            json!({
                "segment_id": first,
                "operation_id": uuid::Uuid::new_v4().to_string(),
                "expected_revision": 0,
                "patch": { "target": "unset" },
            }),
        )
        .await;
    assert!(
        failed,
        "a stale edit is a structured tool error: {conflict}"
    );
    assert_eq!(conflict["outcome"]["conflict"]["entity_ids"][0], first);
    // ...that also says what to do about it.
    assert!(
        conflict["next"]
            .as_str()
            .is_some_and(|next| next.contains("segment_get")),
        "{conflict}"
    );

    // A forged actor is refused before anything runs: the tool has no such
    // argument, and the refusal lists the ones it has.
    let (failed, forged) = server
        .call_tool_outcome(
            "segment_edit_v2",
            json!({
                "segment_id": first,
                "operation_id": uuid::Uuid::new_v4().to_string(),
                "expected_revision": 1,
                "patch": { "target": "unset" },
                "actor_id": "mcp:forged",
            }),
        )
        .await;
    assert!(failed, "forged actor_id must be rejected: {forged}");
    assert!(
        forged["error"]
            .as_str()
            .is_some_and(|error| error.contains("`actor_id`")),
        "{forged}"
    );

    // A dry run of an edit says what it would do, writes nothing, and leaves
    // its operation id free for the real call.
    let dry_id = uuid::Uuid::new_v4().to_string();
    let dry_args = json!({
        "segment_id": first,
        "operation_id": dry_id,
        "expected_revision": 1,
        "patch": { "target": { "set": "Hello again" } },
    });
    let mut dry = dry_args.clone();
    dry["dry_run"] = json!(true);
    let (failed, preview) = server.call_tool_outcome("segment_edit_v2", dry).await;
    assert!(!failed, "{preview}");
    assert_eq!(preview["changed"], false, "{preview}");
    assert_eq!(
        preview["outcome"]["applied"]["value"]["segment"]["target"],
        "Hello again"
    );
    let unchanged = server
        .call_tool("segment_get", json!({ "id": first }))
        .await;
    assert_eq!(
        unchanged["current"]["revision"], 1,
        "a dry run wrote the segment"
    );
    assert_eq!(unchanged["current"]["target"], "");
    let (failed, real) = server.call_tool_outcome("segment_edit_v2", dry_args).await;
    assert!(!failed, "the dry run used up the operation id: {real}");
    assert_eq!(real["changed"], true);
    assert_eq!(
        real["outcome"]["applied"]["value"]["segment"]["revision"],
        2
    );

    // The V1 tool name still runs V1 and its receipt carries no presence.
    let (failed, v1) = server
        .call_tool_outcome(
            "segment_update",
            json!({
                "id": second,
                "target": "Goodbye",
                "status": "translated",
                "operation_id": uuid::Uuid::new_v4().to_string(),
                "expected_revision": 0,
            }),
        )
        .await;
    assert!(!failed, "{v1}");
    let snapshot = &v1["outcome"]["applied"]["value"]["segment"];
    assert_eq!(snapshot["target"], "Goodbye");
    assert!(snapshot.get("target_present").is_none(), "{v1}");

    server.shutdown().await;
}

// ============================================================
// H-40: let an agent translate through MCP
// ============================================================

const H40_SCENE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="ja" target-language="en" datatype="plaintext" original="scene.txt">
    <body>
      <trans-unit id="a"><source>おはよう</source></trans-unit>
      <trans-unit id="b"><source>猫が好きです</source></trans-unit>
      <trans-unit id="c"><source>またね</source></trans-unit>
    </body>
  </file>
</xliff>
"#;

const H40_TMX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4"><header creationtool="t" creationtoolversion="1" segtype="sentence" o-tmf="t" adminlang="en" srclang="ja" datatype="plaintext"/>
<body><tu><tuv xml:lang="ja"><seg>おはよう</seg></tuv><tuv xml:lang="en"><seg>Good morning</seg></tuv></tu></body></tmx>
"#;

const H40_TBX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<martif type="TBX" xml:lang="ja"><martifHeader><fileDesc><sourceDesc><p>t</p></sourceDesc></fileDesc></martifHeader><text><body>
<termEntry id="c1"><langSet xml:lang="ja"><tig><term>猫</term></tig></langSet><langSet xml:lang="en"><tig><term>cat</term></tig></langSet></termEntry>
</body></text></martif>
"#;

/// Journey H-40. An agent with nothing but the MCP tools takes a file from
/// import to delivery: it sets up a project, a project memory and a glossary,
/// imports the file, reads the memory and the glossary for each line, writes
/// and confirms translations, lets QA correct it, and exports.
///
/// "Same services as the desktop" is checked afterwards against the database
/// itself: every write is a ledger operation by `mcp:local`, confirming taught
/// the project memory, and the exported bytes equal what the core export
/// service (the one the desktop command calls) writes for the same file.
#[tokio::test]
async fn h_40_an_agent_translates_a_file_through_mcp() {
    let dir = TempDir::new();
    let db_path = dir.join("housecat-h40.db");
    let project_path = dir.join("project");
    std::fs::create_dir_all(&project_path).expect("create project dir");
    let scene = project_path.join("scene.xlf");
    std::fs::write(&scene, H40_SCENE).expect("write scene");
    let tmx = dir.join("career.tmx");
    std::fs::write(&tmx, H40_TMX).expect("write tmx");
    let tbx = dir.join("terms.tbx");
    std::fs::write(&tbx, H40_TBX).expect("write tbx");
    let delivered = dir.join("delivered.xlf");

    let mut server = McpServer::spawn(&db_path).await;
    server
        .request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "housecat-h40", "version": "0.0.0" },
            }),
        )
        .await;
    server.notify("notifications/initialized").await;

    // --- set up: project, memory, glossary ---------------------------------
    let project = server
        .call_tool(
            "project_create",
            json!({
                "name": "H-40",
                "source_lang": "ja",
                "target_lang": "en",
                "path": project_path.to_string_lossy(),
            }),
        )
        .await;
    let project_id = project["id"].as_str().expect("project id").to_string();
    server
        .call_tool("project_open", json!({ "project_id": project_id }))
        .await;

    let tm_request =
        json!({ "name": "H-40 project memory", "source_lang": "ja", "target_lang": "en" });
    let mut tm_dry = tm_request.clone();
    tm_dry["dry_run"] = json!(true);
    let (failed, preview) = server.call_tool_outcome("tm_create", tm_dry).await;
    assert!(!failed, "{preview}");
    assert_eq!(
        preview["changed"], false,
        "a dry run creates nothing: {preview}"
    );
    let memories = server.call_tool("tm_list", json!({})).await;
    assert_eq!(memories.as_array().map(Vec::len), Some(0), "{memories}");
    let (_, tm) = server
        .call_tool_outcome("tm_create", tm_request.clone())
        .await;
    assert_eq!(tm["changed"], true, "{tm}");
    let tm_id = tm["id"].as_str().expect("tm id").to_string();
    let (_, tm_again) = server.call_tool_outcome("tm_create", tm_request).await;
    assert_eq!(
        tm_again["changed"], false,
        "a retried create makes no second memory"
    );
    assert_eq!(tm_again["id"], tm_id.as_str());

    let linked = server
        .call_tool("project_tm_link", json!({ "tm_id": tm_id }))
        .await;
    assert_eq!(linked["links"][0]["tm_id"], tm_id.as_str(), "{linked}");
    let imported = server
        .call_tool(
            "tm_import_tmx",
            json!({ "tm_id": tm_id, "file_path": tmx.to_string_lossy() }),
        )
        .await;
    assert_eq!(imported["imported"], 1, "{imported}");

    let (_, glossary) = server
        .call_tool_outcome(
            "glossary_create",
            json!({ "name": "H-40 terms", "source_lang": "ja", "target_lang": "en" }),
        )
        .await;
    let glossary_id = glossary["id"].as_str().expect("glossary id").to_string();
    let terms = server
        .call_tool(
            "glossary_import_tbx",
            json!({ "glossary_id": glossary_id, "file_path": tbx.to_string_lossy() }),
        )
        .await;
    assert_eq!(terms["imported"], 1, "{terms}");
    server
        .call_tool(
            "project_glossary_link",
            json!({ "glossary_id": glossary_id }),
        )
        .await;

    // --- import the file ---------------------------------------------------
    let file = server
        .call_tool(
            "file_import",
            json!({ "file_path": scene.to_string_lossy() }),
        )
        .await;
    assert_eq!(file["segment_count"], 3, "{file}");
    let file_id = file["file_id"].as_str().expect("file id").to_string();

    let listed = server.call_tool("segment_list", json!({})).await;
    let segments = listed["segments"].as_array().expect("segments").clone();
    assert_eq!(segments.len(), 3);
    let id = |index: usize| segments[index]["id"].as_str().unwrap().to_string();
    assert!(segments
        .iter()
        .all(|segment| segment["target_present"] == false));

    // The first segment of a file has no previous segment (it used to be
    // returned as its own predecessor).
    let context = server
        .call_tool("segment_get", json!({ "id": id(0) }))
        .await;
    assert!(context["previous"].is_null(), "{context}");
    assert_eq!(context["current"]["id"], id(0).as_str());
    assert_eq!(context["next"]["id"], id(1).as_str());

    // --- line 1: the memory already knows it -------------------------------
    let matches = server
        .call_tool(
            "tm_find_matches",
            json!({ "text": "おはよう", "source_lang": "ja", "target_lang": "en", "tm_ids": [tm_id] }),
        )
        .await;
    assert_eq!(matches[0]["match_percentage"], 100, "{matches}");
    let remembered = matches[0]["tu"]["target"]
        .as_str()
        .expect("match target")
        .to_string();
    assert_eq!(remembered, "Good morning");

    let edit = |segment_id: String, revision: i64, text: &str| {
        json!({
            "segment_id": segment_id,
            "operation_id": uuid::Uuid::new_v4().to_string(),
            "expected_revision": revision,
            "patch": { "target": { "set": text } },
        })
    };
    let (failed, first) = server
        .call_tool_outcome("segment_edit_v2", edit(id(0), 0, &remembered))
        .await;
    assert!(!failed, "{first}");
    assert_eq!(
        first["outcome"]["applied"]["value"]["segment"]["revision"],
        1
    );

    // --- line 2: the glossary has a term, and QA catches ignoring it -------
    let recognised = server
        .call_tool("glossary_match", json!({ "text": "猫が好きです" }))
        .await;
    assert_eq!(
        recognised["source_hits"][0]["matched_text"], "猫",
        "{recognised}"
    );
    assert_eq!(recognised["entries"][0]["target_term"], "cat");

    let (failed, wrong) = server
        .call_tool_outcome("segment_edit_v2", edit(id(1), 0, "I love my dog"))
        .await;
    assert!(!failed, "{wrong}");
    let finding = server
        .call_tool("qa_check", json!({ "segment_id": id(1) }))
        .await;
    let issue = finding["issues"]
        .as_array()
        .expect("issues")
        .iter()
        .find(|issue| issue["rule_id"] == "missing_terminology")
        .unwrap_or_else(|| panic!("QA did not flag the missing glossary term: {finding}"));
    assert_eq!(issue["suggestion"], "cat");

    // A stale write is refused as a tool result that carries the conflict.
    let (failed, stale) = server
        .call_tool_outcome("segment_edit_v2", edit(id(1), 0, "I love my cat"))
        .await;
    assert!(
        failed,
        "an edit against an old revision must not apply: {stale}"
    );
    let (failed, fixed) = server
        .call_tool_outcome("segment_edit_v2", edit(id(1), 1, "I love my cat"))
        .await;
    assert!(!failed, "{fixed}");
    let finding = server
        .call_tool("qa_check", json!({ "segment_id": id(1) }))
        .await;
    assert!(
        finding["issues"]
            .as_array()
            .expect("issues")
            .iter()
            .all(|issue| issue["rule_id"] != "missing_terminology"),
        "{finding}"
    );

    // --- line 3: nothing known; translate it -------------------------------
    let unknown = server
        .call_tool(
            "tm_find_matches",
            json!({ "text": "またね", "source_lang": "ja", "target_lang": "en", "tm_ids": [tm_id] }),
        )
        .await;
    assert_eq!(unknown.as_array().map(Vec::len), Some(0), "{unknown}");
    let (failed, third) = server
        .call_tool_outcome("segment_edit_v2", edit(id(2), 0, "See you"))
        .await;
    assert!(!failed, "{third}");

    // --- confirm: each line becomes one unit of the project memory ---------
    for (index, revision) in [(0usize, 1i64), (1, 2), (2, 1)] {
        let confirm = json!({
            "segment_id": id(index),
            "expected_revision": revision,
            "operation_id": uuid::Uuid::new_v4().to_string(),
        });
        let (failed, receipt) = server
            .call_tool_outcome("segment_confirm", confirm.clone())
            .await;
        assert!(!failed, "{receipt}");
        assert_eq!(receipt["status"], "reviewed", "{receipt}");
        assert_eq!(receipt["learned"], true, "{receipt}");
        assert_eq!(receipt["tm"]["tm_id"], tm_id.as_str());
        // The same confirm retried replays its receipt and files nothing new.
        let (failed, replay) = server.call_tool_outcome("segment_confirm", confirm).await;
        assert!(!failed, "{replay}");
        assert_eq!(
            replay, receipt,
            "a retried confirm must return the receipt it returned the first time"
        );
    }
    let learned = server
        .call_tool(
            "tm_find_matches",
            json!({ "text": "またね", "source_lang": "ja", "target_lang": "en", "tm_ids": [tm_id] }),
        )
        .await;
    assert_eq!(learned[0]["tu"]["target"], "See you", "{learned}");
    assert_eq!(learned[0]["tu"]["origin"], "confirm");

    // --- how much is left, then deliver ------------------------------------
    let stats = server.call_tool("project_stats", json!({})).await;
    assert_eq!(stats["total_segments"], 3, "{stats}");
    assert_eq!(stats["translated"], 3);
    assert_eq!(stats["reviewed"], 3);

    let export = json!({ "file_id": file_id, "output_path": delivered.to_string_lossy() });
    let mut export_dry = export.clone();
    export_dry["dry_run"] = json!(true);
    let (failed, preview) = server.call_tool_outcome("file_export", export_dry).await;
    assert!(!failed, "{preview}");
    assert_eq!(preview["segment_count"], 3);
    assert!(!delivered.exists(), "a dry run wrote the file");
    let (failed, exported) = server
        .call_tool_outcome("file_export", export.clone())
        .await;
    assert!(!failed, "{exported}");
    assert_eq!(exported["changed"], true);
    let (_, exported_again) = server.call_tool_outcome("file_export", export).await;
    assert_eq!(exported_again["changed"], false, "{exported_again}");

    server.shutdown().await;

    // --- what is on disk ---------------------------------------------------
    let bytes = std::fs::read(&delivered).expect("delivered file");
    let text = String::from_utf8(bytes.clone()).expect("utf-8");
    // Only translations were added: removing them gives back the source file.
    let stripped = text
        .replace("<target>Good morning</target>", "")
        .replace("<target>I love my cat</target>", "")
        .replace("<target>See you</target>", "");
    assert_eq!(
        stripped, H40_SCENE,
        "the export changed something other than translations"
    );

    // --- the same services as the desktop ----------------------------------
    let db =
        housecat_core::db::Database::new(db_path.clone()).expect("reopen the scratch database");
    let file_uuid = uuid::Uuid::parse_str(&file_id).unwrap();
    let by_core = dir.join("by-core.xlf");
    housecat_core::services::file_io::export_file(&db, file_uuid, &by_core, "xliff")
        .expect("core export");
    assert_eq!(
        std::fs::read(&by_core).unwrap(),
        bytes,
        "MCP and the core export service disagree"
    );

    let conn = db.get().expect("connection");
    let actors: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT DISTINCT actor_id FROM operations ORDER BY 1")
            .unwrap();
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    assert_eq!(
        actors,
        ["mcp:local"],
        "every write is a ledger operation by the MCP actor"
    );
    let operations: i64 = conn
        .query_row("SELECT COUNT(*) FROM operations", [], |row| row.get(0))
        .unwrap();
    // Four applied edits, the stale edit (a refused write is journalled too,
    // with its conflict as the outcome) and three confirms. The three
    // replayed confirms add nothing.
    assert_eq!(operations, 8);
    let reviewed: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM segments WHERE status = 'reviewed' AND target_present = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(reviewed, 3);
    let units: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM translation_units WHERE tm_id = ?1",
            [tm_id.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    // The imported unit for line 1 plus what confirming taught.
    assert!((3..=4).contains(&units), "unexpected unit count {units}");
}
