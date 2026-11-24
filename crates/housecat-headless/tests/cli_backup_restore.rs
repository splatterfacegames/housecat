//! Journey H-29 through the compiled CLI, on two isolated databases: create a
//! project, import files, translate a segment, back the project up, and
//! restore it into a second database that has never seen it. Nothing here
//! touches the asset store directly; the commands a user runs have to be
//! enough.
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

struct Cli {
    db: PathBuf,
    /// The working directory, when `db` is relative to it.
    cwd: Option<PathBuf>,
}

impl Cli {
    fn run(&self, args: &[&str]) -> (bool, String, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_housecat-headless"));
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        let output = command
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

/// What a translator would compare: every segment's identity, text,
/// translation and status, in a stable order.
fn segments(cli: &Cli, project_id: &str) -> Vec<(String, String, String, String)> {
    let listed = cli.json(&["segment", "list", project_id]);
    let mut rows: Vec<_> = listed
        .as_array()
        .expect("a segment array")
        .iter()
        .map(|segment| {
            (
                segment["id"].as_str().unwrap().to_string(),
                segment["source"].as_str().unwrap().to_string(),
                segment["target"].as_str().unwrap_or_default().to_string(),
                segment["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn cli_backs_a_project_with_files_up_and_restores_it_into_a_second_database() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let cli = Cli { db: first.path().join("data").join("first.sqlite3"), cwd: None };
    std::fs::create_dir_all(cli.db.parent().unwrap()).unwrap();

    let incoming = first.path().join("incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    let story = incoming.join("story.txt");
    std::fs::write(&story, "First line of the story.\nSecond line of the story.\n").unwrap();
    let strings = incoming.join("strings.json");
    std::fs::write(&strings, "{\n  \"greeting\": \"Hello\",\n  \"farewell\": \"Goodbye\"\n}\n").unwrap();

    let project = cli.json(&["project", "create", "H-29", "en", "ja", text(&first.path().join("project"))]);
    let project_id = project["id"].as_str().expect("project id").to_string();
    cli.json(&["file", "import", &project_id, text(&story)]);
    cli.json(&["file", "import", &project_id, text(&strings)]);

    let before = segments(&cli, &project_id);
    assert!(before.len() >= 3, "{before:?}");
    let (segment_id, ..) = before.iter().find(|row| row.1.contains("First line")).expect("the story's first segment").clone();
    cli.json(&[
        "segment", "update-target", &segment_id, "物語の最初の行。", "--status", "translated", "--expected-revision", "0",
    ]);
    let before = segments(&cli, &project_id);
    assert!(before.iter().any(|row| row.2 == "物語の最初の行。" && row.3 == "translated"), "{before:?}");

    let archive = first.path().join("h29.housecat");
    let backed_up = cli.json(&["project", "backup", &project_id, text(&archive)]);
    assert_eq!(backed_up["project_id"], project_id.as_str());
    assert!(archive.is_file());

    // The second machine: its own directory and database, the archive only.
    // The database is named relative to the working directory, as a user
    // would type it.
    let data = second.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let other = Cli { db: PathBuf::from("second.sqlite3"), cwd: Some(data.clone()) };
    let restored = other.json(&["project", "restore", text(&archive)]);
    assert_eq!(restored["project_id"], project_id.as_str());
    assert_eq!(segments(&other, &project_id), before);

    // The project's folder is recorded as an absolute path, so it means the
    // same place from any working directory.
    let listed = other.json(&["project", "get", &project_id]);
    let recorded = PathBuf::from(listed["path"].as_str().expect("project path"));
    assert!(recorded.is_absolute(), "{}", recorded.display());
    assert_eq!(recorded.canonicalize().unwrap(), data.join("projects").join(&project_id).canonicalize().unwrap());

    // Restoring the same archive again says what is actually wrong.
    let (ok, _, stderr) = other.run(&["project", "restore", text(&archive)]);
    assert!(!ok);
    assert!(stderr.contains(&format!("collision: projects {project_id} already exists")), "{stderr}");
    assert!(!stderr.contains("must not exist"), "{stderr}");

    // The restored project has its source files, byte for byte, in a
    // directory of its own beside the second database.
    let files = other.json(&["project", "files", &project_id]);
    let files = files.as_array().expect("a file array");
    assert_eq!(files.len(), 2);
    let root = second.path().join("data").join("projects").join(&project_id);
    for file in files {
        let original = match file["filename"].as_str().unwrap() {
            "story.txt" => &story,
            "strings.json" => &strings,
            other => panic!("unexpected file {other}"),
        };
        let restored_path = root.join(file["relative_path"].as_str().unwrap());
        assert_eq!(std::fs::read(&restored_path).unwrap(), std::fs::read(original).unwrap(), "{}", restored_path.display());
    }

    // It is an ordinary project there: it can be backed up again.
    other.json(&["project", "backup", &project_id, text(&second.path().join("again.housecat"))]);
}
