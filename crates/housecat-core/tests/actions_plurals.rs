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
    ProjectRepository::new(&db)
        .create_project(&project)
        .unwrap();
    World {
        db,
        project_id: project.id,
        dir,
    }
}

fn run(w: &World, id: &str, value: Value) -> Result<Value, actions::Failure> {
    let args: Map<String, Value> = value.as_object().unwrap().clone();
    actions::run(&w.db, id, &args, "test:local")
}

fn import(w: &World) -> String {
    let path = w.dir.path().join("project").join("ui.po");
    std::fs::write(&path, PLURALS).unwrap();
    let file = run(
        w,
        "file_import",
        json!({ "project_id": w.project_id, "file_path": path }),
    )
    .unwrap();
    file["file_id"].as_str().unwrap().to_string()
}

fn edit(w: &World, unit: &Value, index: usize, text: &str) {
    let read = run(
        w,
        "segment_variants",
        json!({ "unit_id": unit["segment_id"] }),
    )
    .unwrap();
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
    assert_eq!(
        units.len(),
        1,
        "only the plural entry is a plural unit: {report}"
    );
    let unit = units[0].clone();
    assert_eq!(unit["source_other"], "You found %d lanterns.");
    assert_eq!(unit["forms"][0]["name"], "other");
    assert_eq!(unit["forms"][1]["name"], "unused");
    assert!(
        unit["findings"][0].as_str().unwrap().contains("empty"),
        "{unit}"
    );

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
    run(
        &w,
        "file_export",
        json!({ "file_id": file, "output_path": out }),
    )
    .unwrap();
    let written = std::fs::read_to_string(&out).unwrap();
    assert!(
        written.contains("msgstr[0] \"提灯を%d個見つけた\""),
        "{written}"
    );
    assert!(written.contains("msgstr[1] \"余分\""), "{written}");
}

#[test]
fn english_has_one_and_other_and_the_preview_picks_each() {
    let w = world("en");
    let file = import(&w);
    let unit =
        run(&w, "file_plural_check", json!({ "file_id": file })).unwrap()["units"][0].clone();
    edit(&w, &unit, 0, "You found one lantern.");
    edit(&w, &unit, 1, "You found %d lanterns.");
    let report = run(&w, "file_plural_check", json!({ "file_id": file })).unwrap();
    let unit = &report["units"][0];
    assert_eq!(unit["findings"], json!([]), "{report}");
    let texts: Vec<&str> = unit["preview"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        texts,
        [
            "You found 0 lanterns.",
            "You found one lantern.",
            "You found 2 lanterns.",
            "You found 5 lanterns."
        ]
    );
    let missing = run(
        &w,
        "file_plural_check",
        json!({ "file_id": Uuid::new_v4() }),
    )
    .unwrap_err();
    assert!(missing.next.contains("project_files"), "{missing:?}");
}

fn import_json(w: &World, name: &str, source: &str) -> (String, Uuid) {
    use housecat_core::db::SegmentRepository;
    let path = w.dir.path().join("project").join(name);
    std::fs::write(&path, source).unwrap();
    let file = run(
        w,
        "file_import",
        json!({ "project_id": w.project_id, "file_path": path }),
    )
    .unwrap();
    let file_id = file["file_id"].as_str().unwrap().to_string();
    let segments = SegmentRepository::new(&w.db)
        .list_segments_by_file(&Uuid::parse_str(&file_id).unwrap())
        .unwrap();
    (file_id, segments[0].id)
}

fn stored_segment(w: &World, id: Uuid) -> housecat_core::models::Segment {
    use housecat_core::db::SegmentRepository;
    SegmentRepository::new(&w.db)
        .get_segment(&id)
        .unwrap()
        .unwrap()
}

#[test]
fn icu_branches_are_checked_and_edited_on_their_own() {
    let w = world("en");
    let (file_id, segment_id) = import_json(
        &w,
        "lanterns.json",
        r#"{ "lanterns": "{count, plural, one {# lantern} other {# lanterns}}" }"#,
    );

    let report = run(&w, "file_plural_check", json!({ "file_id": file_id })).unwrap();
    let unit = &report["units"][0];
    assert_eq!(unit["forms"][0]["name"], "count · one");
    assert_eq!(unit["forms"][0]["kind"], "icu");
    assert_eq!(unit["forms"][0]["icu_argument"], "count");
    assert_eq!(unit["forms"][0]["icu_selector"], "one");
    assert_eq!(unit["forms"][0]["source"], "# lantern");
    assert_eq!(unit["forms"][0]["text"], "");
    assert_eq!(unit["forms"][1]["name"], "count · other");
    let findings = unit["findings"].to_string();
    assert!(findings.contains("missing"), "{findings}");

    let operation_id = Uuid::new_v4();
    let request = json!({
        "segment_id": segment_id,
        "argument": "count",
        "selector": "one",
        "text": "one lantern",
        "operation_id": operation_id,
    });
    let mut dry = request.clone();
    dry["dry_run"] = json!(true);
    let preview = run(&w, "segment_icu_branch_edit", dry).unwrap();
    assert_eq!(preview["changed"], false, "{preview}");
    assert_eq!(
        preview["outcome"]["applied"]["value"]["changed"], true,
        "{preview}"
    );
    assert_eq!(
        stored_segment(&w, segment_id).target,
        "",
        "the dry run wrote"
    );

    let applied = run(&w, "segment_icu_branch_edit", request).unwrap();
    assert_eq!(applied["changed"], true, "{applied}");
    assert_eq!(
        stored_segment(&w, segment_id).target,
        "{count, plural, one {one lantern} other {}}"
    );

    let other = run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "count",
            "selector": "other",
                        "text": "# lanterns",
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    assert_eq!(other["changed"], true, "{other}");
    let stored = stored_segment(&w, segment_id);
    assert_eq!(
        stored.target,
        "{count, plural, one {one lantern} other {# lanterns}}"
    );

    let report = run(&w, "file_plural_check", json!({ "file_id": file_id })).unwrap();
    assert_eq!(report["ready"], 1, "{report}");
    let texts: Vec<&str> = report["units"][0]["preview"]
        .as_array()
        .unwrap()
        .iter()
        .map(|preview| preview["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        texts,
        ["0 lanterns", "one lantern", "2 lanterns", "5 lanterns"]
    );

    // The same text under a new operation id is an unchanged edit, not a
    // rewrite. A repeat of the original id replays its receipt.
    let unchanged = run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "count",
            "selector": "other",
            "text": "# lanterns",
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    assert_eq!(unchanged["changed"], false, "{unchanged}");

    let out = w.dir.path().join("lanterns.out.json");
    run(
        &w,
        "file_export",
        json!({ "file_id": file_id, "output_path": out }),
    )
    .unwrap();
    let exported: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let message = exported["lanterns"].as_str().unwrap();
    assert_eq!(
        message,
        "{count, plural, one {one lantern} other {# lanterns}}"
    );
    assert!(housecat_core::core::icu::parse_icu(message).is_ok());
}

#[test]
fn repeated_icu_arguments_are_edited_by_occurrence() {
    let w = world("en");
    let (file_id, segment_id) = import_json(
        &w,
        "repeated.json",
        r#"{"line":"{count, plural, other {# found}} and {count, plural, other {# sold}}"}"#,
    );

    let report = run(&w, "file_plural_check", json!({ "file_id": file_id })).unwrap();
    let forms = report["units"][0]["forms"].as_array().unwrap();
    let occurrences: Vec<u64> = forms
        .iter()
        .map(|form| form["icu_occurrence"].as_u64().unwrap())
        .collect();
    assert_eq!(occurrences, [0, 0, 1, 1], "{forms:?}");

    let ambiguous = run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "count",
            "selector": "other",
            "text": "# trouvés",
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap_err();
    assert!(ambiguous.error.contains("ambiguous"), "{ambiguous:?}");
    assert!(ambiguous.next.contains("occurrence"), "{ambiguous:?}");

    let second = run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "count",
            "selector": "other",
            "text": "# vendus",
            "occurrence": 1,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    assert_eq!(second["occurrence"], 1, "{second}");
    assert_eq!(
        stored_segment(&w, segment_id).target,
        "{count, plural, one {} other {}} and {count, plural, one {} other {# vendus}}"
    );

    let first = run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "count",
            "selector": "other",
            "text": "# trouvés",
            "occurrence": 0,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    assert_eq!(first["occurrence"], 0, "{first}");
    assert_eq!(
        stored_segment(&w, segment_id).target,
        "{count, plural, one {} other {# trouvés}} and {count, plural, one {} other {# vendus}}"
    );
}

#[test]
fn icu_select_branches_seed_every_source_option() {
    let w = world("fr");
    let (file_id, segment_id) = import_json(
        &w,
        "people.json",
        r#"{ "line": "{gender, select, female {She} male {He} other {They}}" }"#,
    );
    let unit =
        run(&w, "file_plural_check", json!({ "file_id": file_id })).unwrap()["units"][0].clone();
    let names: Vec<&str> = unit["forms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|form| form["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["gender · female", "gender · male", "gender · other"]
    );

    let applied = run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "gender",
            "selector": "female",
            "text": "Elle",
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    assert_eq!(applied["changed"], true, "{applied}");
    assert_eq!(
        stored_segment(&w, segment_id).target,
        "{gender, select, female {Elle} male {} other {}}"
    );
    for (selector, text) in [("male", "Il"), ("other", "Iel")] {
        run(
            &w,
            "segment_icu_branch_edit",
            json!({
                "segment_id": segment_id,
                "argument": "gender",
                "selector": selector,
                "text": text,
                "operation_id": Uuid::new_v4(),
            }),
        )
        .unwrap();
    }
    let report = run(&w, "file_plural_check", json!({ "file_id": file_id })).unwrap();
    assert_eq!(report["ready"], 1, "{report}");
    let options: Vec<(&str, &str)> = report["units"][0]["preview"]
        .as_array()
        .unwrap()
        .iter()
        .map(|preview| {
            (
                preview["selector"].as_str().unwrap(),
                preview["text"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        options,
        [("female", "Elle"), ("male", "Il"), ("other", "Iel")]
    );
}

#[test]
fn icu_qa_flags_broken_and_incomplete_messages() {
    let w = world("en");
    let (_file_id, segment_id) = import_json(
        &w,
        "lanterns.json",
        r#"{ "lanterns": "{count, plural, one {# lantern} other {# lanterns}}" }"#,
    );
    let segment = stored_segment(&w, segment_id);
    run(
        &w,
        "segment_edit_v2",
        json!({
            "segment_id": segment_id,
            "expected_revision": segment.revision,
            "patch": { "target": { "set": "{count, plural, one {one}}" } },
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    let qa = run(&w, "qa_check", json!({ "segment_id": segment_id })).unwrap();
    let messages = qa["issues"].to_string();
    assert!(messages.contains("ICU MessageFormat"), "{qa}");
    assert!(messages.contains("other"), "{qa}");

    let segment = stored_segment(&w, segment_id);
    run(
        &w,
        "segment_edit_v2",
        json!({
            "segment_id": segment_id,
            "expected_revision": segment.revision,
            "patch": { "target": { "set": "{count, plural, one {one}" } },
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    let qa = run(&w, "qa_check", json!({ "segment_id": segment_id })).unwrap();
    let messages = qa["issues"].to_string();
    assert!(messages.contains("ICU MessageFormat"), "{qa}");
    assert!(messages.contains("syntax"), "{qa}");
}

#[test]
fn xliff_icu_branches_round_trip_through_export() {
    let w = world("fr");
    let path = w.dir.path().join("project").join("lanterns.xlf");
    std::fs::write(
        &path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="lanterns">
    <body>
      <trans-unit id="lanterns">
        <source>{count, plural, one {# lantern} other {# lanterns}}</source>
      </trans-unit>
    </body>
  </file>
</xliff>
"#,
    )
    .unwrap();
    let file = run(
        &w,
        "file_import",
        json!({ "project_id": w.project_id, "file_path": path }),
    )
    .unwrap();
    let file_id = file["file_id"].as_str().unwrap().to_string();
    let report = run(&w, "file_plural_check", json!({ "file_id": file_id })).unwrap();
    assert_eq!(report["units"][0]["forms"][0]["name"], "count · one");
    assert_eq!(report["units"][0]["forms"][1]["name"], "count · other");

    use housecat_core::db::SegmentRepository;
    let segment_id = SegmentRepository::new(&w.db)
        .list_segments_by_file(&Uuid::parse_str(&file_id).unwrap())
        .unwrap()[0]
        .id;
    run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "count",
            "selector": "one",
            "text": "# lanterne",
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    run(
        &w,
        "segment_icu_branch_edit",
        json!({
            "segment_id": segment_id,
            "argument": "count",
            "selector": "other",
            "text": "# lanternes",
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();

    let out = w.dir.path().join("lanterns.fr.xlf");
    run(
        &w,
        "file_export",
        json!({ "file_id": file_id, "output_path": out }),
    )
    .unwrap();
    let written = std::fs::read_to_string(&out).unwrap();
    assert!(
        written.contains("{count, plural, one {# lanterne} other {# lanternes}}"),
        "{written}"
    );
    let target = housecat_core::core::icu::parse_icu(
        "{count, plural, one {# lanterne} other {# lanternes}}",
    );
    assert!(target.is_ok());
}
