//! Save-all delivery reports from the compiled headless binary.

use std::{collections::HashMap, fs, path::PathBuf, process::Command};

use housecat_core::{
    db::{Database, ProjectRepository, SegmentRepository},
    models::{FileFormat, FileStats, LanguageCode, Project, ProjectFile, Segment},
};
use serde_json::{json, Value};
use uuid::Uuid;

struct FixtureDir(PathBuf);

impl FixtureDir {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("housecat-cli-save-all-{tag}-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for FixtureDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    // Close SQLite before the temporary directory is removed on Windows.
    db: Database,
    db_path: PathBuf,
    project: Project,
    dir: FixtureDir,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let dir = FixtureDir::new(tag);
        let project_path = dir.0.join("project");
        fs::create_dir_all(&project_path).unwrap();
        let db_path = dir.0.join("housecat.sqlite3");
        let db = Database::new(db_path.clone()).unwrap();
        let project = Project::new(
            "Save all fixture".into(),
            LanguageCode::new("en").unwrap(),
            LanguageCode::new("fr").unwrap(),
            project_path,
        );
        ProjectRepository::new(&db)
            .create_project(&project)
            .unwrap();
        Self {
            dir,
            db_path,
            db,
            project,
        }
    }

    fn output_path(&self, relative_path: &str) -> PathBuf {
        self.project.path.join(relative_path)
    }

    fn add_file(
        &self,
        filename: &str,
        relative_path: &str,
        format: FileFormat,
        target: &str,
    ) -> ProjectFile {
        let now = chrono::Utc::now();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: self.project.id,
            filename: filename.into(),
            format,
            relative_path: PathBuf::from(relative_path),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: HashMap::new(),
        };
        ProjectRepository::new(&self.db).add_file(&file).unwrap();
        let mut segment = Segment::new(file.id, self.project.id, 0, "source text".into());
        segment.target = target.into();
        segment.target_present = !target.is_empty();
        SegmentRepository::new(&self.db)
            .create_segment(&segment)
            .unwrap();
        file
    }

    fn save_all(&self) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_housecat-headless"))
            .arg("--db")
            .arg(&self.db_path)
            .args(["file", "save-all", &self.project.id.to_string()])
            .env_remove("HOUSECAT_DB")
            .env_remove("HOUSECAT_DATABASE")
            .output()
            .unwrap()
    }
}

fn report(output: &std::process::Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "save-all stdout was not exactly one JSON report: {error}\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        )
    })
}

#[test]
fn save_all_reports_completed_and_failed_files_without_claiming_success() {
    let fixture = Fixture::new("partial");
    let writable = fixture.add_file("scene.txt", "scene.txt", FileFormat::Txt, "translated line");
    let unsupported = fixture.add_file(
        "layout.docx",
        "layout.docx",
        FileFormat::Docx,
        "translated layout",
    );
    let unsupported_path = fixture.output_path("layout.docx");
    fs::write(&unsupported_path, "do not replace").unwrap();

    let output = fixture.save_all();
    assert!(
        !output.status.success(),
        "partial delivery must exit nonzero"
    );
    let body = report(&output);
    assert_eq!(body["saved"], json!(1));
    let failures = body["failed"].as_array().expect("failed must be an array");
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0]["file_id"], json!(unsupported.id));
    assert_eq!(
        failures[0]["path"],
        json!(unsupported_path.to_string_lossy())
    );
    assert!(failures[0]["error"]
        .as_str()
        .unwrap()
        .contains("Writing Docx files is not supported"));
    assert!(fixture.output_path("scene.txt").exists());
    assert!(fs::read_to_string(fixture.output_path("scene.txt"))
        .unwrap()
        .contains("translated line"));
    assert_eq!(
        fs::read_to_string(unsupported_path).unwrap(),
        "do not replace"
    );
    assert_ne!(writable.id, unsupported.id);
}

#[test]
fn save_all_exits_zero_and_reports_no_failures_when_every_file_writes() {
    let fixture = Fixture::new("success");
    let saved = fixture.add_file("scene.txt", "scene.txt", FileFormat::Txt, "bonjour");

    let output = fixture.save_all();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(report(&output), json!({ "saved": 1, "failed": [] }));
    assert!(fs::read_to_string(fixture.output_path("scene.txt"))
        .unwrap()
        .contains("bonjour"));
    assert_eq!(saved.project_id, fixture.project.id);
}

#[test]
fn save_all_exits_zero_with_an_empty_project_report() {
    let fixture = Fixture::new("empty");

    let output = fixture.save_all();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(report(&output), json!({ "saved": 0, "failed": [] }));
    assert!(fixture.dir.0.exists());
}

#[test]
fn save_all_rejects_an_unknown_project_before_emitting_a_delivery_report() {
    let fixture = Fixture::new("unknown-project");
    let output = Command::new(env!("CARGO_BIN_EXE_housecat-headless"))
        .arg("--db")
        .arg(&fixture.db_path)
        .args(["file", "save-all", &Uuid::new_v4().to_string()])
        .env_remove("HOUSECAT_DB")
        .env_remove("HOUSECAT_DATABASE")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "unknown project emitted a delivery report"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("Project not found"));
}
