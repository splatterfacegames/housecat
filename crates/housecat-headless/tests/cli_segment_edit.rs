//! B1 contract tests for single-segment CLI mutations.
//!
//! These drive the compiled binary against an isolated file database. They
//! assert the JSON/exit-code boundary used by automation, while core tests own
//! the transaction internals.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use uuid::Uuid;

const FIXTURE: &str = include_str!("fixtures/roundtrip.xlf");
const SUPPLIED_OPERATION: &str = "00000000-0000-4000-8000-000000000101";
const DIFFERENT_OPERATION: &str = "00000000-0000-4000-8000-000000000102";
const NOTE_OPERATION: &str = "00000000-0000-4000-8000-000000000103";

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "housecat-cli-edit-{}-{}-{}",
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = clear_readonly(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clear_readonly(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            clear_readonly(&path)?;
        } else {
            let mut permissions = metadata.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            let _ = fs::set_permissions(path, permissions);
        }
    }
    Ok(())
}

struct Run {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

struct Cli {
    executable: PathBuf,
    database: PathBuf,
}

impl Cli {
    fn new(database: PathBuf) -> Self {
        Self {
            executable: PathBuf::from(env!("CARGO_BIN_EXE_housecat-headless")),
            database,
        }
    }

    fn run<I, S>(&self, args: I) -> Run
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let output = Command::new(&self.executable)
            .arg("--db")
            .arg(&self.database)
            .env_remove("HOUSECAT_DB")
            .env_remove("HOUSECAT_DATABASE")
            .args(args)
            .output()
            .expect("spawn headless CLI");
        Run {
            status: output.status,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn success_json<I, S>(&self, args: I) -> Value
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let run = self.run(args);
        assert!(
            run.status.success(),
            "CLI failed\nstdout:\n{}\nstderr:\n{}",
            run.stdout,
            run.stderr,
        );
        serde_json::from_str(&run.stdout)
            .unwrap_or_else(|error| panic!("stdout is not one JSON value: {error}\n{}", run.stdout))
    }
}

struct Fixture {
    _temp: TempDir,
    cli: Cli,
    segment_id: String,
}

fn fixture() -> Fixture {
    let temp = TempDir::new();
    let database = temp.path().join("housecat.db");
    let cli = Cli::new(database);
    let project_path = temp.path().join("project");
    let project = cli.success_json([
        "project",
        "create",
        "CLI edit contract",
        "en",
        "ja",
        project_path.to_str().unwrap(),
    ]);
    let project_id = project["id"].as_str().unwrap().to_string();
    let source = project_path.join("fixture.xlf");
    fs::write(&source, FIXTURE).unwrap();
    cli.success_json(["file", "import", &project_id, source.to_str().unwrap()]);
    let segments = cli.success_json(["segment", "list", &project_id]);
    let first = &segments.as_array().unwrap()[0];
    assert_eq!(
        first["revision"], 0,
        "new segment must expose revision zero"
    );
    Fixture {
        _temp: temp,
        cli,
        segment_id: first["id"].as_str().unwrap().to_string(),
    }
}

fn parsed(run: &Run) -> Value {
    serde_json::from_str(&run.stdout)
        .unwrap_or_else(|error| panic!("stdout is not one JSON value: {error}\n{}", run.stdout))
}

fn applied<'a>(value: &'a Value, operation_id: &str) -> &'a Value {
    assert_eq!(value["operation_id"], operation_id);
    assert_eq!(value["outcome"]["applied"]["operation_id"], operation_id);
    &value["outcome"]["applied"]["value"]
}

#[test]
fn supplied_operation_id_is_idempotent_and_stale_edits_conflict() {
    let fixture = fixture();
    let args = [
        "segment",
        "update-target",
        &fixture.segment_id,
        "Translated once",
        "--status",
        "translated",
        "--expected-revision",
        "0",
        "--operation-id",
        SUPPLIED_OPERATION,
    ];

    let first = fixture.cli.run(args);
    assert!(first.status.success(), "{}", first.stderr);
    let first_json = parsed(&first);
    let receipt = applied(&first_json, SUPPLIED_OPERATION);
    assert_eq!(receipt["changed"], true);
    assert_eq!(receipt["segment"]["revision"], 1);
    assert_eq!(receipt["segment"]["target"], "Translated once");
    assert_eq!(receipt["segment"]["status"], "translated");
    assert_eq!(receipt["segment"]["modified_by"], "cli:local");

    let retry = fixture.cli.run(args);
    assert!(retry.status.success(), "{}", retry.stderr);
    assert_eq!(
        parsed(&retry),
        first_json,
        "same-ID retry changed its receipt"
    );

    let reused = fixture.cli.run([
        "segment",
        "update-target",
        &fixture.segment_id,
        "Different payload",
        "--status",
        "translated",
        "--expected-revision",
        "1",
        "--operation-id",
        SUPPLIED_OPERATION,
    ]);
    assert!(!reused.status.success());
    let reused_json = parsed(&reused);
    assert_eq!(reused_json["operation_id"], SUPPLIED_OPERATION);
    assert_eq!(
        reused_json["outcome"]["rejected"]["code"],
        "operation_id_reused",
    );

    let stale = fixture.cli.run([
        "segment",
        "update-target",
        &fixture.segment_id,
        "Stale overwrite",
        "--status",
        "translated",
        "--expected-revision",
        "0",
        "--operation-id",
        DIFFERENT_OPERATION,
    ]);
    assert!(!stale.status.success());
    let stale_json = parsed(&stale);
    assert_eq!(stale_json["operation_id"], DIFFERENT_OPERATION);
    assert_eq!(
        stale_json["outcome"]["conflict"]["entity_ids"][0],
        fixture.segment_id,
    );

    let stored = fixture
        .cli
        .success_json(["segment", "get", &fixture.segment_id]);
    assert_eq!(stored["target"], "Translated once");
    assert_eq!(stored["revision"], 1);
}

#[test]
fn generated_ids_are_printed_and_all_single_edit_paths_use_revisioned_receipts() {
    let fixture = fixture();

    let target = fixture.cli.run([
        "segment",
        "update-target",
        &fixture.segment_id,
        "Generated operation",
        "--status",
        "translated",
        "--expected-revision",
        "0",
    ]);
    assert!(target.status.success(), "{}", target.stderr);
    let target_json = parsed(&target);
    let generated = target_json["operation_id"].as_str().unwrap();
    Uuid::parse_str(generated).expect("CLI must print its generated retry ID");
    let receipt = applied(&target_json, generated);
    assert_eq!(receipt["segment"]["revision"], 1);

    let confirmed = fixture.cli.run([
        "segment",
        "confirm",
        &fixture.segment_id,
        "--expected-revision",
        "1",
    ]);
    assert!(confirmed.status.success(), "{}", confirmed.stderr);
    // L04-05: `segment confirm` prints a confirm receipt, not an edit
    // outcome — it moves the status and files the translation in the
    // project's writable project TM on one transaction. It still prints the
    // retry identity it generated.
    let confirmed_json = parsed(&confirmed);
    let confirm_id = confirmed_json["operation_id"].as_str().unwrap();
    Uuid::parse_str(confirm_id).expect("CLI must print its generated retry ID");
    assert_eq!(confirmed_json["revision"], 2);
    assert_eq!(confirmed_json["status"], "reviewed");
    assert_eq!(confirmed_json["status_changed"], true);

    let note = fixture.cli.run([
        "segment",
        "note",
        &fixture.segment_id,
        "Check terminology",
        "--note-type",
        "warning",
        "--expected-revision",
        "2",
    ]);
    assert!(note.status.success(), "{}", note.stderr);
    let note_json = parsed(&note);
    let note_id = note_json["operation_id"].as_str().unwrap();
    let receipt = applied(&note_json, note_id);
    assert_eq!(receipt["segment"]["revision"], 3);
    assert_eq!(
        receipt["segment"]["notes"][0]["content"],
        "Check terminology"
    );
    assert_eq!(receipt["segment"]["notes"][0]["note_type"], "warning");
    assert_eq!(receipt["segment"]["notes"][0]["author"], "cli:local");

    let locked = fixture.cli.run([
        "segment",
        "lock",
        &fixture.segment_id,
        "--lock",
        "--expected-revision",
        "3",
    ]);
    assert!(locked.status.success(), "{}", locked.stderr);
    let locked_json = parsed(&locked);
    let lock_id = locked_json["operation_id"].as_str().unwrap();
    let receipt = applied(&locked_json, lock_id);
    assert_eq!(receipt["segment"]["revision"], 4);
    assert_eq!(receipt["segment"]["locked"], true);

    let rejected = fixture.cli.run([
        "segment",
        "update-target",
        &fixture.segment_id,
        "Must not write",
        "--status",
        "translated",
        "--expected-revision",
        "4",
        "--operation-id",
        DIFFERENT_OPERATION,
    ]);
    assert!(!rejected.status.success());
    let rejected_json = parsed(&rejected);
    assert_eq!(rejected_json["operation_id"], DIFFERENT_OPERATION);
    assert_eq!(
        rejected_json["outcome"]["rejected"]["code"],
        "segment_locked",
    );
}

#[test]
fn every_single_edit_requires_the_callers_revision_and_actor_cannot_be_forged() {
    let fixture = fixture();
    let cases = [
        vec!["segment", "update-target", &fixture.segment_id, "target"],
        vec!["segment", "confirm", &fixture.segment_id],
        vec!["segment", "lock", &fixture.segment_id, "--lock"],
        vec!["segment", "note", &fixture.segment_id, "note"],
    ];

    for args in cases {
        let run = fixture.cli.run(args);
        assert!(!run.status.success());
        assert!(run.stdout.trim().is_empty(), "argument error wrote stdout");
        assert!(
            run.stderr.contains("--expected-revision"),
            "missing expected-revision diagnostic: {}",
            run.stderr,
        );
    }

    let forged = fixture.cli.run([
        "segment",
        "update-target",
        &fixture.segment_id,
        "target",
        "--expected-revision",
        "0",
        "--actor",
        "forged-user",
    ]);
    assert!(!forged.status.success());
    assert!(forged.stdout.trim().is_empty());
    assert!(forged.stderr.contains("unexpected argument '--actor'"));
}

#[test]
fn invalid_status_is_an_adapter_error_and_never_defaults_to_draft() {
    let fixture = fixture();
    let invalid = fixture.cli.run([
        "segment",
        "update-target",
        &fixture.segment_id,
        "must not persist",
        "--status",
        "tranlsated",
        "--expected-revision",
        "0",
        "--operation-id",
        SUPPLIED_OPERATION,
    ]);

    assert!(!invalid.status.success());
    assert!(
        invalid.stdout.trim().is_empty(),
        "parse-invalid input must use the existing clean-stdout error contract",
    );
    assert!(invalid
        .stderr
        .contains("invalid segment status \"tranlsated\""));

    let stored = fixture
        .cli
        .success_json(["segment", "get", &fixture.segment_id]);
    assert_eq!(stored["target"], "");
    assert_eq!(stored["status"], "draft");
    assert_eq!(stored["revision"], 0);
}

#[test]
fn note_retry_reuses_append_intent_even_after_a_later_note() {
    let fixture = fixture();
    let original_args = [
        "segment",
        "note",
        &fixture.segment_id,
        "First note",
        "--note-type",
        "comment",
        "--expected-revision",
        "0",
        "--operation-id",
        NOTE_OPERATION,
    ];

    let original = fixture.cli.run(original_args);
    assert!(original.status.success(), "{}", original.stderr);
    let original_json = parsed(&original);
    let original_receipt = applied(&original_json, NOTE_OPERATION);
    assert_eq!(original_receipt["segment"]["revision"], 1);
    assert_eq!(
        original_receipt["segment"]["notes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let later = fixture.cli.run([
        "segment",
        "note",
        &fixture.segment_id,
        "Later note",
        "--note-type",
        "warning",
        "--expected-revision",
        "1",
        "--operation-id",
        DIFFERENT_OPERATION,
    ]);
    assert!(later.status.success(), "{}", later.stderr);

    let retry = fixture.cli.run(original_args);
    assert!(retry.status.success(), "{}", retry.stderr);
    assert_eq!(
        parsed(&retry),
        original_json,
        "same note intent and operation ID must return its stored receipt",
    );

    let stored = fixture
        .cli
        .success_json(["segment", "get", &fixture.segment_id]);
    assert_eq!(stored["revision"], 2);
    let notes = stored["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 2, "retry appended the original note twice");
    assert_eq!(notes[0]["content"], "First note");
    assert_eq!(notes[1]["content"], "Later note");
}

// ---------------------------------------------------------------------------
// V2: explicit target presence through the binary
// ---------------------------------------------------------------------------
//
// The stdout/exit convention is V1's (`apply_cli_edit` in cli/segment.rs):
// the `{operation_id, outcome}` envelope is always printed to stdout; exit 0
// only when the outcome is `applied`; a conflict or rejection is printed as
// an outcome and exits nonzero via `anyhow::bail!`; argument/decode failures
// print nothing to stdout and diagnose on stderr.

const V2_OPERATION: &str = "00000000-0000-4000-8000-000000000201";
const V2_UNSET_OPERATION: &str = "00000000-0000-4000-8000-000000000202";
const V2_STALE_OPERATION: &str = "00000000-0000-4000-8000-000000000203";
const V2_BATCH_OPERATION: &str = "00000000-0000-4000-8000-000000000204";
const V2_GRID_OPERATION: &str = "00000000-0000-4000-8000-000000000205";
const V2_UNDO_OPERATION: &str = "00000000-0000-4000-8000-000000000206";
const V2_STALE_BATCH_OPERATION: &str = "00000000-0000-4000-8000-000000000207";

/// Three units with one normalized source so grid and direct propagation
/// have a donor and two recipients.
const REPEATED_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="ja" datatype="plaintext" original="repeated.txt">
    <body>
      <trans-unit id="a"><source>Repeated line</source></trans-unit>
      <trans-unit id="b"><source>Repeated line</source></trans-unit>
      <trans-unit id="c"><source>Repeated line</source></trans-unit>
    </body>
  </file>
</xliff>
"#;

fn assert_no_json_on_stderr(run: &Run) {
    for line in run.stderr.lines() {
        assert!(
            serde_json::from_str::<Value>(line.trim()).is_err(),
            "stderr carried JSON, which belongs on stdout: {line}"
        );
    }
}

#[test]
fn edit_v2_set_empty_is_present_empty_and_retry_is_byte_identical() {
    let fixture = fixture();
    let args = [
        "segment",
        "edit-v2",
        &fixture.segment_id,
        "--set",
        "",
        "--expected-revision",
        "0",
        "--operation-id",
        V2_OPERATION,
    ];

    let first = fixture.cli.run(args);
    assert_eq!(first.status.code(), Some(0), "{}", first.stderr);
    let first_json = parsed(&first);
    let receipt = applied(&first_json, V2_OPERATION);
    assert_eq!(receipt["changed"], true);
    assert_eq!(receipt["segment"]["revision"], 1);
    assert_eq!(receipt["segment"]["target"], "");
    assert_eq!(receipt["segment"]["target_present"], true);
    assert_eq!(receipt["segment"]["modified_by"], "cli:local");
    assert_no_json_on_stderr(&first);

    let retry = fixture.cli.run(args);
    assert_eq!(retry.status.code(), Some(0), "{}", retry.stderr);
    assert_eq!(retry.stdout, first.stdout, "same-ID retry changed its bytes");

    let stale = fixture.cli.run([
        "segment",
        "edit-v2",
        &fixture.segment_id,
        "--set",
        "Stale overwrite",
        "--expected-revision",
        "0",
        "--operation-id",
        V2_STALE_OPERATION,
    ]);
    assert_eq!(stale.status.code(), Some(1));
    let stale_json = parsed(&stale);
    assert_eq!(stale_json["operation_id"], V2_STALE_OPERATION);
    assert_eq!(
        stale_json["outcome"]["conflict"]["entity_ids"][0],
        fixture.segment_id
    );
    assert_no_json_on_stderr(&stale);

    let unset = fixture.cli.run([
        "segment",
        "edit-v2",
        &fixture.segment_id,
        "--unset",
        "--expected-revision",
        "1",
        "--operation-id",
        V2_UNSET_OPERATION,
    ]);
    assert_eq!(unset.status.code(), Some(0), "{}", unset.stderr);
    let unset_json = parsed(&unset);
    let receipt = applied(&unset_json, V2_UNSET_OPERATION);
    assert_eq!(receipt["segment"]["revision"], 2);
    assert_eq!(receipt["segment"]["target"], "");
    assert_eq!(receipt["segment"]["target_present"], false);

    let stored = fixture
        .cli
        .success_json(["segment", "get", &fixture.segment_id]);
    assert_eq!(stored["revision"], 2);
    assert_eq!(stored["target_present"], false);
}

#[test]
fn edit_v2_requires_revision_and_explicit_presence_and_cannot_forge_actor() {
    let fixture = fixture();

    let missing_revision = fixture
        .cli
        .run(["segment", "edit-v2", &fixture.segment_id, "--set", "x"]);
    assert_eq!(missing_revision.status.code(), Some(2));
    assert!(missing_revision.stdout.trim().is_empty());
    assert!(missing_revision.stderr.contains("--expected-revision"));

    let no_presence = fixture.cli.run([
        "segment",
        "edit-v2",
        &fixture.segment_id,
        "--expected-revision",
        "0",
    ]);
    assert_eq!(no_presence.status.code(), Some(2), "presence must be explicit");
    assert!(no_presence.stdout.trim().is_empty());
    assert!(
        no_presence.stderr.contains("--set") && no_presence.stderr.contains("--unset"),
        "{}",
        no_presence.stderr
    );

    let both = fixture.cli.run([
        "segment",
        "edit-v2",
        &fixture.segment_id,
        "--set",
        "x",
        "--unset",
        "--expected-revision",
        "0",
    ]);
    assert_eq!(both.status.code(), Some(2));
    assert!(both.stdout.trim().is_empty());

    let forged = fixture.cli.run([
        "segment",
        "edit-v2",
        &fixture.segment_id,
        "--set",
        "x",
        "--expected-revision",
        "0",
        "--actor",
        "forged-user",
    ]);
    assert_eq!(forged.status.code(), Some(2));
    assert!(forged.stdout.trim().is_empty());
    assert!(forged.stderr.contains("unexpected argument '--actor'"));

    let stored = fixture
        .cli
        .success_json(["segment", "get", &fixture.segment_id]);
    assert_eq!(stored["revision"], 0);
    assert_eq!(stored["target_present"], false);
}

#[test]
fn batch_grid_undo_and_resume_v2_run_through_the_binary() {
    let temp = TempDir::new();
    let cli = Cli::new(temp.path().join("housecat.db"));
    let project_path = temp.path().join("project");
    let project = cli.success_json([
        "project",
        "create",
        "CLI v2 batch contract",
        "en",
        "ja",
        project_path.to_str().unwrap(),
    ]);
    let project_id = project["id"].as_str().unwrap().to_string();
    let source = project_path.join("repeated.xlf");
    fs::write(&source, REPEATED_FIXTURE).unwrap();
    cli.success_json(["file", "import", &project_id, source.to_str().unwrap()]);
    let segments = cli.success_json(["segment", "list", &project_id]);
    let segments = segments.as_array().unwrap();
    assert_eq!(segments.len(), 3);
    let id = |i: usize| segments[i]["id"].as_str().unwrap().to_string();
    let file_id = segments[0]["file_id"].as_str().unwrap().to_string();

    let donor = cli.run([
        "segment",
        "edit-v2",
        &id(0),
        "--set",
        "Shared translation",
        "--status",
        "translated",
        "--expected-revision",
        "0",
    ]);
    assert_eq!(donor.status.code(), Some(0), "{}", donor.stderr);

    // -- batch-v2 (direct propagation) ------------------------------------
    let batch_request = temp.path().join("batch.json");
    fs::write(
        &batch_request,
        serde_json::to_string(&serde_json::json!({
            "operation_id": V2_BATCH_OPERATION,
            "project_id": project_id,
            "intent": {
                "kind": "propagation",
                "source_segment_id": id(0),
                "source_expected_revision": 1,
                "scope_file_id": null
            },
            "changes": [{
                "segment_id": id(1),
                "expected_revision": 0,
                "patch": {"target": {"set": "Shared translation"}, "status": {"set": "draft"}}
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let batch_args = [
        "segment",
        "batch-v2",
        "--request",
        batch_request.to_str().unwrap(),
    ];
    let batch = cli.run(batch_args);
    assert_eq!(batch.status.code(), Some(0), "{}", batch.stderr);
    let batch_json = parsed(&batch);
    let receipt = applied(&batch_json, V2_BATCH_OPERATION);
    assert_eq!(receipt["changes"][0]["segment_id"], id(1));
    assert_eq!(receipt["changes"][0]["before"]["target_present"], false);
    assert_eq!(receipt["changes"][0]["after"]["target_present"], true);
    assert_eq!(receipt["changes"][0]["after"]["target"], "Shared translation");
    assert_eq!(receipt["changes"][0]["after"]["modified_by"], "cli:local");
    assert_no_json_on_stderr(&batch);
    let replay = cli.run(batch_args);
    assert_eq!(replay.status.code(), Some(0));
    assert_eq!(replay.stdout, batch.stdout);

    // A forged actor inside the request file is a decode rejection.
    let forged_request = temp.path().join("forged.json");
    let mut forged: Value = serde_json::from_str(&fs::read_to_string(&batch_request).unwrap()).unwrap();
    forged["actor_id"] = serde_json::json!("cli:forged");
    fs::write(&forged_request, serde_json::to_string(&forged).unwrap()).unwrap();
    let forged = cli.run([
        "segment",
        "batch-v2",
        "--request",
        forged_request.to_str().unwrap(),
    ]);
    assert_eq!(forged.status.code(), Some(1));
    assert!(forged.stdout.trim().is_empty(), "decode failure wrote stdout");
    assert!(forged.stderr.contains("actor_id"), "{}", forged.stderr);

    // A stale batch is an outcome on stdout with a nonzero exit.
    let stale_request = temp.path().join("stale.json");
    let mut stale: Value = serde_json::from_str(&fs::read_to_string(&batch_request).unwrap()).unwrap();
    stale["operation_id"] = serde_json::json!(V2_STALE_BATCH_OPERATION);
    fs::write(&stale_request, serde_json::to_string(&stale).unwrap()).unwrap();
    let stale = cli.run([
        "segment",
        "batch-v2",
        "--request",
        stale_request.to_str().unwrap(),
    ]);
    assert_eq!(stale.status.code(), Some(1));
    let stale_json = parsed(&stale);
    assert_eq!(stale_json["operation_id"], V2_STALE_BATCH_OPERATION);
    assert_eq!(stale_json["outcome"]["conflict"]["entity_ids"][0], id(1));
    assert_no_json_on_stderr(&stale);

    // -- grid-v2 ---------------------------------------------------------
    let grid_request = temp.path().join("grid.json");
    fs::write(
        &grid_request,
        serde_json::to_string(&serde_json::json!({
            "operation_id": V2_GRID_OPERATION,
            "project_id": project_id,
            "scope_file_id": null,
            "groups": [{
                "donor_file_id": file_id,
                "donor_segment_id": id(0),
                "donor_expected_revision": 1,
                "donor_expected_source": "Repeated line",
                "targets": [{"file_id": file_id, "segment_id": id(2), "expected_revision": 0}]
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let grid = cli.run([
        "segment",
        "grid-v2",
        "--request",
        grid_request.to_str().unwrap(),
    ]);
    assert_eq!(grid.status.code(), Some(0), "{}", grid.stderr);
    let grid_json = parsed(&grid);
    let receipt = applied(&grid_json, V2_GRID_OPERATION);
    assert_eq!(receipt["changes"][0]["segment_id"], id(2));
    assert_eq!(receipt["changes"][0]["before"]["target_present"], false);
    assert_eq!(receipt["changes"][0]["after"]["target_present"], true);
    assert_eq!(receipt["changes"][0]["after"]["modified_by"], "cli:local");

    // -- resume-v2 -------------------------------------------------------
    let resumed = cli.run(["segment", "resume-v2", &project_id, V2_GRID_OPERATION]);
    assert_eq!(resumed.status.code(), Some(0), "{}", resumed.stderr);
    let resumed_json = parsed(&resumed);
    assert_eq!(resumed_json["operation_id"], V2_GRID_OPERATION);
    assert_eq!(resumed_json["outcome"]["schema"], "v2");
    assert_eq!(resumed_json["outcome"]["outcome"], grid_json["outcome"]);

    // -- undo-v2 ---------------------------------------------------------
    let undone = cli.run([
        "segment",
        "undo-v2",
        &project_id,
        V2_GRID_OPERATION,
        "--operation-id",
        V2_UNDO_OPERATION,
    ]);
    assert_eq!(undone.status.code(), Some(0), "{}", undone.stderr);
    let undone_json = parsed(&undone);
    let receipt = applied(&undone_json, V2_UNDO_OPERATION);
    assert_eq!(receipt["changes"][0]["segment_id"], id(2));
    assert_eq!(receipt["changes"][0]["before"]["target_present"], true);
    assert_eq!(receipt["changes"][0]["after"]["target_present"], false);
    assert_eq!(receipt["changes"][0]["after"]["target"], "");
    assert_eq!(receipt["changes"][0]["after"]["modified_by"], "cli:local");

    let stored = cli.success_json(["segment", "get", &id(2)]);
    assert_eq!(stored["target_present"], false);
    assert_eq!(stored["target"], "");

    // Missing revision/identity arguments are argument errors, not writes.
    let bad_undo = cli.run(["segment", "undo-v2", &project_id]);
    assert_eq!(bad_undo.status.code(), Some(2));
    assert!(bad_undo.stdout.trim().is_empty());
    let forged_undo = cli.run([
        "segment",
        "undo-v2",
        &project_id,
        V2_GRID_OPERATION,
        "--actor",
        "forged",
    ]);
    assert_eq!(forged_undo.status.code(), Some(2));
    assert!(forged_undo.stderr.contains("unexpected argument '--actor'"));
}
