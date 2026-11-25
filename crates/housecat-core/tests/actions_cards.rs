//! Journey H-19, "Keep a card for each character", through the action
//! registry: the same entry point the MCP server, the `do` subcommand and the
//! Slint window use.
//!
//! What is promised here: a dry run writes nothing (database or disk), a
//! repeat is safe, a refusal says what to do next, a save is a revision with
//! its note, and a card exported without having been edited is the imported
//! file byte for byte.

use base64::Engine;
use housecat_core::db::{Database, ProjectRepository};
use housecat_core::models::{LanguageCode, Project};
use housecat_core::parser::{embed_card_in_png, parse_card_json};
use housecat_core::services::actions;
use serde_json::{json, Map, Value};
use tempfile::TempDir;
use uuid::Uuid;

/// A V2 card as SillyTavern writes one: the fields mirrored at the top level
/// for V1 readers, four-space indentation, and things HouseCat has no field
/// for (`extensions`, a `character_book`, `talkativeness`, `fav`, an escape
/// and a number written the long way).
const MIKA: &str = r#"{
    "name": "Mika",
    "description": "Second-year. Sora's oldest friend.",
    "personality": "Brash, quick, teases Sora.",
    "mes_example": "<START>\n{{char}}: 考えすぎだって！",
    "fav": false,
    "talkativeness": "0.5",
    "spec": "chara_card_v2",
    "spec_version": "2.0",
    "data": {
        "name": "Mika",
        "description": "Second-year. Sora's oldest friend.",
        "personality": "Brash, quick, teases Sora.",
        "mes_example": "<START>\n{{char}}: 考えすぎだって！",
        "creator_notes": "café scenes only",
        "tags": ["lantern-street", "lead"],
        "extensions": {
            "depth_prompt": { "depth": 4, "prompt": "Stay terse.", "role": "system" },
            "world": "Lantern Street"
        },
        "character_book": {
            "name": "Lantern Street",
            "entries": [
                { "keys": ["Sora"], "content": "Mika's oldest friend.", "enabled": true, "insertion_order": 100 },
                { "keys": ["festival"], "content": "Held on the last night of summer.", "enabled": true, "insertion_order": 1.0e2 }
            ]
        },
        "x_studio_build": 7,
        "nickname": null
    }
}
"#;

struct World {
    dir: TempDir,
    db: std::sync::Arc<Database>,
    project_id: Uuid,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let db = std::sync::Arc::new(Database::new(dir.path().join("housecat.db")).unwrap());
    let project = Project::new(
        "Lantern Street".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        dir.path().join("project"),
    );
    std::fs::create_dir_all(dir.path().join("project")).unwrap();
    ProjectRepository::new(&db).create_project(&project).unwrap();
    World { dir, db, project_id: project.id }
}

impl World {
    fn file(&self, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn out(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(name)
    }

    fn import(&self, path: &std::path::Path) -> Value {
        run(self, "card_import", json!({ "project_id": self.project_id, "path": path })).unwrap()
    }
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn run(w: &World, id: &str, value: Value) -> Result<Value, actions::Failure> {
    actions::run(&w.db, id, &args(value), "test:local")
}

/// Every row of the tables a card action may write, as text.
fn dump(db: &Database) -> Vec<String> {
    let conn = db.get().unwrap();
    let mut out = Vec::new();
    for table in [
        "character_cards",
        "character_card_revisions",
        "project_character_cards",
        "characters",
        "character_phases",
        "character_aliases",
        "project_characters",
        "rework_requests",
        "asset_owner_events",
        "asset_versions",
        "operations",
    ] {
        let mut stmt = conn.prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2")).unwrap();
        let columns = stmt.column_count();
        let rows = stmt
            .query_map([], |row| {
                let mut cells = Vec::new();
                for index in 0..columns {
                    cells.push(format!("{:?}", row.get::<_, rusqlite::types::Value>(index)?));
                }
                Ok(format!("{table}: {}", cells.join("|")))
            })
            .unwrap();
        for row in rows {
            out.push(row.unwrap());
        }
    }
    out
}

fn files(w: &World) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(w.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

// ---------------------------------------------------------------------------
// A PNG card, built without a PNG library
// ---------------------------------------------------------------------------

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// The chunks of a PNG: type and data.
fn chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut at = 8;
    while at + 8 <= png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let kind = String::from_utf8_lossy(&png[at + 4..at + 8]).to_string();
        found.push((kind, png[at + 8..at + 8 + length].to_vec()));
        at += 12 + length;
    }
    found
}

fn is_card_chunk((kind, data): &(String, Vec<u8>)) -> bool {
    kind == "tEXt" && (data.starts_with(b"chara\0") || data.starts_with(b"ccv3\0"))
}

/// A card PNG as another tool would write one: an image, a comment, a
/// private chunk, and one `chara` chunk holding `card` in base64.
fn card_png(card: &str) -> Vec<u8> {
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    chunk(&mut png, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
    let mut comment = b"Comment\0".to_vec();
    comment.extend_from_slice(b"painted in a hurry");
    chunk(&mut png, b"tEXt", &comment);
    chunk(&mut png, b"IDAT", &[0x78, 0x9c, 0x63, 0x60, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01]);
    chunk(&mut png, b"vpAg", &[0, 0, 0, 1, 0, 0, 0, 1, 0]);
    let mut chara = b"chara\0".to_vec();
    chara.extend_from_slice(base64::engine::general_purpose::STANDARD.encode(card).as_bytes());
    chunk(&mut png, b"tEXt", &chara);
    chunk(&mut png, b"IEND", &[]);
    png
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

#[test]
fn the_card_actions_are_registered_as_the_reads_and_writes_they_are() {
    for (id, writes, palette) in [
        ("card_list", false, false),
        ("card_get", false, false),
        ("card_create", true, true),
        ("card_import", true, true),
        ("card_save", true, false),
        ("card_revision_list", false, false),
        ("card_revision_compare", false, false),
        ("card_export", true, false),
    ] {
        let spec = &actions::find(id).unwrap_or_else(|| panic!("{id} is not in the registry")).spec;
        assert_eq!(spec.writes, writes, "{id}");
        assert_eq!(spec.palette, palette, "{id}");
        assert_eq!(spec.journey, Some("H-19"), "{id}");
    }
}

#[test]
fn an_untouched_import_exports_byte_for_byte() {
    let w = world();
    let source = w.file("mika.json", MIKA.as_bytes());

    let imported = w.import(&source);
    assert_eq!(imported["changed"], true, "{imported}");
    assert_eq!(imported["name"], "Mika");
    assert_eq!(imported["revision"], 1);
    assert_eq!(imported["origin"], "json");
    assert_eq!(
        imported["kept"],
        json!(["extensions.depth_prompt", "extensions.world", "character_book (2 entries)", "2 unknown keys"])
    );
    let id = imported["id"].as_str().unwrap().to_string();

    let out = w.out("mika-out.json");
    let exported = run(&w, "card_export", json!({ "card_id": id, "output_path": out })).unwrap();
    assert_eq!(exported["fidelity"], "as_imported", "{exported}");
    assert_eq!(exported["changed"], true);
    assert_eq!(exported["path"], json!(out));
    assert_eq!(std::fs::read(&out).unwrap(), MIKA.as_bytes(), "the export is not the imported file");
    assert_eq!(std::fs::read(&source).unwrap(), MIKA.as_bytes(), "the import changed the source file");

    // The same export again writes the same bytes.
    let again = run(&w, "card_export", json!({ "card_id": id, "out": out })).unwrap();
    assert_eq!(again["changed"], false, "{again}");
}

#[test]
fn import_has_a_dry_run_is_safe_to_repeat_and_refuses_with_a_next_step() {
    let w = world();
    let source = w.file("mika.json", MIKA.as_bytes());
    let before = dump(&w.db);

    let preview =
        run(&w, "card_import", json!({ "project_id": w.project_id, "path": source, "dry_run": true })).unwrap();
    assert_eq!(preview["dry_run"], true);
    assert_eq!(preview["changed"], false);
    assert_eq!(preview["would_import"], true);
    assert_eq!(preview["id"], Value::Null);
    assert_eq!(preview["name"], "Mika");
    assert_eq!(dump(&w.db), before, "a dry run wrote to the database");

    let first = w.import(&source);
    let second = w.import(&source);
    assert_eq!(second["changed"], false, "{second}");
    assert_eq!(second["id"], first["id"]);
    let listed = run(&w, "card_list", json!({ "project_id": w.project_id })).unwrap();
    assert_eq!(listed["count"], 1, "{listed}");

    // The same bytes under another name are the same card; other bytes are not.
    let copy = w.file("copy.json", MIKA.as_bytes());
    assert_eq!(w.import(&copy)["id"], first["id"]);
    let other = w.file("sora.json", br#"{"name":"Sora","personality":"Quiet."}"#);
    let sora = w.import(&other);
    assert_eq!(sora["changed"], true);
    assert_ne!(sora["id"], first["id"]);

    for (path, error) in [
        (w.out("not-there.json"), "Could not read"),
        (w.file("list.json", b"[1,2]"), "Not a valid character card"),
        (w.file("nameless.json", br#"{"description":"x"}"#), "no name"),
        (w.file("binary.json", &[0xff, 0xfe, 0x00]), "UTF-8"),
        (w.file("plain.png", &card_png("")[..40]), "PNG"),
    ] {
        let state = dump(&w.db);
        let refused = run(&w, "card_import", json!({ "project_id": w.project_id, "path": path })).unwrap_err();
        assert!(refused.error.contains(error), "{refused}");
        assert!(!refused.next.is_empty(), "{refused}");
        assert_eq!(dump(&w.db), state, "a refused import wrote something");
    }
    let nobody = run(&w, "card_import", json!({ "project_id": Uuid::new_v4(), "path": source })).unwrap_err();
    assert!(nobody.next.contains("project_list"), "{nobody}");
}

#[test]
fn create_has_a_dry_run_and_is_safe_to_repeat() {
    let w = world();
    let before = dump(&w.db);
    let preview =
        run(&w, "card_create", json!({ "project_id": w.project_id, "name": "Sora", "dry_run": true })).unwrap();
    assert_eq!(preview["would_create"], true);
    assert_eq!(preview["changed"], false);
    assert_eq!(preview["id"], Value::Null);
    assert_eq!(dump(&w.db), before);

    let first = run(&w, "card_create", json!({ "project_id": w.project_id, "name": "Sora" })).unwrap();
    assert_eq!(first["changed"], true);
    assert_eq!(first["revision"], 1);
    assert_eq!(first["origin"], "created");
    assert_eq!(first["fields"]["name"], "Sora");
    let second = run(&w, "card_create", json!({ "project_id": w.project_id, "name": "Sora" })).unwrap();
    assert_eq!(second["changed"], false);
    assert_eq!(second["id"], first["id"]);

    let blank = run(&w, "card_create", json!({ "project_id": w.project_id, "name": "   " })).unwrap_err();
    assert!(blank.next.contains("`name`"), "{blank}");
}

#[test]
fn a_save_is_a_revision_with_its_note_and_nothing_changed_is_no_revision() {
    let w = world();
    let id = w.import(&w.file("mika.json", MIKA.as_bytes()))["id"].as_str().unwrap().to_string();
    let edit = json!({
        "card_id": id,
        "personality": "Brash, quick, teases Sora. Avoids keigo, uses じゃん.",
        "note": "Added: avoids keigo, uses じゃん.",
    });

    let before = dump(&w.db);
    let mut preview_args = edit.clone();
    preview_args["dry_run"] = json!(true);
    let preview = run(&w, "card_save", preview_args).unwrap();
    assert_eq!(preview["would_save"], true);
    assert_eq!(preview["changed"], false);
    assert_eq!(preview["revision"], 2);
    assert_eq!(preview["changed_fields"], json!(["personality"]));
    assert_eq!(dump(&w.db), before, "a dry run wrote to the database");

    let saved = run(&w, "card_save", edit.clone()).unwrap();
    assert_eq!(saved["changed"], true, "{saved}");
    assert_eq!(saved["revision"], 2);
    assert_eq!(saved["changed_fields"], json!(["personality"]));

    // The same call again changes nothing and makes no revision.
    let after_save = dump(&w.db);
    let again = run(&w, "card_save", edit).unwrap();
    assert_eq!(again["changed"], false, "{again}");
    assert_eq!(again["revision"], 2);
    assert_eq!(dump(&w.db), after_save);

    let revisions = run(&w, "card_revision_list", json!({ "card_id": id })).unwrap();
    assert_eq!(revisions["count"], 2);
    assert_eq!(revisions["revisions"][0]["revision"], 2);
    assert_eq!(revisions["revisions"][0]["note"], "Added: avoids keigo, uses じゃん.");
    assert_eq!(revisions["revisions"][1]["revision"], 1);
    assert_eq!(revisions["revisions"][1]["note"], Value::Null);

    let compared = run(&w, "card_revision_compare", json!({ "card_id": id, "from": 1, "to": 2 })).unwrap();
    assert_eq!(compared["count"], 1, "{compared}");
    assert_eq!(compared["differences"][0]["field"], "personality");
    assert_eq!(compared["differences"][0]["before"], "Brash, quick, teases Sora.");
    assert_eq!(compared["differences"][0]["after"], "Brash, quick, teases Sora. Avoids keigo, uses じゃん.");

    // What the card shows now, and that the unknown fields are still there.
    let card = run(&w, "card_get", json!({ "card_id": id })).unwrap();
    assert_eq!(card["fields"]["personality"], "Brash, quick, teases Sora. Avoids keigo, uses じゃん.");
    assert_eq!(card["fields"]["tags"], json!(["lantern-street", "lead"]));
    assert_eq!(card["kept"].as_array().unwrap().len(), 4);

    // Refusals.
    let no_revision = run(&w, "card_revision_compare", json!({ "card_id": id, "from": 1, "to": 7 })).unwrap_err();
    assert!(no_revision.next.contains("card_revision_list"), "{no_revision}");
    let no_card = run(&w, "card_save", json!({ "card_id": Uuid::new_v4(), "name": "X" })).unwrap_err();
    assert!(no_card.next.contains("card_list"), "{no_card}");
    let elsewhere =
        run(&w, "card_save", json!({ "card_id": id, "project_id": Uuid::new_v4(), "name": "X" })).unwrap_err();
    assert!(elsewhere.next.contains("project_id"), "{elsewhere}");
    let unknown = run(&w, "card_save", json!({ "card_id": id, "voice": "x" })).unwrap_err();
    assert!(unknown.next.starts_with("Use only:"), "{unknown}");
    assert_eq!(dump(&w.db), after_save, "a refused call wrote something");
}

#[test]
fn an_edited_card_exports_with_only_the_edit_and_every_unknown_field() {
    let w = world();
    let id = w.import(&w.file("mika.json", MIKA.as_bytes()))["id"].as_str().unwrap().to_string();
    run(&w, "card_save", json!({ "card_id": id, "personality": "Calm now.", "note": "calmer" })).unwrap();

    let out = w.out("edited.json");
    let on_disk = files(&w);
    let state = dump(&w.db);
    let preview =
        run(&w, "card_export", json!({ "card_id": id, "output_path": out, "dry_run": true })).unwrap();
    assert_eq!(preview["would_export"], true);
    assert_eq!(preview["fidelity"], "edited_in_place");
    assert_eq!(preview["changed"], false);
    assert_eq!(files(&w), on_disk, "a dry run wrote a file");
    assert_eq!(dump(&w.db), state);

    let exported = run(&w, "card_export", json!({ "card_id": id, "output_path": out })).unwrap();
    assert_eq!(exported["fidelity"], "edited_in_place", "{exported}");
    assert_eq!(exported["as_imported"], false);
    let text = std::fs::read_to_string(&out).unwrap();
    // The imported text with the one value replaced, in `data` and in its
    // top-level copy; every other byte as the other tool wrote it.
    assert_eq!(text, MIKA.replace("\"Brash, quick, teases Sora.\"", "\"Calm now.\""));
    assert!(!text.contains("housecat"));

    // And as values: only `personality` differs from the source.
    let (was, now): (Value, Value) = (serde_json::from_str(MIKA).unwrap(), serde_json::from_str(&text).unwrap());
    let mut expected = was.clone();
    expected["personality"] = json!("Calm now.");
    expected["data"]["personality"] = json!("Calm now.");
    assert_eq!(now, expected);
    assert_eq!(parse_card_json(&text).unwrap().extra["x_studio_build"], 7);

    // Putting the text back is the imported file again, byte for byte.
    run(&w, "card_save", json!({ "card_id": id, "personality": "Brash, quick, teases Sora." })).unwrap();
    let back = run(&w, "card_export", json!({ "card_id": id, "output_path": out })).unwrap();
    assert_eq!(back["fidelity"], "as_imported");
    assert_eq!(std::fs::read(&out).unwrap(), MIKA.as_bytes());

    let unknown_format =
        run(&w, "card_export", json!({ "card_id": id, "output_path": out, "format": "yaml" })).unwrap_err();
    assert!(unknown_format.next.contains("`json` or `png`"), "{unknown_format}");
    let no_avatar =
        run(&w, "card_export", json!({ "card_id": id, "output_path": w.out("mika.png") })).unwrap_err();
    assert!(no_avatar.next.contains("json"), "{no_avatar}");
    assert!(!w.out("mika.png").exists(), "a refused export wrote a file");
    let nowhere = run(
        &w,
        "card_export",
        json!({ "card_id": id, "output_path": w.out("no-such-folder").join("mika.json") }),
    )
    .unwrap_err();
    assert!(nowhere.next.contains("output_path"), "{nowhere}");
}

#[test]
fn a_png_card_keeps_its_image_chunks() {
    let w = world();
    let source_bytes = card_png(MIKA);
    let source = w.file("mika.png", &source_bytes);

    let imported = w.import(&source);
    assert_eq!(imported["origin"], "png", "{imported}");
    assert_eq!(imported["name"], "Mika");
    assert_eq!(imported["avatar_path"], json!(source));
    let id = imported["id"].as_str().unwrap().to_string();
    assert_eq!(w.import(&source)["changed"], false);

    // Not edited: the PNG that came in, byte for byte.
    let out = w.out("out.png");
    let exported = run(&w, "card_export", json!({ "card_id": id, "output_path": out })).unwrap();
    assert_eq!(exported["format"], "png");
    assert_eq!(exported["fidelity"], "as_imported", "{exported}");
    assert_eq!(std::fs::read(&out).unwrap(), source_bytes);

    // Edited: the card chunks are rewritten, every other chunk is the same
    // bytes in the same order, and the card reads back with the edit and the
    // unknown fields.
    run(&w, "card_save", json!({ "card_id": id, "description": "Third-year now." })).unwrap();
    let edited = run(&w, "card_export", json!({ "card_id": id, "output_path": out })).unwrap();
    assert_eq!(edited["fidelity"], "image_kept", "{edited}");
    let written = std::fs::read(&out).unwrap();
    let image = |png: &[u8]| -> Vec<(String, Vec<u8>)> {
        chunks(png).into_iter().filter(|chunk| !is_card_chunk(chunk)).collect()
    };
    assert_eq!(image(&written), image(&source_bytes));
    assert_eq!(
        image(&written).iter().map(|(kind, _)| kind.as_str()).collect::<Vec<_>>(),
        ["IHDR", "tEXt", "IDAT", "vpAg", "IEND"]
    );
    let held = housecat_core::parser::extract_card_from_png(&written).unwrap();
    assert_eq!(held.description, "Third-year now.");
    assert_eq!(held.personality, "Brash, quick, teases Sora.");
    assert_eq!(held.extensions["depth_prompt"]["prompt"], "Stay terse.");
    assert_eq!(held.extra["character_book"]["entries"].as_array().unwrap().len(), 2);
    assert!(!held.extensions.contains_key("housecat"));
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes, "the export changed the avatar file");

    // A PNG card written as JSON is HouseCat's layout: the values, not the bytes.
    let as_json = run(&w, "card_export", json!({ "card_id": id, "output_path": w.out("from-png.json") })).unwrap();
    assert_eq!(as_json["fidelity"], "housecat_layout");

    // The avatar gone: refused, with what to do.
    std::fs::remove_file(&source).unwrap();
    let gone = run(&w, "card_export", json!({ "card_id": id, "output_path": out })).unwrap_err();
    assert!(gone.next.contains("json"), "{gone}");

    // `embed_card_in_png` is what the fixture's own card went through.
    assert!(embed_card_in_png(&source_bytes, &parse_card_json(MIKA).unwrap()).is_ok());
}

/// Journey H-20 through the registry: a speaker tag mapped to a card is a
/// project alias of the card's narrative character; the mapping persists, a
/// dry run writes nothing, a repeat is `changed: false`, nothing edits a
/// line, and a refusal says what to do next.
#[test]
fn a_speaker_maps_to_a_card_through_an_alias_and_the_mapping_persists() {
    let w = world();
    let card = run(&w, "card_create", json!({ "project_id": w.project_id, "name": "Sora" })).unwrap();
    let card_id = card["id"].as_str().unwrap().to_string();
    assert!(card["character_id"].is_string(), "a new card is the sheet of a character: {card}");
    let lines = |db: &Database| -> Vec<String> {
        let conn = db.get().unwrap();
        let mut stmt = conn.prepare("SELECT id, target, modified_at FROM segments ORDER BY id").unwrap();
        stmt.query_map([], |r| Ok(format!("{}|{}|{}", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let before_lines = lines(&w.db);
    let before = dump(&w.db);

    let preview = run(
        &w,
        "speaker_map",
        json!({ "project_id": w.project_id, "speaker": "SORA", "card_id": card_id, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(preview["would_change"], true);
    assert_eq!(dump(&w.db), before, "a dry run wrote");

    let mapped = run(&w, "speaker_map", json!({ "project_id": w.project_id, "speaker": "SORA", "card_id": card_id })).unwrap();
    assert_eq!(mapped["changed"], true);
    assert_eq!(mapped["resolved_card_id"], json!(card_id));
    assert_eq!(mapped["character_id"], card["character_id"]);
    let again = run(&w, "speaker_map", json!({ "project_id": w.project_id, "speaker": "sora", "card_id": card_id })).unwrap();
    assert_eq!(again["changed"], false, "the same tag, normalized, is already mapped");
    assert_eq!(lines(&w.db), before_lines, "mapping a speaker edited a line");

    // The mapping persists: a fresh open of the same database still has it.
    let reopened = std::sync::Arc::new(Database::new(w.dir.path().join("housecat.db")).unwrap());
    let alias: (String, String) = reopened
        .get()
        .unwrap()
        .query_row(
            "SELECT character_id, project_id FROM character_aliases WHERE alias_normalized = 'sora'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(json!(alias.0), card["character_id"]);
    assert_eq!(alias.1, w.project_id.to_string());

    let stranger = run(
        &w,
        "speaker_map",
        json!({ "project_id": w.project_id, "speaker": "SORA", "card_id": Uuid::new_v4() }),
    )
    .unwrap_err();
    assert!(stranger.next.contains("card_list"), "{stranger}");

    let unmapped = run(&w, "speaker_unmap", json!({ "project_id": w.project_id, "speaker": "Sora" })).unwrap();
    assert_eq!(unmapped["changed"], true);
    assert_eq!(unmapped["still_resolves_to_character_id"], Value::Null);
    let twice = run(&w, "speaker_unmap", json!({ "project_id": w.project_id, "speaker": "Sora" })).unwrap();
    assert_eq!(twice["changed"], false);
}

#[test]
fn the_schema_report_is_reachable_and_read_only() {
    let w = world();
    let before = dump(&w.db);
    let report = run(&w, "schema_report", json!({})).unwrap();
    assert_eq!(report["schema_version"], 11);
    assert_eq!(report["one_way"], true);
    assert_eq!(report["ran"], true);
    assert_eq!(report["from_version"], 0, "a new database ran the step with nothing to convert");
    assert!(report["text"].as_str().unwrap().contains("one-way"));
    assert!(!actions::find("schema_report").unwrap().spec.writes);
    assert_eq!(dump(&w.db), before);
}
