//! End-to-end run of the `voice` subcommand through the compiled binary.
//!
//! Walks the whole voice workflow the way a script or an agent would: create a
//! project, import a game script that carries speaker tags, resolve those tags
//! to a character through an alias, import three character cards as three
//! narrative phases, mark two phase boundaries, and confirm both that the
//! phases landed on exactly the right segments and that a translation unit from
//! the wrong phase is demoted rather than served as a 100% match.
//!
//! # The database
//!
//! Every invocation is given `--db` pointing inside a per-run temp directory,
//! and [`Cli::assert_used_temp_db`] re-checks on *every* command that the path
//! the binary reports on stderr is that temp file. The real database at the
//! platform data directory is a translator's career corpus; a test that wrote
//! to it would be worse than no test at all.
//!
//! # What is asserted
//!
//! Exit status 0 and stdout parsing as exactly one JSON value, for every step —
//! the binary also speaks JSON-RPC over stdio in MCP mode, so a diagnostic line
//! escaping onto stdout is a protocol break rather than cosmetic noise. On top
//! of that: the exact restamped range each boundary reports, the exact phase on
//! every one of the twelve segments, and the exact match types of a
//! voice-scoped TM lookup.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

const SOURCE_LANG: &str = "en";
const TARGET_LANG: &str = "ja";

/// The script that gets imported: `Speaker: line`, the colon convention the
/// generic script parser handles.
///
/// Two of the twelve lines are Kaoru's and are deliberately never attributed.
/// They are the control: a boundary marked for Miyako must not touch them, and
/// an unattributed line must never acquire a phase.
const SCRIPT: [(&str, &str); 12] = [
    ("Miyako", "I'm fine, really."),
    ("Miyako", "Nothing happened."),
    ("Kaoru", "You've been quiet all week."),
    ("Miyako", "Don't worry about it."),
    ("Miyako", "You came back."),
    ("Miyako", "I waited for you."),
    ("Miyako", "Stay a little longer."),
    ("Miyako", "I mean it."),
    ("Miyako", "You're not leaving."),
    ("Kaoru", "She hasn't been herself."),
    ("Miyako", "Say it again."),
    ("Miyako", "You belong to me."),
];

/// Ordinal of the segment the second boundary anchors to, and the line whose
/// text the TM lookup is run against.
const PHASE3_ANCHOR: usize = 8;
/// Ordinal of the segment the first boundary anchors to.
const PHASE2_ANCHOR: usize = 4;
/// Ordinals spoken by someone other than Miyako.
const OTHER_SPEAKER_AT: [usize; 2] = [2, 9];

/// A minimal but real SillyTavern V2 card. One per phase.
fn card_json(name: &str, version: &str, description: &str) -> String {
    serde_json::to_string_pretty(&serde_json::json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "data": {
            "name": name,
            "description": description,
            "personality": description,
            "first_mes": "...",
            "character_version": version,
            "tags": ["visual-novel"],
        }
    }))
    .expect("card fixture is not serializable")
}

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

/// Clear read-only bits before deletion: `project create` initializes a git
/// repository, git writes some files read-only, and Windows refuses to delete
/// those.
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

    fn command<I, S>(&self, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = Command::new(&self.exe);
        command
            .arg("--db")
            .arg(&self.db)
            // The binary accepts these as fallbacks when `--db` is absent.
            // `--db` wins, but an inherited value pointing at a real database is
            // not something this test should depend on precedence to survive.
            .env_remove("HOUSECAT_DB")
            .env_remove("HOUSECAT_DATABASE")
            .args(args);
        command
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

        let output = self
            .command(&args)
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

    /// Whether `tm matches` has grown the voice-scoping flag yet.
    ///
    /// Voice-aware lookup through the CLI is a concurrent step in this
    /// milestone. Until it lands, [`assert_cross_phase_exact_is_demoted`] makes
    /// the same assertion in-process against this same temp database, so the
    /// gate is enforced either way and upgrades to the real command as soon as
    /// the flag exists.
    fn tm_matches_supports_segment_id(&self) -> bool {
        let output = Command::new(&self.exe)
            .args(["tm", "matches", "--help"])
            .output()
            .expect("failed to spawn the binary");
        String::from_utf8_lossy(&output.stdout).contains("--segment-id")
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

fn u64_field(value: &Value, key: &str) -> u64 {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing field `{key}` in {value:#}"))
        .as_u64()
        .unwrap_or_else(|| panic!("field `{key}` is not a number in {value:#}"))
}

fn array(value: &Value, what: &str) -> Vec<Value> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("{what} is not an array: {value:#}"))
        .clone()
}

/// The real database the desktop app uses. Nothing here may touch it.
fn real_app_db() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "housecat", "HouseCat")
        .map(|dirs| dirs.data_dir().join("housecat.db"))
}

// ---------------------------------------------------------------------------
// The voice round trip
// ---------------------------------------------------------------------------

#[test]
fn voice_cli_drives_speakers_phases_and_boundaries_end_to_end() {
    let tmp = TempDir::new("cli-voice");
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
        "Voice Roundtrip",
        SOURCE_LANG,
        TARGET_LANG,
        &project_dir.to_string_lossy(),
    ]);
    let project_id = str_field(&project, "id").to_string();

    // -- 2. Import a script that carries speaker tags ------------------------
    let script: String = SCRIPT
        .iter()
        .map(|(speaker, line)| format!("{speaker}: {line}\n"))
        .collect();
    let script_path = project_dir.join("act1.txt");
    fs::write(&script_path, &script).expect("could not write the script into the project");

    let imported = cli.json([
        "file",
        "import",
        &project_id,
        &script_path.to_string_lossy(),
    ]);
    let file_id = str_field(&imported, "file_id").to_string();
    assert_eq!(imported["segment_count"], SCRIPT.len());

    // The parser kept the raw tag as evidence and stripped it from the source.
    let segments = array(
        &cli.json(["segment", "list", &project_id, "--file-id", &file_id]),
        "segment list",
    );
    assert_eq!(segments.len(), SCRIPT.len());
    for (idx, (speaker, line)) in SCRIPT.iter().enumerate() {
        assert_eq!(segments[idx]["source"], *line, "segment {idx} source");
        assert_eq!(
            segments[idx]["speaker_raw"], *speaker,
            "segment {idx} lost its raw speaker tag"
        );
        assert!(
            segments[idx]["speaker_id"].is_null(),
            "segment {idx} was attributed to a character nobody created"
        );
    }
    let segment_ids: Vec<String> = segments
        .iter()
        .map(|s| str_field(s, "id").to_string())
        .collect();

    // -- 3. The work queue ---------------------------------------------------
    // Tags resolve to nothing yet, and nothing was invented from them.
    let unattributed = array(
        &cli.json(["voice", "unattributed", &project_id]),
        "unattributed",
    );
    let counts: Vec<(String, u64)> = unattributed
        .iter()
        .map(|t| (str_field(t, "speaker_raw").to_string(), u64_field(t, "count")))
        .collect();
    assert!(counts.contains(&("Miyako".to_string(), 10)), "{counts:?}");
    assert!(counts.contains(&("Kaoru".to_string(), 2)), "{counts:?}");
    assert!(
        array(&cli.json(["voice", "list-characters"]), "characters").is_empty(),
        "a character was created from a speaker tag"
    );

    // -- 4. Create the character and bind the tag to it ----------------------
    let miyako = cli.json([
        "voice",
        "create-character",
        "miyako",
        "Miyako",
        "--series",
        "Tokimeki",
        "--project-id",
        &project_id,
    ]);
    let miyako_id = str_field(&miyako, "id").to_string();
    assert_eq!(miyako["key"], "miyako");
    assert_eq!(miyako["series"], "Tokimeki");

    let aliased = cli.json([
        "voice",
        "alias",
        &miyako_id,
        "Miyako",
        "--project-id",
        &project_id,
        "--resolve",
    ]);
    assert_eq!(aliased["alias"]["alias"], "Miyako");
    assert_eq!(aliased["resolved"]["segments_resolved"], 10);
    assert_eq!(aliased["resolved"]["tags_resolved"], 1);
    let still_open = array(&aliased["resolved"]["unresolved"], "unresolved");
    assert_eq!(still_open.len(), 1, "only Kaoru should still be open");
    assert_eq!(still_open[0]["speaker_raw"], "Kaoru");

    // -- 5. Three cards become three phases ----------------------------------
    let phase_specs = [
        ("p1-shy", "Act 1", "Reserved, watchful, apologetic."),
        ("p2-warm", "Act 2", "Open, teasing, warm."),
        ("p3-yandere", "Act 3", "Possessive, flat, unblinking."),
    ];
    for (index, (key, name, description)) in phase_specs.iter().enumerate() {
        let card_path = tmp.path().join(format!("{key}.json"));
        fs::write(&card_path, card_json("Miyako", name, description))
            .expect("could not write the card fixture");

        let mut args = vec![
            "voice".to_string(),
            "import-card".to_string(),
            card_path.to_string_lossy().into_owned(),
            "--character-key".to_string(),
            "miyako".to_string(),
            "--phase-key".to_string(),
            (*key).to_string(),
            "--phase-name".to_string(),
            (*name).to_string(),
        ];
        // Only the first card links the character into the project, so the
        // project-level default phase stays Act 1 rather than following the
        // most recently imported card.
        if index == 0 {
            args.push("--project-id".to_string());
            args.push(project_id.clone());
        }

        let card = cli.json(&args);
        assert_eq!(card["phase"]["key"], *key);
        assert_eq!(card["phase"]["name"], *name);
        assert_eq!(card["character"]["id"], miyako_id, "card {key} forked the character");
        assert_eq!(
            card["created_character"], false,
            "card {key} created a second character instead of another phase"
        );
    }

    let phases = array(&cli.json(["voice", "list-phases", &miyako_id]), "phases");
    assert_eq!(phases.len(), 3);
    let phase_id: Vec<String> = phases.iter().map(|p| str_field(p, "id").to_string()).collect();
    for (i, (key, _, _)) in phase_specs.iter().enumerate() {
        assert_eq!(phases[i]["key"], *key, "phases came back out of narrative order");
        assert_eq!(phases[i]["phase_index"], i);
    }
    // The first imported card became the default, so an uncovered segment has a
    // voice rather than a NULL one.
    assert_eq!(
        cli.json(["voice", "list-characters", "--project-id", &project_id])[0]["default_phase_id"],
        Value::String(phase_id[0].clone())
    );

    // -- 6. Materialize: every attributed line takes the default phase -------
    let pass = cli.json(["voice", "rematerialize", &project_id]);
    assert_eq!(pass["files"], 1);
    assert_eq!(pass["segments_examined"], SCRIPT.len());
    assert_eq!(pass["segments_restamped"], 10, "the default phase did not apply");
    assert_eq!(array(&pass["boundaries_needing_reanchor"], "reanchor").len(), 0);

    // -- 7. Two boundaries, each reporting its exact blast radius ------------
    let last_idx = (SCRIPT.len() - 1) as u64;

    let first = cli.json([
        "voice",
        "mark-boundary",
        &project_id,
        &file_id,
        &miyako_id,
        &phase_id[1],
        &segment_ids[PHASE2_ANCHOR],
        "--note",
        "She comes back changed at the top of act 2.",
    ]);
    assert_eq!(first["from_idx"], PHASE2_ANCHOR as u64);
    assert_eq!(
        first["to_idx"], last_idx,
        "with no later boundary the first one must run to the end of the file"
    );
    // Miyako's lines in [4, 11]: 4,5,6,7,8,10,11. Kaoru's 9 is not hers.
    assert_eq!(first["segments_in_range"], 7);
    assert_eq!(first["segments_restamped"], 7);
    assert_eq!(first["anchor"]["status"], "anchored");
    assert_eq!(first["anchor"]["drifted"], false);

    let second = cli.json([
        "voice",
        "mark-boundary",
        &project_id,
        &file_id,
        &miyako_id,
        &phase_id[2],
        &segment_ids[PHASE3_ANCHOR],
        "--note",
        "The reveal. Everything after this is the third phase.",
        "--decided-by",
        "agent",
    ]);
    assert_eq!(second["from_idx"], PHASE3_ANCHOR as u64);
    assert_eq!(second["to_idx"], last_idx);
    // Miyako's lines in [8, 11]: 8, 10, 11.
    assert_eq!(second["segments_in_range"], 3);
    assert_eq!(second["segments_restamped"], 3);
    let second_boundary_id = str_field(&second, "boundary_id").to_string();

    // Re-marking the same point is observably idempotent.
    let again = cli.json([
        "voice",
        "mark-boundary",
        &project_id,
        &file_id,
        &miyako_id,
        &phase_id[2],
        &segment_ids[PHASE3_ANCHOR],
        "--note",
        "The reveal. Everything after this is the third phase.",
        "--decided-by",
        "agent",
    ]);
    assert_eq!(str_field(&again, "boundary_id"), second_boundary_id);
    assert_eq!(again["segments_restamped"], 0, "re-marking restamped segments");
    assert_eq!(again["segments_changed_in_file"], 0);

    // -- 8. `segment list` reflects the phase assignments --------------------
    let phase_of = |ordinal: usize| -> Value {
        if OTHER_SPEAKER_AT.contains(&ordinal) {
            Value::Null
        } else if ordinal >= PHASE3_ANCHOR {
            Value::String(phase_id[2].clone())
        } else if ordinal >= PHASE2_ANCHOR {
            Value::String(phase_id[1].clone())
        } else {
            Value::String(phase_id[0].clone())
        }
    };

    let segments = array(
        &cli.json(["segment", "list", &project_id, "--file-id", &file_id]),
        "segment list",
    );
    for (idx, _) in SCRIPT.iter().enumerate() {
        assert_eq!(segments[idx]["phase_id"], phase_of(idx), "segment {idx} phase");

        if OTHER_SPEAKER_AT.contains(&idx) {
            assert!(
                segments[idx]["speaker_id"].is_null(),
                "segment {idx} belongs to nobody and must stay that way"
            );
            assert!(
                segments[idx]["phase_source"].is_null(),
                "an unattributed segment acquired a phase"
            );
        } else {
            assert_eq!(segments[idx]["speaker_id"], miyako_id);
            assert_eq!(segments[idx]["speaker_source"], "alias");
            let expected_source = if idx >= PHASE2_ANCHOR { "boundary" } else { "default" };
            assert_eq!(
                segments[idx]["phase_source"], expected_source,
                "segment {idx} phase provenance"
            );
        }
        // The evidence survives every resolution and restamp.
        assert_eq!(segments[idx]["speaker_raw"], SCRIPT[idx].0);
    }

    // -- 9. Boundaries list with healthy anchors and their audit trail -------
    let listed = array(
        &cli.json(["voice", "list-boundaries", &project_id]),
        "list-boundaries",
    );
    assert_eq!(listed.len(), 2);
    for entry in &listed {
        assert_eq!(entry["anchor"]["status"], "anchored");
        assert!(
            !entry["boundary"]["note"].is_null(),
            "a boundary lost the note that justifies it"
        );
    }
    let agent_marked = listed
        .iter()
        .find(|b| str_field(&b["boundary"], "id") == second_boundary_id)
        .expect("the second boundary is missing from the listing");
    assert_eq!(agent_marked["boundary"]["decided_by"], "agent");

    let by_file = array(
        &cli.json(["voice", "list-boundaries", &project_id, "--file-id", &file_id]),
        "list-boundaries --file-id",
    );
    assert_eq!(by_file.len(), 2);

    // -- 10. A cross-phase exact is demoted, not served ----------------------
    let voice_settings = cli.json(["voice", "settings", &project_id, "--enabled", "true"]);
    assert_eq!(voice_settings["enabled"], true);
    assert_eq!(voice_settings["out_of_scope_penalty"], 15);

    let tm = cli.json([
        "tm",
        "create",
        "Voice TM",
        SOURCE_LANG,
        TARGET_LANG,
        "--tm-type",
        "project",
    ]);
    let tm_id = str_field(&tm, "id").to_string();

    // The same source, translated once in the third phase and once in the
    // first. Only one of them is in voice for a phase-3 line.
    let probe_source = SCRIPT[PHASE3_ANCHOR].1;
    let in_voice = cli.json([
        "tm",
        "add-tu",
        &tm_id,
        probe_source,
        "行かせない。",
        SOURCE_LANG,
        TARGET_LANG,
        "--voice-character-key",
        "miyako",
        "--voice-phase-key",
        "p3-yandere",
    ]);
    let in_voice_id = str_field(&in_voice, "id").to_string();

    let out_of_voice = cli.json([
        "tm",
        "add-tu",
        &tm_id,
        probe_source,
        "行かないでください……",
        SOURCE_LANG,
        TARGET_LANG,
        "--voice-character-key",
        "miyako",
        "--voice-phase-key",
        "p1-shy",
    ]);
    let out_of_voice_id = str_field(&out_of_voice, "id").to_string();

    // A lookup that names no segment is a pre-Milestone-B caller: both units
    // still come back as plain 100% matches.
    let unscoped = array(
        &cli.json([
            "tm",
            "matches",
            probe_source,
            SOURCE_LANG,
            TARGET_LANG,
            &tm_id,
            &project_id,
        ]),
        "tm matches",
    );
    assert_eq!(unscoped.len(), 2);
    for hit in &unscoped {
        assert_eq!(hit["match_type"], "exact", "an unscoped lookup was demoted");
        assert_eq!(hit["match_percentage"], 100);
    }

    // The same lookup, this time as the phase-3 segment.
    let scoped = voice_aware_matches(
        &cli,
        &db,
        probe_source,
        &tm_id,
        &project_id,
        &segment_ids[PHASE3_ANCHOR],
    );
    assert_eq!(scoped.len(), 2, "the out-of-voice unit was dropped, not demoted");

    let find = |tu_id: &str| -> Value {
        scoped
            .iter()
            .find(|m| str_field(&m["tu"], "id") == tu_id)
            .unwrap_or_else(|| panic!("translation unit {tu_id} missing from {scoped:#?}"))
            .clone()
    };

    let kept = find(&in_voice_id);
    assert_eq!(kept["match_type"], "exact");
    assert_eq!(kept["match_percentage"], 100);

    let demoted = find(&out_of_voice_id);
    assert_eq!(
        demoted["match_type"], "exact_out_of_voice",
        "a phase-1 translation was offered as a 100% match to a phase-3 line"
    );
    assert_eq!(demoted["match_percentage"], 85, "100 minus the out-of-scope penalty");
    assert_eq!(demoted["original_percentage"], 100, "the words did still match");

    // Sort order puts the in-voice match first, where it will be taken.
    assert_eq!(str_field(&scoped[0]["tu"], "id"), in_voice_id);

    // -- 11. Manual attribution, and clearing a boundary ---------------------
    let kaoru = cli.json(["voice", "create-character", "kaoru", "Kaoru"]);
    let kaoru_id = str_field(&kaoru, "id").to_string();

    let hand_set = cli.json([
        "voice",
        "set-speaker",
        &segment_ids[OTHER_SPEAKER_AT[0]],
        &kaoru_id,
    ]);
    assert_eq!(hand_set["speaker_id"], kaoru_id);
    assert_eq!(hand_set["speaker_source"], "manual");
    assert_eq!(
        hand_set["speaker_raw"], "Kaoru",
        "set-speaker overwrote the evidence"
    );
    assert!(
        hand_set["phase_id"].is_null(),
        "attributing a segment invented a phase for it"
    );

    let cleared_speaker = cli.json([
        "voice",
        "set-speaker",
        &segment_ids[OTHER_SPEAKER_AT[0]],
        "--clear",
    ]);
    assert!(cleared_speaker["speaker_id"].is_null());
    assert!(cleared_speaker["speaker_source"].is_null());
    assert_eq!(cleared_speaker["speaker_raw"], "Kaoru");

    // Clearing the phase-3 boundary hands its segments back to phase 2.
    let cleared = cli.json(["voice", "clear-boundary", &second_boundary_id]);
    assert_eq!(cleared["existed"], true);
    assert_eq!(cleared["segments_restamped"], 3);

    let segments = array(
        &cli.json(["segment", "list", &project_id, "--file-id", &file_id]),
        "segment list",
    );
    for idx in [PHASE3_ANCHOR, 10, 11] {
        assert_eq!(
            segments[idx]["phase_id"],
            Value::String(phase_id[1].clone()),
            "segment {idx} did not fall back to the earlier boundary"
        );
    }
    assert_eq!(
        array(&cli.json(["voice", "list-boundaries", &project_id]), "boundaries").len(),
        1
    );

    // Clearing something already gone changes nothing.
    let again = cli.json(["voice", "clear-boundary", &second_boundary_id]);
    assert_eq!(again["existed"], false);
    assert_eq!(again["segments_restamped"], 0);

    // -- 12. Nothing escaped the temp directory ------------------------------
    if let Some(real_db) = real_db {
        if !real_db_existed {
            assert!(
                !real_db.exists(),
                "the test created the real application database at {real_db:?}"
            );
        }
    }
}

/// Run a voice-scoped TM lookup for one segment.
///
/// Prefers the real command. `tm matches --segment-id` is being added by a
/// concurrent step of this milestone; until it exists the same lookup is made
/// in-process, against this same temp database, through the same service the
/// command calls — so the assertion this feeds is enforced today and starts
/// covering the CLI surface the moment the flag lands.
fn voice_aware_matches(
    cli: &Cli,
    db: &Path,
    source_text: &str,
    tm_id: &str,
    project_id: &str,
    segment_id: &str,
) -> Vec<Value> {
    if cli.tm_matches_supports_segment_id() {
        let value = cli.json([
            "tm",
            "matches",
            source_text,
            SOURCE_LANG,
            TARGET_LANG,
            tm_id,
            project_id,
            "--segment-id",
            segment_id,
        ]);
        return array(&value, "tm matches --segment-id");
    }

    let database = housecat_core::init::initialize_database(Some(db.to_path_buf()))
        .expect("could not open the temp database in-process");
    let matches = housecat_core::services::tm_match::find_matches(
        &Arc::new(database),
        &housecat_core::services::tm_match::TmMatchQuery {
            source_text: source_text.to_string(),
            source_lang: SOURCE_LANG.to_string(),
            target_lang: TARGET_LANG.to_string(),
            tm_ids: vec![tm_id.to_string()],
            project_id: project_id.to_string(),
            preceding_source: None,
            following_source: None,
            fuzzy_threshold: None,
            segment_id: Some(segment_id.to_string()),
            voice_scope: None,
        },
    )
    .expect("voice-scoped lookup failed");

    matches
        .iter()
        .map(|m| serde_json::to_value(m).expect("a match is not serializable"))
        .collect()
}

/// A phase boundary cannot be marked loosely, and a failure prints nothing to
/// stdout.
///
/// The service refuses an anchor that is not in the file, a phase that belongs
/// to another character, and ids that do not exist. The CLI must surface those
/// as a non-zero exit with a clean stdout, because a caller parses stdout
/// unconditionally.
#[test]
fn mark_boundary_refuses_a_loose_anchor_and_keeps_stdout_clean() {
    let tmp = TempDir::new("cli-voice-errors");
    let db = tmp.path().join("housecat.db");
    let cli = Cli::new(db.clone());

    let project_dir = tmp.path().join("project");
    let project = cli.json([
        "project",
        "create",
        "Voice Errors",
        SOURCE_LANG,
        TARGET_LANG,
        &project_dir.to_string_lossy(),
    ]);
    let project_id = str_field(&project, "id").to_string();

    let script_path = project_dir.join("act1.txt");
    fs::write(&script_path, "Miyako: Only one line.\n").expect("could not write the script");
    let imported = cli.json([
        "file",
        "import",
        &project_id,
        &script_path.to_string_lossy(),
    ]);
    let file_id = str_field(&imported, "file_id").to_string();
    let segments = array(
        &cli.json(["segment", "list", &project_id, "--file-id", &file_id]),
        "segment list",
    );
    let segment_id = str_field(&segments[0], "id").to_string();

    let miyako = cli.json(["voice", "create-character", "miyako", "Miyako"]);
    let miyako_id = str_field(&miyako, "id").to_string();
    let kaoru = cli.json(["voice", "create-character", "kaoru", "Kaoru"]);
    let kaoru_id = str_field(&kaoru, "id").to_string();

    let card_path = tmp.path().join("kaoru.json");
    fs::write(&card_path, card_json("Kaoru", "Act 1", "Blunt."))
        .expect("could not write the card fixture");
    let kaoru_card = cli.json([
        "voice",
        "import-card",
        &card_path.to_string_lossy(),
        "--character-id",
        &kaoru_id,
        "--phase-key",
        "k1",
    ]);
    let kaoru_phase_id = str_field(&kaoru_card["phase"], "id").to_string();

    let nil = "00000000-0000-0000-0000-000000000000";
    let cases: Vec<Vec<String>> = vec![
        // A phase that belongs to another character.
        vec![
            "voice".into(),
            "mark-boundary".into(),
            project_id.clone(),
            file_id.clone(),
            miyako_id.clone(),
            kaoru_phase_id.clone(),
            segment_id.clone(),
        ],
        // An anchor segment that does not exist.
        vec![
            "voice".into(),
            "mark-boundary".into(),
            project_id.clone(),
            file_id.clone(),
            kaoru_id.clone(),
            kaoru_phase_id.clone(),
            nil.into(),
        ],
        // An anchor in a different file.
        vec![
            "voice".into(),
            "mark-boundary".into(),
            project_id.clone(),
            nil.into(),
            kaoru_id.clone(),
            kaoru_phase_id.clone(),
            segment_id.clone(),
        ],
        // A `--decided-by` value nobody defined. Who decided a boundary is
        // audit information, so an unknown value is refused rather than
        // quietly recorded as `human`.
        vec![
            "voice".into(),
            "mark-boundary".into(),
            project_id.clone(),
            file_id.clone(),
            kaoru_id.clone(),
            kaoru_phase_id.clone(),
            segment_id.clone(),
            "--decided-by".into(),
            "vibes".into(),
        ],
        // A segment with neither a character nor --clear.
        vec!["voice".into(), "set-speaker".into(), segment_id.clone()],
    ];

    for args in cases {
        let output = cli
            .command(&args)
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

    // And nothing was written: a refused boundary leaves no row behind.
    assert!(
        array(
            &cli.json(["voice", "list-boundaries", &project_id]),
            "list-boundaries"
        )
        .is_empty(),
        "a refused mark-boundary still wrote a boundary"
    );
}
