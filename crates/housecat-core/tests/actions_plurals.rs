//! H-10: every plural form is checked against the target language, edited
//! on its own, and exported.

use housecat_core::db::{Database, ProjectRepository};
use housecat_core::models::{LanguageCode, Project};
use housecat_core::services::actions;
use serde_json::{json, Map, Value};
use uuid::Uuid;

const PLURALS: &str = r#"msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

msgid "You found %d lantern."
msgid_plural "You found %d lanterns."
msgstr[0] ""
msgstr[1] ""

msgid "Quit"
msgstr ""
"#;

struct World {
    db: std::sync::Arc<Database>,
    project_id: Uuid,
    dir: tempfile::TempDir,
}

fn world(target: &str) -> World {
    let dir = tempfile::tempdir().unwrap();
    let project_dir = dir.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let db = std::sync::Arc::new(Database::new(dir.path().join("housecat.db")).unwrap());
    let project = Project::new(
        "plurals".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked(target),
        project_dir,
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    World { db, project_id: project.id, dir }
}

fn run(w: &World, id: &str, value: Value) -> Result<Value, actions::Failure> {
    let args: Map<String, Value> = value.as_object().unwrap().clone();
    actions::run(&w.db, id, &args, "test:local")
}

fn import(w: &World) -> String {
    let path = w.dir.path().join("project").join("ui.po");
    std::fs::write(&path, PLURALS).unwrap();
    let file = run(w, "file_import", json!({ "project_id": w.project_id, "file_path": path })).unwrap();
    file["file_id"].as_str().unwrap().to_string()
}

fn edit(w: &World, unit: &Value, index: usize, text: &str) {
    let read = run(w, "segment_variants", json!({ "unit_id": unit["segment_id"] })).unwrap();
    let variant = &read["variants"][index];
    run(
        w,
        "segment_variant_edit",
        json!({
            "unit_id": unit["segment_id"], "variant_id": variant["variant_id"], "text": text,
            "expected_variant_revision": variant["revision"],
            "expected_source_epoch": read["unit"]["source_epoch"], "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
}

#[test]
fn japanese_needs_one_form_and_it_must_keep_the_number() {
    let w = world("ja");
    let file = import(&w);
    let check = |w: &World| run(w, "file_plural_check", json!({ "file_id": file })).unwrap();
    let report = check(&w);
    assert_eq!(report["language"], "Japanese");
    assert_eq!(report["forms_needed"], 1);
    let units = report["units"].as_array().unwrap();
    assert_eq!(units.len(), 1, "only the plural entry is a plural unit: {report}");
    let unit = units[0].clone();
    assert_eq!(unit["source_other"], "You found %d lanterns.");
    assert_eq!(unit["forms"][0]["name"], "other");
    assert_eq!(unit["forms"][1]["name"], "unused");
    assert!(unit["findings"][0].as_str().unwrap().contains("empty"), "{unit}");

    // A form without the number is flagged; one that keeps it is ready.
    edit(&w, &unit, 0, "提灯を見つけた");
    let flagged = check(&w)["units"][0]["findings"].to_string();
    assert!(flagged.contains("no number placeholder"), "{flagged}");
    edit(&w, &unit, 0, "提灯を%d個見つけた");
    let ready = check(&w);
    assert_eq!(ready["ready"], 1, "{ready}");
    let preview = &ready["units"][0]["preview"];
    assert_eq!(preview[3]["count"], 5);
    assert_eq!(preview[3]["text"], "提灯を5個見つけた");

    // Filling the form Japanese never uses is flagged.
    edit(&w, &unit, 1, "余分");
    let extra = check(&w)["units"][0]["findings"].to_string();
    assert!(extra.contains("never uses it"), "{extra}");

    // Export writes every form back.
    let out = w.dir.path().join("out.po");
    run(&w, "file_export", json!({ "file_id": file, "output_path": out })).unwrap();
    let written = std::fs::read_to_string(&out).unwrap();
    assert!(written.contains("msgstr[0] \"提灯を%d個見つけた\""), "{written}");
    assert!(written.contains("msgstr[1] \"余分\""), "{written}");
}

#[test]
fn english_has_one_and_other_and_the_preview_picks_each() {
    let w = world("en");
    let file = import(&w);
    let unit = run(&w, "file_plural_check", json!({ "file_id": file })).unwrap()["units"][0].clone();
    edit(&w, &unit, 0, "You found one lantern.");
    edit(&w, &unit, 1, "You found %d lanterns.");
    let report = run(&w, "file_plural_check", json!({ "file_id": file })).unwrap();
    let unit = &report["units"][0];
    assert_eq!(unit["findings"], json!([]), "{report}");
    let texts: Vec<&str> = unit["preview"].as_array().unwrap().iter().map(|p| p["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["You found 0 lanterns.", "You found one lantern.", "You found 2 lanterns.", "You found 5 lanterns."]);
    let missing = run(&w, "file_plural_check", json!({ "file_id": Uuid::new_v4() })).unwrap_err();
    assert!(missing.next.contains("project_files"), "{missing:?}");
}
