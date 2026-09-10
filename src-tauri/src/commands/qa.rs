//! QA (Quality Assurance) commands

use housecat_core::db::Database;
use tauri::State;
use uuid::Uuid;

use crate::models::{BatchQaResult, QaProfile, QaResult};

use super::AppState;

fn check_segment(
    db: &Database,
    segment_id: &Uuid,
    profile: Option<QaProfile>,
) -> Result<QaResult, String> {
    housecat_core::services::qa::run_segment_qa(db, segment_id, profile)
        .map_err(|error| error.to_string())
}

fn check_project(
    db: &Database,
    project_id: &Uuid,
    profile: Option<QaProfile>,
) -> Result<BatchQaResult, String> {
    housecat_core::services::qa::run_project_qa(db, project_id, profile)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn run_qa_check(
    state: State<'_, AppState>,
    segment_id: String,
    profile: Option<QaProfile>,
) -> Result<QaResult, String> {
    let segment_id = Uuid::parse_str(&segment_id).map_err(|error| error.to_string())?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || check_segment(&db, &segment_id, profile))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn run_batch_qa(
    state: State<'_, AppState>,
    project_id: String,
    profile: Option<QaProfile>,
) -> Result<BatchQaResult, String> {
    let project_id = Uuid::parse_str(&project_id).map_err(|error| error.to_string())?;
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || check_project(&db, &project_id, profile))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn get_default_qa_profile() -> Result<QaProfile, String> {
    Ok(QaProfile::default())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use housecat_core::db::{GlossaryRepository, ProjectRepository, SegmentRepository};
    use housecat_core::models::{
        FileFormat, FileStats, Glossary, GlossaryEntry, LanguageCode, Project, ProjectFile,
        QaCategory, QaRule, QaRuleSettings, QaSeverity, Segment,
    };

    use super::*;

    #[test]
    fn desktop_qa_uses_stored_profile_and_selected_glossary() {
        let db = Database::in_memory().expect("database");
        let mut project = Project::new(
            "QA adapter".to_owned(),
            LanguageCode::new("en").expect("source locale"),
            LanguageCode::new("fr").expect("target locale"),
            PathBuf::from("qa-adapter"),
        );
        let glossary_id = Uuid::new_v4();
        project.settings.glossary_ids = vec![glossary_id];
        project.settings.qa_profile = QaProfile {
            name: "Stored QA".to_owned(),
            rules: vec![QaRule {
                id: "missing_terminology".to_owned(),
                name: "Stored terminology".to_owned(),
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
            .expect("project");

        let now = chrono::Utc::now();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "qa.txt".to_owned(),
            format: FileFormat::Txt,
            relative_path: PathBuf::from("qa.txt"),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: HashMap::new(),
        };
        ProjectRepository::new(&db)
            .add_file(&file)
            .expect("project file");

        let mut segment = Segment::new(file.id, project.id, 0, "cat".to_owned());
        segment.target = "chien".to_owned();
        segment.target_present = true;
        SegmentRepository::new(&db)
            .create_segment(&segment)
            .expect("segment");

        let mut glossary = Glossary::new(
            "Selected".to_owned(),
            LanguageCode::new("en").expect("source locale"),
            LanguageCode::new("fr").expect("target locale"),
        );
        glossary.id = glossary_id;
        GlossaryRepository::new(&db)
            .create_glossary(&glossary)
            .expect("glossary");
        GlossaryRepository::new(&db)
            .add_entry(&GlossaryEntry::new(
                glossary_id,
                "cat".to_owned(),
                "chat".to_owned(),
            ))
            .expect("glossary entry");
        // The selected glossary is the *linked* one now; adoption is what
        // turns this fixture's settings mirror into links, exactly as the next
        // open of a pre-L05-04 database does.
        housecat_core::db::migrations::adopt_settings_glossary_links(
            &db.get().expect("connection"),
        )
        .expect("adopt glossary links");

        let result = check_segment(&db, &segment.id, None).expect("adapter QA");
        assert_eq!(result.issues.len(), 1);
        assert_eq!(result.issues[0].rule_id, "missing_terminology");
        assert_eq!(result.issues[0].severity, QaSeverity::Error);
        assert_eq!(result.issues[0].suggestion.as_deref(), Some("chat"));
    }
}
