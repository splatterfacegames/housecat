//! Explicit QA through the compiled CLI, using only an isolated persisted DB.
use std::{collections::HashMap, path::PathBuf, process::Command};

use housecat_core::{
    db::{Database, GlossaryRepository, ProjectRepository, SegmentRepository},
    models::{
        FileFormat, FileStats, Glossary, GlossaryEntry, LanguageCode, Project, ProjectFile,
        QaCategory, QaProfile, QaRule, QaRuleSettings, QaSeverity, Segment,
    },
};
use serde_json::{json, Value};
use uuid::Uuid;

struct FixtureDir(PathBuf);
impl Drop for FixtureDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cli_qa_uses_project_resources_and_reports_corruption_without_success_json() {
    let dir = FixtureDir(std::env::temp_dir().join(format!("housecat-cli-qa-{}", Uuid::new_v4())));
    std::fs::create_dir(&dir.0).unwrap();
    let db_path = dir.0.join("qa.sqlite3");
    let db = Database::new(db_path.clone()).unwrap();
    let glossary = Glossary::new(
        "Selected".into(),
        LanguageCode::new("en").unwrap(),
        LanguageCode::new("fr").unwrap(),
    );
    let mut project = Project::new(
        "CLI QA".into(),
        LanguageCode::new("en").unwrap(),
        LanguageCode::new("fr").unwrap(),
        dir.0.clone(),
    );
    project.settings.glossary_ids = vec![glossary.id];
    project.settings.qa_profile = QaProfile {
        name: "Stored CLI QA".into(),
        rules: vec![QaRule {
            id: "missing_terminology".into(),
            name: "Required term".into(),
            category: QaCategory::Terminology,
            severity: QaSeverity::Error,
            enabled: true,
            settings: QaRuleSettings::default(),
        }],
        auto_check: true,
        block_on_error: true,
        block_on_warning: false,
    };
    ProjectRepository::new(&db)
        .create_project(&project)
        .unwrap();
    GlossaryRepository::new(&db)
        .create_glossary(&glossary)
        .unwrap();
    GlossaryRepository::new(&db)
        .add_entry(&GlossaryEntry::new(
            glossary.id,
            "cat".into(),
            "chat".into(),
        ))
        .unwrap();
    let now = chrono::Utc::now();
    let file = ProjectFile {
        id: Uuid::new_v4(),
        project_id: project.id,
        filename: "qa.txt".into(),
        format: FileFormat::Txt,
        relative_path: PathBuf::from("qa.txt"),
        imported_at: now,
        modified_at: now,
        stats: FileStats::default(),
        metadata: HashMap::new(),
    };
    ProjectRepository::new(&db).add_file(&file).unwrap();
    let mut segment = Segment::new(file.id, project.id, 0, "cat".into());
    segment.target = "chien".into();
    segment.target_present = true;
    SegmentRepository::new(&db)
        .create_segment(&segment)
        .unwrap();

    for (flag, id) in [("--segment-id", segment.id), ("--project-id", project.id)] {
        let output = Command::new(env!("CARGO_BIN_EXE_housecat-headless"))
            .arg("--db")
            .arg(&db_path)
            .args(["qa", flag, &id.to_string()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let body: Value = serde_json::from_slice(&output.stdout).unwrap();
        let result = if flag == "--segment-id" {
            &body
        } else {
            assert_eq!(body["total_segments"], 1);
            &body["results"][0]
        };
        assert_eq!(result["segment_id"], json!(segment.id));
        assert_eq!(result["issues"].as_array().unwrap().len(), 1);
        assert_eq!(result["issues"][0]["rule_id"], "missing_terminology");
        assert_eq!(result["issues"][0]["severity"], "error");
        assert_eq!(result["issues"][0]["suggestion"], "chat");
    }

    db.get()
        .unwrap()
        .execute(
            "UPDATE projects SET settings = ?1 WHERE id = ?2",
            ["null".to_owned(), project.id.to_string()],
        )
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_housecat-headless"))
        .arg("--db")
        .arg(&db_path)
        .args(["qa", "--project-id", &project.id.to_string()])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "failed QA emitted a success report"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("corrupt stored project settings"));
}
