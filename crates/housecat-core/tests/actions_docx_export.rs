//! "Export this file" on a Word document (H-04): the action the desktop
//! palette runs rebuilds the document from its imported package through the
//! preserved DOCX engine, so an untouched import comes back byte for byte.

use housecat_core::db::{Database, ProjectRepository};
use housecat_core::models::{LanguageCode, Project};
use housecat_core::services::actions;
use serde_json::{json, Map, Value};

const DOCX: &[u8] = include_bytes!("../../../tests/fixtures/docx-target-graph/target-graph.docx");

fn args(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn exporting_an_untouched_word_document_gives_back_its_own_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let project_dir = dir.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let db = std::sync::Arc::new(Database::new(dir.path().join("housecat.db")).unwrap());
    let project = Project::new(
        "docx".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        project_dir.clone(),
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    let source = dir.path().join("doc.docx");
    std::fs::write(&source, DOCX).unwrap();
    let run = |id: &str, value: Value| actions::run(&db, id, &args(value), "test:local");
    let imported = run("file_import", json!({ "project_id": project.id, "file_path": source })).unwrap();
    let file_id = imported["file_id"].as_str().unwrap().to_string();

    let out = dir.path().join("out.docx");
    let preview = run("file_export", json!({ "file_id": file_id, "output_path": out, "dry_run": true })).unwrap();
    assert_eq!(preview["would_export"], true, "{preview}");
    assert!(!out.exists(), "a preview wrote the file");

    let exported = run("file_export", json!({ "file_id": file_id, "output_path": out })).unwrap();
    assert_eq!(exported["format"], "docx", "{exported}");
    assert_eq!(std::fs::read(&out).unwrap(), DOCX, "the untouched export is not the original package");
    assert_eq!(exported["changed"], true, "{exported}");

    let again = run("file_export", json!({ "file_id": file_id, "output_path": out })).unwrap();
    assert_eq!(again["changed"], false, "exporting again wrote different bytes: {again}");
}
