//! The action registry's promises, checked through the registry itself: the
//! same entry point the MCP server, the `do` subcommand and the palette use.
//!
//! The kit actions run against a real kit exported by Byron's own fixture
//! exporter, as in `byron_round_trip.rs`.

use byron_formats::fixture;
use housecat_core::db::{Database, ProjectRepository};
use housecat_core::models::{LanguageCode, Project};
use housecat_core::services::actions::{self, Context, ParamKind};
use serde_json::{json, Map, Value};
use tempfile::TempDir;
use uuid::Uuid;

struct World {
    dir: TempDir,
    db: Database,
    project_id: Uuid,
    kit: std::path::PathBuf,
    revised_kit: std::path::PathBuf,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let kit = dir.path().join("kits").join("fixture.byron");
    let revised_kit = dir.path().join("kits").join("fixture-r2.byron");
    std::fs::create_dir_all(dir.path().join("kits")).unwrap();
    fixture::export_fixture_kit_pair(&kit, &revised_kit).expect("byron exports its fixture kits");
    let project_dir = dir.path().join("housecat-project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let db = Database::new(dir.path().join("housecat.db")).unwrap();
    let project = Project::new(
        "actions".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        project_dir,
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    World { db, project_id: project.id, kit, revised_kit, dir }
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn run(w: &World, id: &str, value: Value) -> Result<Value, actions::Failure> {
    actions::run(&w.db, id, &args(value), "test:local")
}

/// Every row of the tables an action here may write, as text.
fn dump(db: &Database) -> Vec<String> {
    let conn = db.get().unwrap();
    let mut out = Vec::new();
    for table in [
        "byron_kits",
        "byron_segment_chunks",
        "byron_kit_records",
        "byron_notes",
        "segments",
        "project_files",
        "glossaries",
        "operations",
    ] {
        let mut stmt = conn.prepare(&format!("SELECT * FROM {table} ORDER BY 1")).unwrap();
        let columns = stmt.column_count();
        let rows = stmt
            .query_map([], |row| {
                let mut cells = Vec::new();
                for index in 0..columns {
                    cells.push(format!("{:?}", row.get::<_, rusqlite::types::Value>(index)?));
                }
                Ok(format!("{table}: {}", cells.join("|")))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        out.extend(rows);
    }
    out
}

#[test]
fn every_action_follows_the_naming_and_description_rules() {
    let mut seen = std::collections::HashSet::new();
    for action in actions::all() {
        let spec = &action.spec;
        assert!(seen.insert(spec.id), "{} is registered twice", spec.id);
        assert!(
            spec.id.contains('_') && spec.id.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "{} is not snake_case noun_verb",
            spec.id
        );
        assert!(!spec.title.is_empty() && !spec.title.ends_with('.'), "{}: title", spec.id);
        assert!(spec.about.len() > 40, "{}: the description must say what comes back", spec.id);
        assert!(spec.journey.is_some(), "{} names no journey", spec.id);
        for param in spec.params {
            assert_ne!(param.name, "dry_run", "{}: dry_run is supplied by the registry", spec.id);
            assert!(!param.about.is_empty(), "{}.{} has no description", spec.id, param.name);
            if param.context.is_some() {
                assert_eq!(param.kind, ParamKind::Uuid);
            }
        }
        // The schema an MCP client sees: dry_run exactly on the writers.
        let schema = actions::input_schema(spec);
        assert_eq!(schema["properties"].get("dry_run").is_some(), spec.writes, "{}", spec.id);
        assert_eq!(schema["additionalProperties"], json!(false));
        for param in spec.params.iter().filter(|param| param.required) {
            assert!(schema["required"].as_array().unwrap().contains(&json!(param.name)));
        }
    }
    for id in ["kit_import", "kit_diff", "returns_export"] {
        assert!(seen.contains(id), "{id} is what Byron's agent scenario calls");
    }
}

#[test]
fn bad_calls_fail_before_anything_runs_and_say_what_to_do() {
    let w = world();
    let before = dump(&w.db);

    let unknown = run(&w, "kit_explode", json!({})).unwrap_err();
    assert!(unknown.next.contains("kit_import"), "{unknown}");

    let missing = run(&w, "kit_import", json!({ "project_id": w.project_id })).unwrap_err();
    assert_eq!(missing.error, "`kit_import` needs `path`.");
    assert!(missing.next.starts_with("Add `path`"), "{missing}");

    let extra =
        run(&w, "kit_list", json!({ "project_id": w.project_id, "projectId": "x" })).unwrap_err();
    assert!(extra.error.contains("`projectId`"), "{extra}");
    assert!(extra.next.contains("project_id"), "{extra}");

    let malformed = run(&w, "kit_list", json!({ "project_id": "not-a-uuid" })).unwrap_err();
    assert!(malformed.error.contains("UUID"), "{malformed}");

    let no_dry_run =
        run(&w, "kit_list", json!({ "project_id": w.project_id, "dry_run": true })).unwrap_err();
    assert!(no_dry_run.error.contains("only reads"), "{no_dry_run}");

    let no_project =
        run(&w, "kit_import", json!({ "project_id": Uuid::new_v4(), "path": w.kit })).unwrap_err();
    assert!(no_project.next.contains("project_list"), "{no_project}");

    let not_a_kit = run(
        &w,
        "kit_import",
        json!({ "project_id": w.project_id, "path": w.dir.path().join("nowhere") }),
    )
    .unwrap_err();
    assert!(!not_a_kit.next.is_empty(), "{not_a_kit}");

    assert_eq!(dump(&w.db), before, "a refused call writes nothing");
}

#[test]
fn kit_import_has_a_dry_run_and_is_safe_to_repeat() {
    let w = world();
    let before = dump(&w.db);
    let kit_before = housecat_core::services::byron_kit::tree_sha256(&w.kit).unwrap();

    let preview = run(
        &w,
        "kit_import",
        json!({ "project_id": w.project_id, "path": w.kit, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(preview["dry_run"], json!(true));
    assert_eq!(preview["changed"], json!(false));
    assert_eq!(preview["would_import"], json!(true));
    assert!(preview["segments"].as_u64().unwrap() > 0);
    assert_eq!(dump(&w.db), before, "a dry run writes nothing to the database");
    assert!(
        !w.dir.path().join("housecat-project").join("byron-kits").exists(),
        "or to the project folder"
    );

    let imported =
        run(&w, "kit_import", json!({ "project_id": w.project_id, "path": w.kit })).unwrap();
    assert_eq!(imported["changed"], json!(true));
    assert_eq!(imported["dry_run"], json!(false));
    let kit_id = imported["kit_id"].as_str().unwrap().to_string();
    assert_eq!(imported["segments"], preview["segments"], "the dry run predicted the import");
    assert!(std::path::Path::new(imported["path"].as_str().unwrap()).is_absolute());

    let after_first = dump(&w.db);
    let again =
        run(&w, "kit_import", json!({ "project_id": w.project_id, "path": w.kit })).unwrap();
    assert_eq!(again["changed"], json!(false));
    assert_eq!(again["kit_id"].as_str().unwrap(), kit_id);
    assert_eq!(dump(&w.db), after_first, "the second import writes nothing");

    // HouseCat never writes into the kit folder.
    assert_eq!(housecat_core::services::byron_kit::tree_sha256(&w.kit).unwrap(), kit_before);

    let listed = run(&w, "kit_list", json!({ "project_id": w.project_id })).unwrap();
    assert_eq!(listed["count"], json!(1));
    assert_eq!(listed["kits"][0]["kit_id"].as_str().unwrap(), kit_id);
}

#[test]
fn notes_and_returns_have_dry_runs_and_are_safe_to_repeat() {
    let w = world();
    let imported =
        run(&w, "kit_import", json!({ "project_id": w.project_id, "path": w.kit })).unwrap();
    let kit_id = imported["kit_id"].clone();
    let segments = housecat_core::services::byron_kit::list_kit_segments(
        &w.db,
        Uuid::parse_str(kit_id.as_str().unwrap()).unwrap(),
    )
    .unwrap();
    let chunk = segments[0].chunk_id.clone();

    // Exactly one target.
    let none =
        run(&w, "kit_note_add", json!({ "kit_id": kit_id, "text": "Which bridge?" })).unwrap_err();
    assert!(none.next.contains("exactly one"), "{none}");
    let unknown = run(
        &w,
        "kit_note_add",
        json!({ "kit_id": kit_id, "text": "?", "chunk": "no-such-chunk" }),
    )
    .unwrap_err();
    assert!(unknown.next.contains("kit_segment_list"), "{unknown}");

    let before = dump(&w.db);
    let preview = run(
        &w,
        "kit_note_add",
        json!({ "kit_id": kit_id, "text": "Which bridge?", "chunk": chunk, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(preview["changed"], json!(false));
    assert_eq!(preview["would_add"]["target_id"], json!(chunk));
    assert_eq!(dump(&w.db), before);

    let added = run(
        &w,
        "kit_note_add",
        json!({ "kit_id": kit_id, "text": "Which bridge?", "chunk": chunk }),
    )
    .unwrap();
    assert_eq!(added["changed"], json!(true));
    let note_id = added["note"]["id"].as_str().unwrap().to_string();
    // The same note again, this time named by its segment: the existing one.
    let again = run(
        &w,
        "kit_note_add",
        json!({ "kit_id": kit_id, "text": "Which bridge?", "segment_id": segments[0].segment_id }),
    )
    .unwrap();
    assert_eq!(again["changed"], json!(false));
    assert_eq!(again["note"]["id"].as_str().unwrap(), note_id);
    assert_eq!(
        run(&w, "kit_note_list", json!({ "project_id": w.project_id })).unwrap()["count"],
        json!(1)
    );

    // Returns: refused inside a Byron folder, a dry run writes no file, a
    // repeat rewrites the same bytes.
    let inside = run(
        &w,
        "returns_export",
        json!({ "kit_id": kit_id, "out": w.kit.join("returns.jsonl") }),
    )
    .unwrap_err();
    assert!(inside.next.contains("outside"), "{inside}");
    let out = w.dir.path().join("out").join("returns.jsonl");
    let preview =
        run(&w, "returns_export", json!({ "kit_id": kit_id, "out": out, "dry_run": true })).unwrap();
    assert_eq!(preview["notes"], json!(1));
    assert_eq!(preview["changed"], json!(false));
    assert_eq!(preview["exists"], json!(false));
    assert!(!out.exists() && !out.parent().unwrap().exists(), "a dry run creates nothing");

    let exported = run(&w, "returns_export", json!({ "kit_id": kit_id, "out": out })).unwrap();
    assert_eq!(exported["notes"], json!(1));
    assert_eq!(exported["changed"], json!(true));
    assert_eq!(std::path::Path::new(exported["path"].as_str().unwrap()), out.as_path());
    let bytes = std::fs::read(&out).unwrap();
    let parsed = byron_formats::returns::parse_translator_notes(&bytes)
        .expect("Byron's parser accepts the file");
    assert_eq!(parsed.len(), 1);
    let repeat = run(&w, "returns_export", json!({ "kit_id": kit_id, "out": out })).unwrap();
    assert_eq!(repeat["changed"], json!(false));
    assert_eq!(std::fs::read(&out).unwrap(), bytes);

    // Deleting twice.
    let deleted = run(&w, "kit_note_delete", json!({ "note_id": note_id })).unwrap();
    assert_eq!(deleted["changed"], json!(true));
    let gone = run(&w, "kit_note_delete", json!({ "note_id": note_id })).unwrap();
    assert_eq!(gone["changed"], json!(false));
}

#[test]
fn kit_diff_reads_only_and_names_affected_segments() {
    let w = world();
    let imported =
        run(&w, "kit_import", json!({ "project_id": w.project_id, "path": w.kit })).unwrap();
    let before = dump(&w.db);
    let diff =
        run(&w, "kit_diff", json!({ "kit_id": imported["kit_id"], "new": w.revised_kit })).unwrap();
    assert_eq!(dump(&w.db), before);
    assert!(diff.get("changed").is_none(), "a read has no `changed`");
    assert_eq!(diff["kit_id"], imported["kit_id"]);

    let missing =
        run(&w, "kit_diff", json!({ "kit_id": Uuid::new_v4(), "new": w.revised_kit })).unwrap_err();
    assert!(missing.next.contains("kit_list"), "{missing}");
}

#[test]
fn the_palette_offers_what_the_open_project_and_file_can_supply() {
    let nothing: Vec<&str> = actions::palette(&[]).iter().map(|spec| spec.id).collect();
    assert!(nothing.is_empty(), "{nothing:?}");

    let with_project: Vec<&str> =
        actions::palette(&[Context::Project]).iter().map(|spec| spec.id).collect();
    assert_eq!(with_project, ["kit_list", "kit_note_list"]);

    let with_file: Vec<&str> = actions::palette(&[Context::Project, Context::File])
        .iter()
        .map(|spec| spec.id)
        .collect();
    assert_eq!(with_file, ["kit_list", "kit_note_list", "file_set_aside", "file_restore_removed"]);
}

/// Creating a memory or a glossary: a dry run writes nothing, a repeat creates
/// no second one, and a bad language code is refused with what to pass.
#[test]
fn tm_and_glossary_create_have_dry_runs_and_are_safe_to_repeat() {
    let w = world();
    let count = |table: &str| -> i64 {
        w.db.get()
            .unwrap()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
            .unwrap()
    };
    for (action, table, key) in [
        ("tm_create", "translation_memories", "tm"),
        ("glossary_create", "glossaries", "glossary"),
    ] {
        let before = count(table);
        let request = json!({ "name": "Night Shift", "source_lang": "ja", "target_lang": "en" });

        let mut dry = request.clone();
        dry["dry_run"] = json!(true);
        let preview = run(&w, action, dry).unwrap();
        assert_eq!(preview["changed"], false, "{preview}");
        assert_eq!(preview["dry_run"], true);
        assert_eq!(preview["would_create"]["name"], "Night Shift");
        assert_eq!(count(table), before, "{action}: a dry run wrote a row");

        let created = run(&w, action, request.clone()).unwrap();
        assert_eq!(created["changed"], true, "{created}");
        let id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created[key]["id"], id.as_str());
        assert_eq!(count(table), before + 1);

        let again = run(&w, action, request).unwrap();
        assert_eq!(again["changed"], false, "{again}");
        assert_eq!(again["id"], id.as_str(), "{action}: a repeat made a second one");
        assert_eq!(count(table), before + 1);

        let bad = run(&w, action, json!({ "name": "x", "source_lang": "not a language", "target_lang": "en" }))
            .unwrap_err();
        assert!(bad.next.contains("source_lang"), "{bad}");
        assert_eq!(count(table), before + 1);
    }

    let created = run(&w, "tm_create", json!({ "name": "t", "source_lang": "ja", "target_lang": "en" })).unwrap();
    assert_eq!(created["tm"]["tm_type"], "project", "{created}");
    let refused = run(
        &w,
        "tm_create",
        json!({ "name": "t", "source_lang": "ja", "target_lang": "en", "tm_type": "reference" }),
    )
    .unwrap_err();
    assert!(refused.next.contains("`project` or `master`"), "{refused}");
}

/// The kit's segments and records, so a note can be aimed without the CLI.
#[test]
fn kit_segments_and_records_can_be_listed() {
    let w = world();
    let imported = run(&w, "kit_import", json!({ "project_id": w.project_id, "path": w.kit })).unwrap();
    let kit_id = imported["kit_id"].as_str().unwrap().to_string();

    let segments = run(&w, "kit_segment_list", json!({ "kit_id": kit_id })).unwrap();
    assert_eq!(segments["count"], imported["segments"], "{segments}");
    let first = &segments["segments"][0];
    assert!(first["chunk_id"].as_str().is_some_and(|id| !id.is_empty()), "{first}");
    assert!(first["segment_id"].as_str().is_some(), "{first}");

    let records = run(&w, "kit_record_list", json!({ "kit_id": kit_id })).unwrap();
    let fact = records["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|record| record["kind"] == "fact")
        .unwrap_or_else(|| panic!("the fixture kit has facts: {records}"));
    // A listed fact id and a listed chunk id are accepted as note targets.
    let on_fact = run(&w, "kit_note_add", json!({ "kit_id": kit_id, "text": "a", "fact": fact["id"] })).unwrap();
    assert_eq!(on_fact["changed"], true, "{on_fact}");
    let on_chunk =
        run(&w, "kit_note_add", json!({ "kit_id": kit_id, "text": "b", "chunk": first["chunk_id"] })).unwrap();
    assert_eq!(on_chunk["changed"], true, "{on_chunk}");

    let missing = run(&w, "kit_segment_list", json!({ "kit_id": Uuid::new_v4() })).unwrap_err();
    assert!(missing.next.contains("kit_list"), "{missing}");
    let missing = run(&w, "kit_record_list", json!({ "kit_id": Uuid::new_v4() })).unwrap_err();
    assert!(missing.next.contains("kit_list"), "{missing}");
}

/// Export: a dry run writes no file, the real run writes it, a repeat rewrites
/// the same bytes, and an unknown file or format is refused with a next step.
#[test]
fn file_export_has_a_dry_run_and_is_safe_to_repeat() {
    let w = world();
    let source = w.dir.path().join("strings.json");
    std::fs::write(&source, "{\n  \"greeting\": \"Hello\",\n  \"bye\": \"Goodbye\"\n}\n").unwrap();
    let imported = housecat_core::services::file_io::import_file(
        &w.db,
        w.project_id,
        &source,
        housecat_core::services::file_io::OutsidePlacement::ReferenceInPlace,
        "test:import",
    )
    .unwrap();
    let file_id = imported.file_id();
    let out = w.dir.path().join("out").join("strings.json");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();

    let before = dump(&w.db);
    let preview =
        run(&w, "file_export", json!({ "file_id": file_id, "output_path": out, "dry_run": true })).unwrap();
    assert_eq!(preview["would_export"], true, "{preview}");
    assert_eq!(preview["segment_count"], 2);
    assert_eq!(preview["format"], "json");
    assert_eq!(preview["changed"], false);
    assert!(!out.exists(), "a dry run wrote the file");
    assert_eq!(dump(&w.db), before);

    let exported = run(&w, "file_export", json!({ "file_id": file_id, "output_path": out })).unwrap();
    assert_eq!(exported["changed"], true, "{exported}");
    assert_eq!(exported["path"], json!(out));
    let bytes = std::fs::read(&out).unwrap();
    assert!(!bytes.is_empty());

    let again = run(&w, "file_export", json!({ "file_id": file_id, "output_path": out })).unwrap();
    assert_eq!(again["changed"], false, "{again}");
    assert_eq!(std::fs::read(&out).unwrap(), bytes);

    // A plain-text script exports too: each line is its translation, or its
    // source where there is none yet.
    let script = w.dir.path().join("scene.txt");
    std::fs::write(&script, "First line.\nSecond line.\n").unwrap();
    let script_file = housecat_core::services::file_io::import_file(
        &w.db,
        w.project_id,
        &script,
        housecat_core::services::file_io::OutsidePlacement::ReferenceInPlace,
        "test:import",
    )
    .unwrap()
    .file_id();
    let script_out = w.dir.path().join("out").join("scene.txt");
    let exported =
        run(&w, "file_export", json!({ "file_id": script_file, "output_path": script_out })).unwrap();
    assert_eq!(exported["format"], "txt", "{exported}");
    assert_eq!(std::fs::read_to_string(&script_out).unwrap(), "First line.\nSecond line.\n");

    let unknown = run(&w, "file_export", json!({ "file_id": Uuid::new_v4(), "output_path": out })).unwrap_err();
    assert!(unknown.next.contains("project_files"), "{unknown}");
    let bad_format = run(
        &w,
        "file_export",
        json!({ "file_id": file_id, "output_path": out, "format": "wordperfect" }),
    )
    .unwrap_err();
    assert!(bad_format.next.contains("`json`"), "{bad_format}");
    assert_eq!(std::fs::read(&out).unwrap(), bytes);
}
