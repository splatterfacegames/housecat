//! The Byron kit workflow through the compiled CLI, on an isolated database:
//! import a real kit (built by Byron's fixture exporter), read it back, note,
//! export returns, diff against the revised kit. Stdout must be JSON only.
use std::path::{Path, PathBuf};
use std::process::Command;

use byron_formats::fixture;
use serde_json::Value;

struct Cli {
    db: PathBuf,
}

impl Cli {
    fn run(&self, args: &[&str]) -> (bool, String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_housecat-headless"))
            .arg("--db")
            .arg(&self.db)
            .args(args)
            .env_remove("HOUSECAT_DB")
            .output()
            .expect("run housecat-headless");
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        )
    }

    fn json(&self, args: &[&str]) -> Value {
        let (ok, stdout, stderr) = self.run(args);
        assert!(ok, "{args:?} failed: {stderr}");
        serde_json::from_str(&stdout)
            .unwrap_or_else(|error| panic!("{args:?} stdout is not JSON ({error}): {stdout}"))
    }
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn cli_imports_a_kit_diffs_it_and_exports_translator_returns() {
    let dir = tempfile::tempdir().unwrap();
    let kit = dir.path().join("fixture.byron");
    let revised = dir.path().join("fixture-r2.byron");
    fixture::export_fixture_kit_pair(&kit, &revised).unwrap();
    let kit_hash_before = housecat_core::services::byron_kit::tree_sha256(&kit).unwrap();

    let cli = Cli {
        db: dir.path().join("cli.sqlite3"),
    };
    let project_dir = dir.path().join("project");
    let project = cli.json(&["project", "create", "Byron CLI", "en", "ja", text(&project_dir)]);
    let project_id = project["id"].as_str().expect("project id").to_string();

    let report = cli.json(&["byron", "import-kit", &project_id, text(&kit)]);
    let kit_id = report["kit_id"].as_str().unwrap().to_string();
    assert_eq!(report["label"], "fixture.byron");
    assert_eq!(report["segments"], 2);
    assert_eq!(report["phases"], 2);
    assert_eq!(report["boundaries"].as_array().unwrap().len(), 2);

    let kits = cli.json(&["byron", "kits", &project_id]);
    assert_eq!(kits.as_array().unwrap().len(), 1);

    let segments = cli.json(&["byron", "segments", &kit_id]);
    let segments = segments.as_array().unwrap();
    assert_eq!(segments.len(), 2);
    assert!(segments[0]["chunk_id"].as_str().unwrap().starts_with("ch_"));
    let segment_id = segments[1]["segment_id"].as_str().unwrap().to_string();

    let snapshot = cli.json(&["byron", "snapshot", &kit_id]);
    assert_eq!(snapshot["chunk_ids"].as_array().unwrap().len(), 2);
    assert!(snapshot["glossary_terms"]
        .as_array()
        .unwrap()
        .iter()
        .any(|term| term == "ミラ"));

    let records = cli.json(&["byron", "records", &kit_id]);
    assert!(records
        .as_array()
        .unwrap()
        .iter()
        .any(|record| record["kind"] == "fact" && record["id"] == fixture::FACT_RANK));

    // A second import of the same kit is an error on stderr, nothing on stdout.
    let (ok, stdout, stderr) = cli.run(&["byron", "import-kit", &project_id, text(&kit)]);
    assert!(!ok);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.contains("already imported"), "{stderr}");

    let fact_note = cli.json(&[
        "byron", "note-add", &kit_id, "--fact", fixture::FACT_RANK, "--text", "Formal rank?",
    ]);
    let chunk_note = cli.json(&[
        "byron", "note-add", &kit_id, "--segment", &segment_id, "--text", "誰の台詞ですか。",
    ]);
    assert_eq!(chunk_note["target_kind"], "chunk");
    let (ok, _, stderr) = cli.run(&["byron", "note-add", &kit_id, "--text", "no target"]);
    assert!(!ok);
    assert!(stderr.contains("exactly one of"), "{stderr}");
    assert_eq!(cli.json(&["byron", "notes", &project_id]).as_array().unwrap().len(), 2);

    // Returns: refused inside the kit, written outside it.
    let (ok, _, stderr) = cli.run(&[
        "byron", "export-returns", &kit_id, text(&kit.join("returns.jsonl")),
    ]);
    assert!(!ok);
    assert!(stderr.contains("Byron is the only writer"), "{stderr}");
    let returns = dir.path().join("returns.jsonl");
    let exported = cli.json(&["byron", "export-returns", &kit_id, text(&returns)]);
    assert_eq!(exported["notes"], 2);
    let rows =
        byron_formats::returns::parse_translator_notes(&std::fs::read(&returns).unwrap()).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|row| row.id == fact_note["id"].as_str().unwrap()));

    let diff = cli.json(&["byron", "diff", &kit_id, text(&revised)]);
    assert_eq!(diff["affected"].as_array().unwrap().len(), 2);
    assert!(diff["affected_delivered"].as_array().unwrap().is_empty());
    assert_eq!(diff["new_chunks_without_segment"].as_array().unwrap().len(), 1);

    cli.json(&["byron", "note-delete", chunk_note["id"].as_str().unwrap()]);
    assert_eq!(cli.json(&["byron", "notes", &project_id]).as_array().unwrap().len(), 1);

    assert_eq!(
        housecat_core::services::byron_kit::tree_sha256(&kit).unwrap(),
        kit_hash_before,
        "the CLI session changed the kit folder"
    );
}
