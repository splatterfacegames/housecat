//! Batches a person starts (H-13, H-14), through the registry: one batch,
//! one step in history, one undo that restores exact values or refuses.

use housecat_core::db::{Database, ProjectRepository};
use housecat_core::models::{LanguageCode, Project};
use housecat_core::services::actions;
use serde_json::{json, Map, Value};
use tempfile::TempDir;
use uuid::Uuid;

struct World {
    _dir: TempDir,
    db: std::sync::Arc<Database>,
    project_id: Uuid,
    file_id: String,
    segments: Vec<String>,
}

const SCENE: &str = "提灯が消えた。\n待って、ミカ！\nここの提灯は明るい。\n待って、ミカ！\n待って、ミカ！\n";

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let project_dir = dir.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let db = std::sync::Arc::new(Database::new(dir.path().join("housecat.db")).unwrap());
    let project = Project::new(
        "jobs".into(),
        LanguageCode::new_unchecked("ja"),
        LanguageCode::new_unchecked("en"),
        project_dir.clone(),
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    let file = project_dir.join("scene.txt");
    std::fs::write(&file, SCENE).unwrap();
    let imported = actions::run(&db, "file_import", &args(json!({ "project_id": project.id, "file_path": file })), "test:local").unwrap();
    let listed = actions::run(&db, "segment_list", &args(json!({ "project_id": project.id })), "test:local").unwrap();
    let segments = listed["segments"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
    World { _dir: dir, db, project_id: project.id, file_id: imported["file_id"].as_str().unwrap().to_string(), segments }
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn run(w: &World, id: &str, value: Value) -> Result<Value, actions::Failure> {
    actions::run(&w.db, id, &args(value), "test:local")
}

fn segment(w: &World, index: usize) -> Value {
    run(w, "segment_get", json!({ "id": w.segments[index] })).unwrap()["current"].clone()
}

fn translate(w: &World, index: usize, text: &str) {
    let current = segment(w, index);
    run(
        w,
        "segment_edit_v2",
        json!({
            "segment_id": w.segments[index],
            "operation_id": Uuid::new_v4(),
            "expected_revision": current["revision"],
            "patch": { "target": { "set": text } },
        }),
    )
    .unwrap();
}

fn targets(w: &World) -> Vec<(String, bool, String)> {
    (0..w.segments.len())
        .map(|index| {
            let s = segment(w, index);
            (
                s["target"].as_str().unwrap_or_default().to_string(),
                s["target_present"].as_bool().unwrap_or(false),
                s["status"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

#[test]
fn replace_all_is_one_batch_with_one_undo() {
    let w = world();
    translate(&w, 0, "The lantern went out.");
    translate(&w, 2, "This lantern is bright.");
    let before = targets(&w);

    let preview = run(&w, "segment_replace_all", json!({ "project_id": w.project_id, "find": "lantern", "replace": "paper lamp", "dry_run": true })).unwrap();
    assert_eq!(preview["line_count"], 2, "{preview}");
    assert_eq!(preview["changed"], false);
    assert_eq!(targets(&w), before, "a dry run wrote");

    let done = run(&w, "segment_replace_all", json!({ "project_id": w.project_id, "find": "lantern", "replace": "paper lamp", "request_key": "r1" })).unwrap();
    assert_eq!(done["changed"], true, "{done}");
    assert_eq!(done["line_count"], 2);
    assert_eq!(segment(&w, 0)["target"], "The paper lamp went out.");
    assert_eq!(segment(&w, 1)["target_present"], false, "an untranslated line was touched");

    // The same request again finds the first run.
    let again = run(&w, "segment_replace_all", json!({ "project_id": w.project_id, "find": "lantern", "replace": "paper lamp", "request_key": "r1" })).unwrap();
    assert_eq!(again["changed"], false, "{again}");
    assert_eq!(again["operation_id"], done["operation_id"]);

    let history = run(&w, "batch_history", json!({ "project_id": w.project_id })).unwrap();
    let batches = history["batches"].as_array().unwrap();
    assert_eq!(batches.len(), 1, "{history}");
    assert_eq!(batches[0]["label"], "Replace \"lantern\" with \"paper lamp\"");
    assert_eq!(batches[0]["lines"], 2);

    let undone = run(&w, "batch_undo", json!({ "project_id": w.project_id })).unwrap();
    assert_eq!(undone["restored"], 2, "{undone}");
    assert_eq!(targets(&w), before);
    let history = run(&w, "batch_history", json!({ "project_id": w.project_id })).unwrap();
    assert_eq!(history["batches"][0]["label"], "Undo: Replace \"lantern\" with \"paper lamp\"");
    assert_eq!(history["batches"][1]["undone"], true);
    let nothing = run(&w, "batch_undo", json!({ "project_id": w.project_id })).unwrap_err();
    assert!(nothing.error.contains("no batch to undo"), "{nothing:?}");
}

#[test]
fn an_undo_after_a_later_edit_refuses_and_writes_nothing() {
    let w = world();
    translate(&w, 0, "The lantern went out.");
    translate(&w, 2, "This lantern is bright.");
    run(&w, "segment_replace_all", json!({ "project_id": w.project_id, "find": "lantern", "replace": "lamp" })).unwrap();
    translate(&w, 2, "This lamp is very bright.");
    let after_edit = targets(&w);
    let refused = run(&w, "batch_undo", json!({ "project_id": w.project_id })).unwrap_err();
    assert!(refused.error.contains("Nothing was undone"), "{refused:?}");
    assert!(!refused.next.is_empty());
    assert_eq!(targets(&w), after_edit, "a refused undo wrote");
}

#[test]
fn pretranslate_fills_only_empty_lines_as_drafts_in_one_batch() {
    let w = world();
    let tm = run(&w, "tm_create", json!({ "name": "Work", "source_lang": "ja", "target_lang": "en", "tm_type": "project" })).unwrap();
    let tm_id = tm["id"].as_str().unwrap().to_string();
    run(&w, "project_tm_link", json!({ "project_id": w.project_id, "tm_id": tm_id })).unwrap();
    // Teach the memory one line by confirming it, then clear nothing else.
    translate(&w, 1, "Wait, Mika!");
    let s1 = segment(&w, 1);
    run(&w, "segment_confirm", json!({ "segment_id": w.segments[1], "operation_id": Uuid::new_v4(), "expected_revision": s1["revision"] })).unwrap();
    translate(&w, 3, "Hold on, Mika!");
    let before = targets(&w);

    let done = run(&w, "file_pretranslate", json!({ "project_id": w.project_id, "file_id": w.file_id })).unwrap();
    assert_eq!(done["line_count"], 1, "{done}");
    let after = targets(&w);
    assert_eq!(after[4], ("Wait, Mika!".to_string(), true, "draft".to_string()));
    assert_eq!(after[3], before[3], "a translated line was overwritten");
    assert_eq!(after[1], before[1], "a confirmed line was changed");

    run(&w, "batch_undo", json!({ "project_id": w.project_id })).unwrap();
    assert_eq!(targets(&w), before);
}

#[test]
fn fill_repeats_copies_into_empty_repeats_only() {
    let w = world();
    translate(&w, 1, "Wait, Mika!");
    translate(&w, 3, "Hold on, Mika!");
    let done = run(&w, "segment_fill_repeats", json!({ "project_id": w.project_id, "segment_id": w.segments[1] })).unwrap();
    assert_eq!(done["line_count"], 1, "{done}");
    assert_eq!(done["skipped"][0]["reason"], "has its own translation");
    assert_eq!(segment(&w, 4)["target"], "Wait, Mika!");
    assert_eq!(segment(&w, 3)["target"], "Hold on, Mika!");
    assert_eq!(run(&w, "batch_history", json!({ "project_id": w.project_id })).unwrap()["batches"][0]["label"], "Fill repeats");
}

#[test]
fn a_checkpoint_compares_with_now_and_a_rollback_loses_nothing() {
    let w = world();
    translate(&w, 0, "The lantern went out.");
    let saved = run(&w, "checkpoint_create", json!({ "project_id": w.project_id, "note": "Before the tone pass", "request_key": "c1" })).unwrap();
    assert_eq!(saved["changed"], true, "{saved}");
    let again = run(&w, "checkpoint_create", json!({ "project_id": w.project_id, "note": "Before the tone pass", "request_key": "c1" })).unwrap();
    assert_eq!((again["changed"].clone(), again["id"].clone()), (json!(false), saved["id"].clone()));
    let at_checkpoint = targets(&w);

    translate(&w, 0, "The lamp died.");
    translate(&w, 1, "Wait, Mika!");
    let compared = run(&w, "checkpoint_compare", json!({ "checkpoint_id": saved["id"] })).unwrap();
    let lines = compared["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2, "{compared}");
    assert_eq!(lines[0]["then"]["target"], "The lantern went out.");
    assert_eq!(lines[0]["now"]["target"], "The lamp died.");
    let listed = run(&w, "checkpoint_list", json!({ "project_id": w.project_id })).unwrap();
    assert_eq!(listed["checkpoints"][0]["changed_since"], 2);

    let preview = run(&w, "checkpoint_rollback", json!({ "checkpoint_id": saved["id"], "dry_run": true })).unwrap();
    assert_eq!(preview["restored"], 2, "{preview}");
    let before_rollback = targets(&w);
    assert_ne!(before_rollback, at_checkpoint);

    let rolled = run(&w, "checkpoint_rollback", json!({ "checkpoint_id": saved["id"] })).unwrap();
    assert_eq!(rolled["restored"], 2, "{rolled}");
    assert_eq!(targets(&w), at_checkpoint);
    // Where it was is a checkpoint now, and rolling back to it returns it.
    let kept = rolled["saved_before"]["id"].clone();
    assert!(rolled["saved_before"]["note"].as_str().unwrap().starts_with("Before rollback"));
    run(&w, "checkpoint_rollback", json!({ "checkpoint_id": kept })).unwrap();
    assert_eq!(targets(&w), before_rollback);
    // And the rollback itself is one batch with one undo.
    let history = run(&w, "batch_history", json!({ "project_id": w.project_id })).unwrap();
    assert_eq!(history["batches"][0]["label"], "Roll back to \"Before rollback, ".to_string() + rolled["saved_before"]["note"].as_str().unwrap().trim_start_matches("Before rollback, ") + "\"");
}

#[test]
fn a_kept_draft_comes_back_and_can_be_restored_or_discarded() {
    use housecat_core::services::drafts;
    let w = world();
    let first = Uuid::parse_str(&w.segments[0]).unwrap();
    let second = Uuid::parse_str(&w.segments[1]).unwrap();
    // The window recorded what was typed; the app stopped before it saved.
    drafts::record(&w.db, drafts::DESKTOP_CLIENT, first, "The lantern").unwrap();
    drafts::record(&w.db, drafts::DESKTOP_CLIENT, first, "The lantern went out.").unwrap();
    drafts::record(&w.db, drafts::DESKTOP_CLIENT, second, "Wait,").unwrap();

    let kept = run(&w, "work_recovered", json!({ "project_id": w.project_id })).unwrap();
    let drafts_kept = kept["drafts"].as_array().unwrap();
    assert_eq!(drafts_kept.len(), 2, "{kept}");
    assert_eq!(drafts_kept[0]["draft"], "The lantern went out.");
    assert_eq!(drafts_kept[0]["saved_present"], false);

    let preview = run(&w, "draft_restore", json!({ "segment_id": first, "dry_run": true })).unwrap();
    assert_eq!(preview["changed"], false, "{preview}");
    assert_eq!(segment(&w, 0)["target_present"], false, "a dry run wrote");
    run(&w, "draft_restore", json!({ "segment_id": first })).unwrap();
    assert_eq!(segment(&w, 0)["target"], "The lantern went out.");
    let gone = run(&w, "draft_restore", json!({ "segment_id": first })).unwrap_err();
    assert!(gone.error.contains("no kept draft"), "{gone:?}");

    assert_eq!(run(&w, "draft_discard", json!({ "segment_id": second })).unwrap()["changed"], true);
    assert_eq!(run(&w, "draft_discard", json!({ "segment_id": second })).unwrap()["changed"], false);
    assert_eq!(segment(&w, 1)["target_present"], false);
    let kept = run(&w, "work_recovered", json!({ "project_id": w.project_id })).unwrap();
    assert!(kept["drafts"].as_array().unwrap().is_empty(), "{kept}");

    // A draft whose text the line already holds is not offered.
    drafts::record(&w.db, drafts::DESKTOP_CLIENT, first, "The lantern went out.").unwrap();
    let kept = run(&w, "work_recovered", json!({ "project_id": w.project_id })).unwrap();
    assert!(kept["drafts"].as_array().unwrap().is_empty(), "{kept}");
}

#[test]
fn starting_a_project_links_the_master_read_only_and_makes_its_own_memory_once() {
    let w = world();
    let master = run(&w, "tm_create", json!({ "name": "My career TM", "source_lang": "en", "target_lang": "ja", "tm_type": "master" })).unwrap();
    let path = w._dir.path().join("lantern-street");
    let call = json!({ "name": "Lantern Street", "source_lang": "en", "target_lang": "ja", "path": path, "master_tm_id": master["id"] });
    let mut preview = call.clone();
    preview["dry_run"] = json!(true);
    run(&w, "project_start", preview).unwrap();
    assert!(!path.exists() || std::fs::read_dir(&path).unwrap().next().is_none(), "a dry run made the project");

    let started = run(&w, "project_start", call.clone()).unwrap();
    assert_eq!(started["changed"], true, "{started}");
    assert_eq!(started["master_linked"], true);
    let project_id = started["project"]["id"].clone();
    let links = run(&w, "project_tm_links", json!({ "project_id": project_id })).unwrap();
    let links = links.as_array().cloned().unwrap_or_else(|| links["links"].as_array().cloned().unwrap_or_default());
    assert_eq!(links.len(), 2, "{links:?}");
    let master_link = links.iter().find(|link| link["tm_id"] == master["id"]).expect("master linked");
    assert_eq!(master_link["read_only"], true);
    let own = links.iter().find(|link| link["tm_id"] == started["project_tm_id"]).expect("own memory linked");
    assert_eq!(own["read_only"], false);
    let checkpoints = run(&w, "checkpoint_list", json!({ "project_id": project_id })).unwrap();
    assert_eq!(checkpoints["checkpoints"][0]["note"], "Project created");

    let again = run(&w, "project_start", call).unwrap();
    assert_eq!(again["changed"], false, "{again}");
    assert_eq!(again["project_tm_id"], started["project_tm_id"]);
    let other = run(&w, "tm_create", json!({ "name": "Not career", "source_lang": "en", "target_lang": "ja" })).unwrap();
    let refused = run(&w, "project_start", json!({ "name": "X", "source_lang": "en", "target_lang": "ja", "path": w._dir.path().join("x"), "master_tm_id": other["id"] })).unwrap_err();
    assert!(refused.error.contains("not a master"), "{refused:?}");
}
