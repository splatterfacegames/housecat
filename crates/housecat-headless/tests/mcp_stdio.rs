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
    "tm_export_tmx",
    "tm_find_matches",
    "tm_concordance",
    "glossary_list",
    "glossary_entries",
    "glossary_match",
    "glossary_import_tbx",
    "glossary_export_tbx",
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
];

/// No single request should take anywhere near this long; the cap exists so a
/// hung server fails the test instead of hanging CI forever.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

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
        let line = tokio::time::timeout(REQUEST_TIMEOUT, self.stdout.next_line())
            .await
            .expect("timed out waiting for a response")
            .expect("read stdout")
            .expect("server closed stdout unexpectedly");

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
        self.send(json!({ "jsonrpc": "2.0", "method": method })).await;
    }

    /// Call a tool and decode its JSON text content.
    async fn call_tool(&mut self, name: &str, arguments: Value) -> Value {
        let result = self
            .request("tools/call", json!({ "name": name, "arguments": arguments }))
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
    let project_id = project["id"].as_str().expect("created project id").to_string();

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
    // to resolve, so the call must be rejected rather than guess.
    let rejected = server
        .try_request(
            "tools/call",
            json!({ "name": "segment_list", "arguments": {} }),
        )
        .await;
    assert!(
        rejected.is_err(),
        "segment_list should fail before project_open: {rejected:?}"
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
        segments["segments"].as_array().expect("segments array").is_empty(),
        "expected an empty segment list: {segments}"
    );

    // project_stats should resolve the same session project.
    let stats = server.call_tool("project_stats", json!({})).await;
    assert_eq!(stats["total_segments"].as_u64(), Some(0));

    server.shutdown().await;
}
