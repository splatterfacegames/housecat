//! `housecat-headless do <action>` through the real binary: the registry's
//! actions as subcommands, JSON on stdout for a result, nothing on stdout and
//! `{error, next}` on stderr for a refusal.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("housecat-cli-do-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn headless(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_housecat-headless"))
        .arg("--db")
        .arg(dir.0.join("do.db"))
        .args(args)
        .env_remove("HOUSECAT_DB")
        .env_remove("HOUSECAT_DATABASE")
        .output()
        .expect("the binary runs")
}

fn stdout_json(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "exit {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("stdout is exactly one JSON value")
}

/// The JSON object a refusal prints on stderr, after any diagnostic lines.
fn stderr_failure(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stderr);
    let start = text.rfind("{\n").expect("a JSON object on stderr");
    serde_json::from_str(&text[start..]).unwrap_or_else(|error| panic!("{error}: {text}"))
}

#[test]
fn do_runs_registry_actions_and_reports_refusals_with_a_next_step() {
    let dir = TempDir::new();
    let project_dir = dir.0.join("project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let project = stdout_json(&headless(
        &dir,
        &["project", "create", "Do check", "en", "ja", project_dir.to_str().unwrap()],
    ));
    let project_id = project["id"].as_str().unwrap();

    // A read.
    let kits = stdout_json(&headless(&dir, &["do", "kit_list", "--project-id", project_id]));
    assert_eq!(kits["count"], 0);

    // A write refused: nothing on stdout, {error, next} on stderr, exit 1.
    let missing_kit = dir.0.join("no-such-kit");
    let refused = headless(
        &dir,
        &["do", "kit_import", "--project-id", project_id, "--path", missing_kit.to_str().unwrap(), "--dry-run"],
    );
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty(), "a refusal keeps stdout clean");
    let failure = stderr_failure(&refused);
    assert!(failure["error"].as_str().is_some_and(|error| !error.is_empty()), "{failure}");
    assert!(failure["next"].as_str().is_some_and(|next| !next.is_empty()), "{failure}");

    let unknown_file = headless(
        &dir,
        &["do", "file_restore_removed", "--file-id", "0b0e7a52-3a0e-4d53-9d0c-6f8f7e1d2c11"],
    );
    assert_eq!(unknown_file.status.code(), Some(1));
    assert!(stderr_failure(&unknown_file)["next"].as_str().unwrap().contains("project_files"));

    // Usage errors are clap's: a missing required flag exits 2.
    let usage = headless(&dir, &["do", "kit_import", "--path", "x"]);
    assert_eq!(usage.status.code(), Some(2));

    // The help lists every action by id.
    let help = headless(&dir, &["do", "--help"]);
    let text = String::from_utf8_lossy(&help.stdout);
    for id in ["kit_import", "kit_diff", "returns_export", "file_restore_removed"] {
        assert!(text.contains(id), "{id} missing from help:\n{text}");
    }
}

/// The older importer subcommands say what they did in the same terms as the
/// registry: `imported` is what was added, `skipped` what the target already
/// held, `total` what the file holds.
#[test]
fn the_import_subcommands_print_imported_skipped_and_total() {
    let dir = TempDir::new();
    let create = |action: &str| -> String {
        let made = stdout_json(&headless(
            &dir,
            &["do", action, "--name", "cli", "--source-lang", "en", "--target-lang", "ja"],
        ));
        made["id"].as_str().unwrap().to_string()
    };

    let tm_id = create("tm_create");
    let tmx = dir.0.join("units.tmx");
    std::fs::write(
        &tmx,
        r#"<tmx version="1.4"><header srclang="en"/><body><tu><tuv xml:lang="en"><seg>one</seg></tuv><tuv xml:lang="ja"><seg>ichi</seg></tuv></tu><tu><tuv xml:lang="en"><seg>two</seg></tuv><tuv xml:lang="ja"><seg>ni</seg></tuv></tu></body></tmx>"#,
    )
    .unwrap();
    let tmx_path = tmx.to_string_lossy().to_string();
    let first = stdout_json(&headless(&dir, &["file", "import-tmx", &tm_id, &tmx_path]));
    assert_eq!(first, serde_json::json!({ "imported": 2, "skipped": 0, "total": 2 }));
    let again = stdout_json(&headless(&dir, &["file", "import-tmx", &tm_id, &tmx_path]));
    assert_eq!(again, serde_json::json!({ "imported": 0, "skipped": 2, "total": 2 }));

    let glossary_id = create("glossary_create");
    let tbx = dir.0.join("terms.tbx");
    std::fs::write(
        &tbx,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<martif type="TBX" xml:lang="en"><martifHeader><fileDesc><sourceDesc><p>t</p></sourceDesc></fileDesc></martifHeader><text><body>
<termEntry id="c1"><langSet xml:lang="en"><tig><term>cat</term></tig></langSet><langSet xml:lang="ja"><tig><term>neko</term></tig></langSet></termEntry>
</body></text></martif>
"#,
    )
    .unwrap();
    let tbx_path = tbx.to_string_lossy().to_string();
    let first = stdout_json(&headless(&dir, &["glossary", "import", &glossary_id, &tbx_path]));
    assert_eq!(
        first,
        serde_json::json!({ "glossary_id": glossary_id, "imported": 1, "skipped": 0, "total": 1 })
    );
    let again = stdout_json(&headless(&dir, &["glossary", "import", &glossary_id, &tbx_path]));
    assert_eq!(
        again,
        serde_json::json!({ "glossary_id": glossary_id, "imported": 0, "skipped": 1, "total": 1 })
    );
}

/// `character ...` works on the database cards: a card file left in the
/// project folder is brought in by the first read, and the command line sees
/// the card the registry's `card_list` sees.
#[test]
fn the_character_subcommands_read_the_database_cards() {
    let dir = TempDir::new();
    let project_dir = dir.0.join("project");
    let project_path = project_dir.to_string_lossy().to_string();
    let project = stdout_json(&headless(
        &dir,
        &["do", "project_create", "--name", "cards", "--source-lang", "ja", "--target-lang", "en", "--path", &project_path],
    ));
    let project_id = project["id"].as_str().unwrap().to_string();
    let cards_dir = project_dir.join(".housecat").join("characters").join("main");
    std::fs::create_dir_all(&cards_dir).unwrap();
    let file = cards_dir.join("miyako-a1b2c3d4.json");
    std::fs::write(
        &file,
        r#"{"id":"a1b2c3d4","name":"Miyako","group":"main","voiceProfile":{"formality":"formal","speechPatterns":"","pronouns":"watashi","sentenceEndings":"","notes":""},"vocabularyNotes":"","exampleSegmentIds":"[]"}"#,
    )
    .unwrap();
    let bytes = std::fs::read(&file).unwrap();

    let listed = stdout_json(&headless(&dir, &["character", "list-cards", &project_path]));
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    assert_eq!(listed[0]["name"], "Miyako");
    assert_eq!(listed[0]["short_id"], "a1b2c3d4");
    assert_eq!(listed[0]["group"], "main");
    let through_registry = stdout_json(&headless(&dir, &["do", "card_list", "--project-id", &project_id]));
    assert_eq!(through_registry["cards"][0]["id"], listed[0]["id"], "one store, one card");

    let got = stdout_json(&headless(&dir, &["character", "get", &project_path, "a1b2c3d4"]));
    assert_eq!(got["id"], listed[0]["id"]);
    assert!(got["fields"]["personality"].as_str().unwrap().contains("Pronouns: watashi"), "{got}");

    let made = stdout_json(&headless(
        &dir,
        &["character", "create-card", &project_path, "Aoi", "--group", "main", "--formality", "casual", "--notes", "laughs a lot"],
    ));
    assert_eq!(made["group"], "main");
    assert!(made["fields"]["personality"].as_str().unwrap().contains("Formality: casual"), "{made}");
    let groups = stdout_json(&headless(&dir, &["character", "list-groups", &project_path]));
    assert_eq!(groups, serde_json::json!([{ "name": "main", "cards": 2 }]));
    let exported = stdout_json(&headless(&dir, &["character", "export-card", &project_path, "a1b2c3d4"]));
    assert_eq!(exported["data"]["name"], "Miyako", "{exported}");

    let deleted = stdout_json(&headless(&dir, &["character", "delete-card", &project_path, made["id"].as_str().unwrap()]));
    assert_eq!(deleted["deleted"], made["id"]);
    let again = stdout_json(&headless(&dir, &["character", "migrate-files", &project_path]));
    assert_eq!(again["imported"].as_array().map(Vec::len), Some(0), "{again}");
    assert_eq!(again["already_present"].as_array().map(Vec::len), Some(1));
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "the card file was changed");

    let refused = headless(&dir, &["character", "create-group", &project_path, "extras"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--group"), "it says what to do instead");
}
