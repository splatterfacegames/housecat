//! End-to-end round trip through the `housecat-headless` binary.
//!
//! This drives the real compiled binary as a subprocess and walks a project up
//! from nothing: create, import, list, translate, confirm, TM lookup, export.
//! It exists so the headless surface cannot rot silently — every subcommand
//! here is one a scripted or agent-driven workflow depends on, and none of
//! them are covered by the unit tests inside `housecat-core`.
//!
//! # The database
//!
//! Every invocation is given `--db` pointing inside a per-run temp directory,
//! and [`assert_used_temp_db`] re-checks, on *every* command, that the path the
//! binary reports on stderr is that temp file. A headless test that wrote to
//! the developer's real database at the platform data directory would be worse
//! than no test at all: it would mutate a translator's career corpus to prove
//! a point. The guard is therefore per-invocation rather than once at startup,
//! so a future subcommand that resolves its own path cannot slip past it.
//!
//! # What is asserted
//!
//! For each step: exit status 0, and stdout parsing as exactly one JSON value.
//! The second half of that matters as much as the first — the binary also
//! speaks JSON-RPC over stdio in MCP mode, so a diagnostic line escaping onto
//! stdout is a protocol break, not cosmetic noise. `serde_json::from_str`
//! rejects trailing content, so a stray line fails the parse and the test.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// The fixture imported by the round trip; see the file for why it is untranslated.
const FIXTURE: &str = include_str!("fixtures/roundtrip.xlf");

const SOURCE_LANG: &str = "en";
const TARGET_LANG: &str = "ja";

/// Source text of the first fixture segment, and the translation we give it.
const FIRST_SOURCE: &str = "Hello World";
const FIRST_TARGET: &str = "こんにちは世界";

// ---------------------------------------------------------------------------
// Temp directory (hand-rolled: `tempfile` is not a dependency of this crate)
// ---------------------------------------------------------------------------

/// A uniquely named directory removed when the test finishes.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before unix epoch")
            .as_nanos();
        let unique = format!(
            "housecat-{}-{}-{}-{}",
            tag,
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path).expect("could not create temp directory");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Best effort. Cleanup failure must not fail an otherwise passing test,
        // and on a panic the directory surviving is a debugging aid.
        let _ = clear_readonly(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Clear read-only bits before deletion.
///
/// `project create` initializes a git repository in the project directory, and
/// git writes some files read-only. Windows refuses to delete those, which
/// would leak the temp tree on every run.
fn clear_readonly(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;
        if meta.is_dir() {
            clear_readonly(&path)?;
        } else {
            let mut perms = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = fs::set_permissions(&path, perms);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Driving the binary
// ---------------------------------------------------------------------------

/// A configured handle on the compiled binary plus the temp database it uses.
struct Cli {
    /// Path cargo built the binary at; never hardcoded.
    exe: PathBuf,
    db: PathBuf,
}

struct Run {
    args: Vec<String>,
    stdout: String,
    stderr: String,
}

impl Cli {
    fn new(db: PathBuf) -> Self {
        let exe = PathBuf::from(env!("CARGO_BIN_EXE_housecat-headless"));
        assert!(
            exe.exists(),
            "cargo did not build the binary at {}",
            exe.display()
        );
        Self { exe, db }
    }

    /// Run one subcommand and return its output, asserting only that it succeeded.
    fn run<I, S>(&self, args: I) -> Run
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let args: Vec<String> = args
            .into_iter()
            .map(|a| a.as_ref().to_string_lossy().into_owned())
            .collect();

        let output = Command::new(&self.exe)
            .arg("--db")
            .arg(&self.db)
            // The binary accepts these as fallbacks when `--db` is absent.
            // `--db` wins, but an inherited value pointing at a real database
            // is not something this test should depend on precedence to survive.
            .env_remove("HOUSECAT_DB")
            .env_remove("HOUSECAT_DATABASE")
            .args(&args)
            .output()
            .unwrap_or_else(|e| panic!("failed to spawn {}: {e}", self.exe.display()));

        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

        assert!(
            output.status.success(),
            "`{}` exited with {:?}\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
            args.join(" "),
            output.status.code(),
        );

        let run = Run {
            args,
            stdout,
            stderr,
        };
        self.assert_used_temp_db(&run);
        run
    }

    /// Run a subcommand and parse its stdout as exactly one JSON value.
    fn json<I, S>(&self, args: I) -> Value
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let run = self.run(args);
        serde_json::from_str(&run.stdout).unwrap_or_else(|e| {
            panic!(
                "`{}` did not print exactly one JSON value to stdout: {e}\n\
                 --- stdout ---\n{}\n--- stderr ---\n{}",
                run.args.join(" "),
                run.stdout,
                run.stderr,
            )
        })
    }

    /// The load-bearing safety check: the binary opened *our* database.
    ///
    /// `initialize_database` announces the resolved path on stderr, so this is
    /// a direct observation of what was opened rather than an inference from
    /// the flag we passed.
    fn assert_used_temp_db(&self, run: &Run) {
        let expected = format!("Database initialized at: {:?}", self.db);
        assert!(
            run.stderr.contains(&expected),
            "`{}` did not report opening the temp database.\nexpected on stderr: {expected}\n\
             --- stderr ---\n{}",
            run.args.join(" "),
            run.stderr,
        );
        assert!(
            !run.stdout.contains("Database initialized at"),
            "`{}` leaked a diagnostic onto stdout; stdout is reserved for JSON.\n\
             --- stdout ---\n{}",
            run.args.join(" "),
            run.stdout,
        );
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing field `{key}` in {value:#}"))
        .as_str()
        .unwrap_or_else(|| panic!("field `{key}` is not a string in {value:#}"))
}

/// The real database the desktop app uses. Nothing here may touch it.
fn real_app_db() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .map(|dirs| dirs.data_dir().join("housecat.db"))
}

// ---------------------------------------------------------------------------
// The round trip
// ---------------------------------------------------------------------------

#[test]
fn cli_drives_a_full_translation_round_trip() {
    let tmp = TempDir::new("cli-roundtrip");
    let db = tmp.path().join("housecat.db");
    let cli = Cli::new(db.clone());

    // If the developer has no real database yet, no step below may create one.
    let real_db = real_app_db();
    let real_db_existed = real_db.as_ref().is_some_and(|p| p.exists());

    // -- 1. Create a project -------------------------------------------------
    let project_dir = tmp.path().join("project");
    let project = cli.json([
        "project",
        "create",
        "CLI Roundtrip",
        SOURCE_LANG,
        TARGET_LANG,
        &project_dir.to_string_lossy(),
    ]);
    let project_id = str_field(&project, "id").to_string();
    assert_eq!(project["name"], "CLI Roundtrip");
    assert_eq!(project["source_lang"], SOURCE_LANG);
    assert_eq!(project["target_lang"], TARGET_LANG);
    assert!(db.exists(), "the temp database was not created at {db:?}");

    // It is now listed. `project list` returning it proves the write committed
    // to the temp file rather than living in one process's memory.
    let projects = cli.json(["project", "list"]);
    let listed = projects.as_array().expect("project list is not an array");
    assert_eq!(listed.len(), 1, "expected exactly our project in a fresh db");
    assert_eq!(str_field(&listed[0], "id"), project_id);

    // -- 2. Import an XLIFF file --------------------------------------------
    // Copied inside the project so the stored relative path is exercised.
    let source_file = project_dir.join("roundtrip.xlf");
    fs::write(&source_file, FIXTURE).expect("could not write the fixture into the project");

    let imported = cli.json([
        "file",
        "import",
        &project_id,
        &source_file.to_string_lossy(),
    ]);
    let file_id = str_field(&imported, "file_id").to_string();
    assert_eq!(imported["filename"], "roundtrip.xlf");
    assert_eq!(imported["segment_count"], 3);
    assert_eq!(imported["source_lang"], SOURCE_LANG);

    let files = cli.json(["project", "files", &project_id]);
    assert_eq!(
        files.as_array().map(Vec::len),
        Some(1),
        "the imported file was not registered on the project: {files:#}"
    );

    // -- 3. List segments ----------------------------------------------------
    let segments = cli.json(["segment", "list", &project_id, "--file-id", &file_id]);
    let segments = segments.as_array().expect("segment list is not an array");
    assert_eq!(segments.len(), 3);
    assert_eq!(segments[0]["source"], FIRST_SOURCE);
    assert_eq!(segments[0]["segment_number"], 0);
    for (i, seg) in segments.iter().enumerate() {
        assert_eq!(seg["target"], "", "segment {i} arrived pre-translated");
        assert_eq!(seg["status"], "draft", "segment {i} did not import as draft");
    }
    let first_id = str_field(&segments[0], "id").to_string();
    let first_revision = segments[0]["revision"]
        .as_i64()
        .expect("segment list omitted its revision token");
    let second_source = segments[1]["source"].as_str().unwrap().to_string();

    // -- 4. Translate a segment ---------------------------------------------
    let updated = cli.json([
        "segment",
        "update-target",
        &first_id,
        FIRST_TARGET,
        "--status",
        "translated",
        "--expected-revision",
        &first_revision.to_string(),
    ]);
    let updated = &updated["outcome"]["applied"]["value"];
    assert_eq!(updated["segment"]["segment_id"], first_id);
    assert_eq!(updated["segment"]["revision"], first_revision + 1);

    let fetched = cli.json(["segment", "get", &first_id]);
    assert_eq!(fetched["target"], FIRST_TARGET);
    assert_eq!(fetched["status"], "translated");

    // -- 5. Confirm it -------------------------------------------------------
    let confirmed = cli.json([
        "segment",
        "confirm",
        &first_id,
        "--expected-revision",
        &(first_revision + 1).to_string(),
    ]);
    // L04-05: `segment confirm` is no longer an ordinary edit. It is
    // `services::confirm`, which moves the status *and* files the translation
    // in the project's writable project TM on one transaction, and prints the
    // confirm receipt rather than an edit outcome. This project has no linked
    // project TM, so the confirm succeeds and says outright that it learned
    // nothing — the old behaviour, now stated instead of assumed.
    assert_eq!(confirmed["segment_id"], first_id);
    assert_eq!(confirmed["revision"], first_revision + 2);
    assert_eq!(confirmed["status"], "reviewed");
    assert_eq!(confirmed["status_changed"], true);
    assert_eq!(confirmed["learned"], false);
    assert_eq!(confirmed["not_learned"], "no_eligible_project_tm");
    assert_eq!(confirmed["tm"], serde_json::Value::Null);

    let fetched = cli.json(["segment", "get", &first_id]);
    assert_eq!(fetched["status"], "reviewed", "confirm did not stick");
    assert_eq!(
        fetched["target"], FIRST_TARGET,
        "confirm must not disturb the translation"
    );

    let stats = cli.json(["segment", "stats", &project_id]);
    assert_eq!(stats["total"], 3);
    assert_eq!(stats["reviewed"], 1);

    // -- 6. TM: store the confirmed translation and match it back ------------
    // The CLI has no "commit segment to TM" step (see the note at the bottom
    // of this file), so the confirmed target is stored explicitly. The text is
    // taken from the segment we just confirmed rather than retyped, so this
    // still exercises the real round trip: what came out of the editor is what
    // goes into the TM and what must come back out.
    let tm = cli.json([
        "tm",
        "create",
        "Roundtrip TM",
        SOURCE_LANG,
        TARGET_LANG,
        "--tm-type",
        "project",
    ]);
    let tm_id = str_field(&tm, "id").to_string();
    assert_eq!(tm["tm_type"], "project");

    let confirmed_source = fetched["source"].as_str().unwrap().to_string();
    let confirmed_target = fetched["target"].as_str().unwrap().to_string();

    // A match against an empty TM first: proves the hit below comes from our
    // write and not from some ambient state.
    let before = cli.json([
        "tm",
        "matches",
        &confirmed_source,
        SOURCE_LANG,
        TARGET_LANG,
        &tm_id,
        &project_id,
    ]);
    assert_eq!(
        before.as_array().map(Vec::len),
        Some(0),
        "a fresh TM returned matches: {before:#}"
    );

    let tu = cli.json([
        "tm",
        "add-tu",
        &tm_id,
        &confirmed_source,
        &confirmed_target,
        SOURCE_LANG,
        TARGET_LANG,
        "--context-next",
        &second_source,
    ]);
    assert_eq!(tu["source"], FIRST_SOURCE);
    assert_eq!(tu["target"], FIRST_TARGET);
    let tu_id = str_field(&tu, "id").to_string();

    let matches = cli.json([
        "tm",
        "matches",
        &confirmed_source,
        SOURCE_LANG,
        TARGET_LANG,
        &tm_id,
        &project_id,
    ]);
    let matches = matches.as_array().expect("tm matches is not an array");
    assert_eq!(matches.len(), 1, "expected exactly our new TU back");
    let hit = &matches[0];
    assert_eq!(str_field(&hit["tu"], "id"), tu_id);
    assert_eq!(hit["tu"]["target"], FIRST_TARGET);
    assert_eq!(hit["match_percentage"], 100, "identical source should score 100%");
    assert_eq!(hit["match_type"], "exact");

    // A near-miss still matches, fuzzily, which is the whole point of a TM.
    let fuzzy = cli.json([
        "tm",
        "matches",
        "Hello World!",
        SOURCE_LANG,
        TARGET_LANG,
        &tm_id,
        &project_id,
        "--threshold",
        "60",
    ]);
    let fuzzy = fuzzy.as_array().expect("tm matches is not an array");
    assert_eq!(fuzzy.len(), 1, "near-identical source found no fuzzy match");
    assert!(
        fuzzy[0]["match_percentage"].as_u64().unwrap() < 100,
        "a changed source scored as an exact match: {:#}",
        fuzzy[0]
    );

    // Concordance finds it by substring too.
    let concordance = cli.json([
        "tm",
        "concordance",
        "Hello",
        SOURCE_LANG,
        TARGET_LANG,
        &tm_id,
    ]);
    assert!(
        !concordance.as_array().expect("concordance is not an array").is_empty(),
        "concordance search missed the TU we just added: {concordance:#}"
    );

    // -- 7. Export -----------------------------------------------------------
    // The native path separator, whatever it is on this platform; `file export`
    // serializes the path it echoes back, so `\` needs no working around.
    let export_path = tmp.path().join("exported.xlf");
    let export_arg = export_path.to_string_lossy().into_owned();
    let exported = cli.json(["file", "export", &file_id, &export_arg, "--format", "xliff"]);
    assert_eq!(str_field(&exported, "exported"), export_arg);
    assert!(
        export_path.exists(),
        "export reported success but wrote nothing to {export_path:?}"
    );

    let written = fs::read_to_string(&export_path).expect("exported file is not readable");
    assert!(
        written.contains(FIRST_TARGET),
        "the confirmed translation did not survive the export:\n{written}"
    );
    assert!(written.contains(FIRST_SOURCE), "the source did not survive the export");
    // Re-importing the export must round trip: the target we typed in step 4
    // is still attached to the same source.
    let reimport_dir = tmp.path().join("reimport");
    fs::create_dir_all(&reimport_dir).unwrap();
    let reimport_project = cli.json([
        "project",
        "create",
        "Reimport Check",
        SOURCE_LANG,
        TARGET_LANG,
        &reimport_dir.to_string_lossy(),
    ]);
    let reimport_id = str_field(&reimport_project, "id").to_string();
    let reimported = cli.json(["file", "import", &reimport_id, &export_arg]);
    assert_eq!(reimported["segment_count"], 3);
    let round_tripped = cli.json(["segment", "list", &reimport_id]);
    let round_tripped = round_tripped.as_array().unwrap();
    assert_eq!(round_tripped[0]["source"], FIRST_SOURCE);
    assert_eq!(
        round_tripped[0]["target"], FIRST_TARGET,
        "the translation was lost in export/import"
    );
    assert_eq!(
        round_tripped[0]["status"], "translated",
        "a re-imported translated segment should not come back as draft"
    );

    // -- 8. Nothing escaped the temp directory -------------------------------
    if let Some(real_db) = real_db {
        if !real_db_existed {
            assert!(
                !real_db.exists(),
                "the test created the real application database at {real_db:?}"
            );
        }
    }
}

/// Errors are reported without corrupting the JSON stream on stdout.
///
/// Callers parse stdout unconditionally; a failure that printed half a result
/// there would be worse than one that printed nothing.
#[test]
fn failures_report_nonzero_and_keep_stdout_clean() {
    let tmp = TempDir::new("cli-errors");
    let db = tmp.path().join("housecat.db");
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_housecat-headless"));

    let missing = "00000000-0000-0000-0000-000000000000";
    for args in [
        vec!["project", "get", "not-a-uuid"],
        vec!["segment", "get", "not-a-uuid"],
        vec!["file", "export", missing, "out.xlf"],
    ] {
        let output = Command::new(&exe)
            .arg("--db")
            .arg(&db)
            .env_remove("HOUSECAT_DB")
            .env_remove("HOUSECAT_DATABASE")
            .args(&args)
            .output()
            .expect("failed to spawn the binary");

        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(
            !output.status.success(),
            "`{}` unexpectedly succeeded",
            args.join(" ")
        );
        assert!(
            stdout.trim().is_empty(),
            "`{}` wrote to stdout while failing:\n{stdout}",
            args.join(" ")
        );
    }
}

/// Regression: `file export` escapes the path it echoes back.
///
/// `cli/file.rs` once built this result with
/// `println!(r#"{{"exported": "{}"}}"#)` rather than serializing, so every `\`
/// in the path landed in the output unescaped and `\U` in `C:\Users\...` is an
/// invalid JSON escape. Any caller that parses stdout — which is the entire
/// contract of this binary — failed on a plain Windows path.
#[test]
fn export_escapes_backslashes_in_its_json_output() {
    let tmp = TempDir::new("cli-export-escape");
    let cli = Cli::new(tmp.path().join("housecat.db"));

    let project_dir = tmp.path().join("project");
    let project = cli.json([
        "project",
        "create",
        "Escaping",
        SOURCE_LANG,
        TARGET_LANG,
        &project_dir.to_string_lossy(),
    ]);
    let project_id = str_field(&project, "id").to_string();

    let source_file = project_dir.join("roundtrip.xlf");
    fs::write(&source_file, FIXTURE).unwrap();
    let imported = cli.json([
        "file",
        "import",
        &project_id,
        &source_file.to_string_lossy(),
    ]);
    let file_id = str_field(&imported, "file_id").to_string();

    // The native path separator, whatever it is on this platform.
    let export_path = tmp.path().join("exported.xlf");
    let exported = cli.json([
        "file",
        "export",
        &file_id,
        &export_path.to_string_lossy(),
        "--format",
        "xliff",
    ]);
    assert_eq!(
        Path::new(str_field(&exported, "exported")),
        export_path,
        "the echoed path did not survive JSON encoding"
    );
}

// ---------------------------------------------------------------------------
// Known gaps, recorded here so they are noticed when they are closed
// ---------------------------------------------------------------------------
//
// * There is no subcommand that commits a confirmed segment into a TM. The
//   desktop flow (confirm -> segment lands in the project TM) has no headless
//   equivalent; `tm add-tu` is the only write path, so step 6 above calls it
//   explicitly. If such a subcommand appears, this test should confirm the
//   segment and then look it up without an intervening `add-tu`.
//
// * MT is deliberately not exercised. Every provider in `mt/` makes a live
//   network call and there is no offline/fake provider to point at, so testing
//   it here would make the suite depend on the network and on credentials.
