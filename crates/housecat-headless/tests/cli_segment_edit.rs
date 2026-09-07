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
    let confirmed_json = parsed(&confirmed);
    let confirm_id = confirmed_json["operation_id"].as_str().unwrap();
    let receipt = applied(&confirmed_json, confirm_id);
    assert_eq!(receipt["segment"]["revision"], 2);
    assert_eq!(receipt["segment"]["status"], "reviewed");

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
