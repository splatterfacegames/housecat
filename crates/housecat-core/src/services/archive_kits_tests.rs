//! Byron kits in the project archive (journey H-29, "back up and restore on
//! another machine"). A project that holds an imported kit is archived with
//! the four kit tables and restored with every kit row; a project without one
//! is still the 35-table archive it always was. The kit under test is a real one,
//! written by Byron's own fixture exporter, and "another machine" is a fresh
//! database in another directory. Assertions read `SELECT *` dumps, member
//! listings and the kit service's own reports, never the archive code's view
//! of itself.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use byron_formats::fixture;
use uuid::Uuid;

use super::archive_tests::{edit_table_rows, err_string, raw_members, tamper, workspace, Workspace};
use super::*;
use crate::db::archive_store::archive_store_tests::{dump, insert_project, listing};
use crate::db::archive_store::OwnerTable;
use crate::db::project_archive_v3::{
    peek_format, read_archive, ARCHIVE_LIMITS, KIT_TABLES, MANIFEST_MEMBER, TABLE_ORDER, TABLE_ORDER_KITS,
};
use crate::db::{GlossaryRepository, ProjectRepository, SegmentRepository};
use crate::models::{LanguageCode, Project, SegmentStatus};
use crate::services::assets::{AssetProducers, OwnerRef};
use crate::services::byron_kit::{self, ByronKitError, NoteTarget};

type Dump = Vec<BTreeMap<String, String>>;

/// The 35 tables, written out here rather than read from the codec: these
/// are the member names an archive without kits had before kits were
/// carried, and must go on having.
const FORMAT_3_TABLES: [&str; 35] = [
    "translation_memories",
    "translation_units",
    "glossaries",
    "glossary_entries",
    "projects",
    "project_files",
    "segments",
    "clients",
    "voice_profiles",
    "character_cards",
    "project_character_cards",
    "character_card_revisions",
    "speaker_card_links",
    "rework_requests",
    "style_references",
    "project_tm_links",
    "project_glossary_links",
    "characters",
    "character_phases",
    "character_aliases",
    "project_characters",
    "character_phase_boundaries",
    "translation_prompts",
    "segment_revisions",
    "operations",
    "operation_changes",
    "edit_drafts",
    "operation_dispatches",
    "operation_dispatch_legacy",
    "preserved_documents",
    "asset_versions",
    "operation_project_provenance",
    "draft_source_contexts",
    "asset_owner_events",
    "asset_retention_references",
];

// ---------------------------------------------------------------------------
// Fixture: a project with an imported kit, a delivered segment and two notes
// ---------------------------------------------------------------------------

struct KitWorld {
    ws: Workspace,
    project: Uuid,
    kit: PathBuf,
    revised: PathBuf,
    kit_id: Uuid,
    /// The scene-1 segment, delivered; scene 2's is left untranslated.
    delivered: Uuid,
    undelivered: Uuid,
    fact_note: String,
    chunk_note: String,
}

fn create_project(ws: &Workspace, name: &str) -> Uuid {
    let root = ws.dir.path().join(name);
    std::fs::create_dir_all(&root).unwrap();
    let project = Project::new(
        name.into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        root,
    );
    ProjectRepository::new(&ws.db).create_project(&project).unwrap();
    project.id
}

/// The archive publishes a project only when every file has an adopted
/// current source generation. `import_kit` copies the scenes into the
/// project and records the files; adopting them is the same separate step
/// it is for every other imported file.
fn adopt_project_files(ws: &Workspace, project: Uuid) {
    let repo = ProjectRepository::new(&ws.db);
    let root = repo.get_project(&project).unwrap().unwrap().path;
    let producers = AssetProducers::new(&ws.db, &ws.store);
    for file in repo.list_files(&project).unwrap() {
        let bytes = std::fs::read(root.join(&file.relative_path)).unwrap();
        producers
            .adopt(OwnerRef { table: OwnerTable::ProjectFiles, id: file.id }, Some(&bytes))
            .expect("the kit scene adopts its source generation");
    }
}

fn kit_world() -> KitWorld {
    let ws = workspace();
    let kits = ws.dir.path().join("kits");
    std::fs::create_dir_all(&kits).unwrap();
    let kit = kits.join("fixture.byron");
    let revised = kits.join("fixture-r2.byron");
    fixture::export_fixture_kit_pair(&kit, &revised).expect("byron exports its fixture kits");
    let project = create_project(&ws, "housecat-project");
    let report = byron_kit::import_kit(&ws.db, project, &kit).expect("import");
    adopt_project_files(&ws, project);

    let segments = byron_kit::list_kit_segments(&ws.db, report.kit_id).unwrap();
    let delivered = segments.iter().find(|s| s.scene_id == fixture::SCENE_1).unwrap().segment_id;
    let undelivered = segments.iter().find(|s| s.scene_id == fixture::SCENE_2).unwrap().segment_id;
    ws.db
        .get()
        .unwrap()
        .execute(
            "UPDATE segments SET target = 'ミラは士官候補生だった。', target_present = 1 WHERE id = ?1",
            [delivered.to_string()],
        )
        .unwrap();
    SegmentRepository::new(&ws.db).update_segment_status(&delivered, SegmentStatus::Translated).unwrap();

    let fact_note = byron_kit::add_note(&ws.db, report.kit_id, &NoteTarget::Fact(fixture::FACT_RANK.into()), "Is this rank formal?")
        .unwrap()
        .id;
    let chunk_note = byron_kit::add_note(&ws.db, report.kit_id, &NoteTarget::Segment(undelivered), "Which bridge?")
        .unwrap()
        .id;
    KitWorld { ws, project, kit, revised, kit_id: report.kit_id, delivered, undelivered, fact_note, chunk_note }
}

fn kit_rows(db: &Database) -> BTreeMap<String, Dump> {
    let conn = db.get().unwrap();
    KIT_TABLES
        .iter()
        .map(|table| {
            let mut rows = dump(&conn, table);
            rows.sort();
            (table.to_string(), rows)
        })
        .collect()
}

/// Everything the kit service reports for a kit, the bytes of its returns
/// file, and the four tables as SQLite holds them.
#[derive(Debug, PartialEq)]
struct KitState {
    kits: serde_json::Value,
    segments: serde_json::Value,
    records: serde_json::Value,
    notes: serde_json::Value,
    snapshot: serde_json::Value,
    returns: Vec<u8>,
    rows: BTreeMap<String, Dump>,
}

fn kit_state(db: &Database, project: Uuid, kit_id: Uuid, returns_to: &Path) -> KitState {
    assert!(!returns_to.exists());
    byron_kit::export_translator_returns(db, kit_id, returns_to).expect("returns export");
    KitState {
        kits: serde_json::to_value(byron_kit::list_kits(db, project).unwrap()).unwrap(),
        segments: serde_json::to_value(byron_kit::list_kit_segments(db, kit_id).unwrap()).unwrap(),
        records: serde_json::to_value(byron_kit::list_kit_records(db, kit_id).unwrap()).unwrap(),
        notes: serde_json::to_value(byron_kit::list_notes(db, project).unwrap()).unwrap(),
        snapshot: serde_json::to_value(byron_kit::kit_snapshot(db, kit_id).unwrap()).unwrap(),
        returns: std::fs::read(returns_to).unwrap(),
        rows: kit_rows(db),
    }
}

fn diff_report(db: &Database, kit_id: Uuid, newer: &Path) -> serde_json::Value {
    serde_json::to_value(byron_kit::diff_kit(db, kit_id, newer).expect("kit diff")).unwrap()
}

fn backup_kit_project(world: &KitWorld, name: &str) -> PathBuf {
    let path = world.ws.dir.path().join(name);
    backup_project_v3(&world.ws.db, &world.ws.store, world.project, &path).unwrap();
    path
}

fn restore_root(ws: &Workspace) -> PathBuf {
    ws.dir.path().join("restored").join("P")
}

/// A destination that a refused restore must leave exactly as it was: every
/// archive table including the kit tables, every file, the journal.
#[derive(Debug, PartialEq)]
struct Frozen {
    tables: BTreeMap<String, Dump>,
    listing: Vec<String>,
    journals: i64,
}

fn frozen(ws: &Workspace) -> Frozen {
    let conn = ws.db.get().unwrap();
    Frozen {
        tables: TABLE_ORDER_KITS
            .iter()
            .filter(|table| !matches!(**table, "draft_source_contexts" | "asset_retention_references"))
            .map(|table| (table.to_string(), dump(&conn, table)))
            .collect(),
        listing: listing(ws.dir.path()),
        journals: conn.query_row("SELECT COUNT(*) FROM restore_journal", [], |r| r.get(0)).unwrap(),
    }
}

fn count(db: &Database, table: &str) -> i64 {
    db.get().unwrap().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

// ---------------------------------------------------------------------------
// Round trip
// ---------------------------------------------------------------------------

#[test]
fn a_project_with_a_kit_notes_and_a_delivered_segment_round_trips_every_kit_row() {
    let source = kit_world();
    let out = source.ws.dir.path().join("out");
    let before = kit_state(&source.ws.db, source.project, source.kit_id, &out.join("before.jsonl"));
    let diff_before = diff_report(&source.ws.db, source.kit_id, &source.revised);
    assert_eq!(diff_before["affected_delivered"], serde_json::json!([source.delivered]));
    assert_eq!(before.rows["byron_kits"].len(), 1);
    assert_eq!(before.rows["byron_segment_chunks"].len(), 2);
    assert_eq!(before.rows["byron_notes"].len(), 2);
    assert!(!before.rows["byron_kit_records"].is_empty());
    let kit_hash = byron_kit::tree_sha256(&source.kit).unwrap();

    // The 35 tables in their order, then the four kit tables, each with
    // exactly the rows the database holds.
    let archive = backup_kit_project(&source, "kit.housecat");
    assert_eq!(peek_format(&archive).unwrap(), 3);
    let read = read_archive(&archive, &ARCHIVE_LIMITS).unwrap();
    let inventory: Vec<&str> = read.manifest.tables.iter().map(|t| t.name.as_str()).collect();
    let expected: Vec<&str> = FORMAT_3_TABLES.into_iter().chain(KIT_TABLES).collect();
    assert_eq!(inventory, expected);
    for table in KIT_TABLES {
        assert_eq!(read.tables[table].len(), before.rows[table].len(), "{table}");
    }
    let members: BTreeSet<String> = raw_members(&archive).into_iter().map(|(name, _)| name).collect();
    for table in KIT_TABLES {
        assert!(members.contains(&format!("{table}.json")), "{table}");
    }
    assert!(members.iter().all(|name| !name.contains("fixture.byron")), "the kit folder is not archived");
    assert_eq!(byron_kit::tree_sha256(&source.kit).unwrap(), kit_hash, "backup only reads the database");

    // Another machine: a fresh database in another directory.
    let destination = workspace();
    let root = restore_root(&destination);
    let receipt = restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
    assert_eq!(receipt.project_id, source.project);
    assert_eq!(count(&destination.db, "restore_journal"), 0, "journal retired after activation");

    let after = kit_state(&destination.db, source.project, source.kit_id, &out.join("after.jsonl"));
    assert_eq!(after.rows, before.rows, "every Byron row, column for column");
    assert_eq!(after, before);
    assert_eq!(diff_report(&destination.db, source.kit_id, &source.revised), diff_before);
    assert_eq!(byron_kit::tree_sha256(&source.kit).unwrap(), kit_hash, "restore never touches the kit");

    // The restored kit is a working kit: the same folder is recognised as
    // already imported, and a note can be added and taken away again.
    let again = byron_kit::import_kit(&destination.db, source.project, &source.kit).unwrap_err();
    assert!(matches!(again, ByronKitError::AlreadyImported(id) if id == source.kit_id), "{again}");
    let note = byron_kit::add_note(&destination.db, source.kit_id, &NoteTarget::Segment(source.delivered), "restored").unwrap();
    byron_kit::delete_note(&destination.db, &note.id).unwrap();
    assert_eq!(kit_rows(&destination.db), before.rows);

    // And the restored database reopens.
    drop(destination.db);
    let reopened = Database::new(destination.dir.path().join("housecat.db")).unwrap();
    assert_eq!(kit_rows(&reopened), before.rows);
}

#[test]
fn restore_needs_no_kit_folder_and_only_the_diff_says_it_is_missing() {
    let source = kit_world();
    let out = source.ws.dir.path().join("out");
    let before = kit_state(&source.ws.db, source.project, source.kit_id, &out.join("before.jsonl"));
    let diff_before = diff_report(&source.ws.db, source.kit_id, &source.revised);
    let archive = backup_kit_project(&source, "kit.housecat");

    // The other machine has the archive and, somewhere else, copies of the
    // kits. Nothing is at the path the kit was imported from.
    let moved = source.ws.dir.path().join("elsewhere");
    std::fs::rename(source.ws.dir.path().join("kits"), &moved).unwrap();
    assert!(!source.kit.exists());
    let (kit_copy, revised_copy) = (moved.join("fixture.byron"), moved.join("fixture-r2.byron"));

    let destination = workspace();
    restore_project_v3(&destination.db, &destination.store, &archive, &restore_root(&destination)).unwrap();

    // Bindings, records, notes and the returns export come from the rows.
    let after = kit_state(&destination.db, source.project, source.kit_id, &out.join("after.jsonl"));
    assert_eq!(after, before);

    // The diff has to read the imported kit, and says what is wrong and what
    // to do, in its own words rather than as a changed kit or a failed listing.
    let error = byron_kit::diff_kit(&destination.db, source.kit_id, &revised_copy).unwrap_err();
    assert!(matches!(error, ByronKitError::KitFolderMissing { kit_id, .. } if kit_id == source.kit_id), "{error:?}");
    let text = error.to_string();
    assert!(text.contains("is not on this machine"), "{text}");
    assert!(text.contains(&format!("byron relocate-kit {}", source.kit_id)), "{text}");
    assert!(!text.contains("no longer what was imported") && !text.contains("listing"), "{text}");

    // Relocating: a folder that is not there and a different kit are both
    // refused and change nothing; an unchanged copy is accepted.
    let recorded = |db: &Database| byron_kit::get_kit(db, source.kit_id).unwrap().kit_path;
    let original_path = recorded(&destination.db);
    let absent = byron_kit::relocate_kit(&destination.db, source.kit_id, &source.kit).unwrap_err();
    assert!(matches!(absent, ByronKitError::KitFolderMissing { .. }), "{absent:?}");
    let different = byron_kit::relocate_kit(&destination.db, source.kit_id, &revised_copy).unwrap_err();
    assert!(matches!(different, ByronKitError::ImportedKitChanged { .. }), "{different:?}");
    assert_eq!(recorded(&destination.db), original_path);

    let copy_hash = byron_kit::tree_sha256(&kit_copy).unwrap();
    let relocated = byron_kit::relocate_kit(&destination.db, source.kit_id, &kit_copy).unwrap();
    assert_eq!(Path::new(&relocated.kit_path).canonicalize().unwrap(), kit_copy.canonicalize().unwrap());
    assert_eq!(relocated.tree_sha256, copy_hash);
    let diff_after = diff_report(&destination.db, source.kit_id, &revised_copy);
    for field in ["changes", "affected", "affected_delivered", "new_chunks_without_segment"] {
        assert_eq!(diff_after[field], diff_before[field], "{field}");
    }
    assert_eq!(byron_kit::tree_sha256(&kit_copy).unwrap(), copy_hash, "the copy is only read");

    // Only `kit_path` moved.
    let mut expected = before.rows.clone();
    for row in expected.get_mut("byron_kits").unwrap() {
        row.remove("kit_path");
    }
    let mut actual = kit_rows(&destination.db);
    for row in actual.get_mut("byron_kits").unwrap() {
        row.remove("kit_path");
    }
    assert_eq!(actual, expected);
}

// ---------------------------------------------------------------------------
// Compatibility: no kits, the 35 tables; a newer format, refused by number
// ---------------------------------------------------------------------------

#[test]
fn a_project_without_kits_is_still_the_archive_with_its_35_tables() {
    // The same database holds another project that does have a kit.
    let world = kit_world();
    let plain = create_project(&world.ws, "plain-project");
    let archive = world.ws.dir.path().join("plain.housecat");
    let receipt = backup_project_v3(&world.ws.db, &world.ws.store, plain, &archive).unwrap();

    assert_eq!(peek_format(&archive).unwrap(), 3);
    let members: Vec<String> = raw_members(&archive).into_iter().map(|(name, _)| name).collect();
    let expected: Vec<String> = std::iter::once(MANIFEST_MEMBER.to_string())
        .chain(FORMAT_3_TABLES.iter().map(|table| format!("{table}.json")))
        .collect();
    assert_eq!(members, expected, "member names and order");
    assert_eq!(receipt.members, expected);
    assert_eq!(TABLE_ORDER, FORMAT_3_TABLES);

    let manifest: serde_json::Value = serde_json::from_slice(&raw_members(&archive)[0].1).unwrap();
    assert_eq!(manifest["format"], serde_json::json!(3));
    let fields: Vec<&str> = manifest.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        fields,
        ["archive_kind", "assets", "created_at", "dispatch_lineage", "format", "project_id", "projections", "snapshot_id", "source_database_schema", "tables"]
    );
    let inventory: Vec<&str> = manifest["tables"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(inventory, FORMAT_3_TABLES);

    // It restores, and brings no kit row with it.
    let destination = workspace();
    restore_project_v3(&destination.db, &destination.store, &archive, &restore_root(&destination)).unwrap();
    assert_eq!(count(&destination.db, "projects"), 1);
    for table in KIT_TABLES {
        assert_eq!(count(&destination.db, table), 0, "{table}");
    }

    // The kit project's archive is the same format with four more tables.
    let kit_archive = backup_kit_project(&world, "kit.housecat");
    assert_eq!(peek_format(&kit_archive).unwrap(), 3);
    assert_eq!(read_archive(&kit_archive, &ARCHIVE_LIMITS).unwrap().manifest.tables.len(), 39);
}

fn set_manifest(members: &mut [(String, Vec<u8>)], edit: impl FnOnce(&mut serde_json::Value)) {
    let entry = members.iter_mut().find(|(name, _)| name == MANIFEST_MEMBER).unwrap();
    let mut manifest: serde_json::Value = serde_json::from_slice(&entry.1).unwrap();
    edit(&mut manifest);
    entry.1 = serde_json::to_vec(&manifest).unwrap();
}

#[test]
fn an_archive_from_a_newer_build_is_refused_by_its_format_number_at_every_entry() {
    let world = kit_world();
    let archive = backup_kit_project(&world, "kit.housecat");
    let future = world.ws.dir.path().join("future.housecat");
    tamper(&archive, &future, |members| set_manifest(members, |manifest| manifest["format"] = serde_json::json!(4)));

    let destination = workspace();
    let root = restore_root(&destination);
    let before = frozen(&destination);
    assert_eq!(
        read_archive(&future, &ARCHIVE_LIMITS).err().map(|e| e.to_string()).unwrap_or_default(),
        "unsupported archive format 4: this reader serves format 3 only"
    );
    // The adapters ask `is_successor_archive` and then call the successor
    // reader, which is the one that names the format.
    assert!(is_successor_archive(&future).unwrap());
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &future, &root));
    assert!(error.contains("unsupported archive format 4: this reader serves format 3 only"), "{error}");
    assert_eq!(
        err_string(restore_archive(&destination.db, &destination.store, &future, &root)),
        "unsupported: archive format 4 has no registered reader"
    );
    let old_reader = crate::db::project_backup::restore_project_to(&destination.db, &future, Some(&root)).unwrap_err().to_string();
    assert!(old_reader.contains("format 4 project archive: this reader serves format 2 only"), "{old_reader}");
    assert_eq!(frozen(&destination), before);
    assert!(!root.exists());
}

// ---------------------------------------------------------------------------
// Collisions
// ---------------------------------------------------------------------------

#[test]
fn kit_rows_collide_like_every_project_owned_row_and_change_nothing() {
    let source = kit_world();
    let archive = backup_kit_project(&source, "kit.housecat");

    // Restoring twice: the second collides and the first stands.
    let destination = workspace();
    restore_project_v3(&destination.db, &destination.store, &archive, &restore_root(&destination)).unwrap();
    let before = frozen(&destination);
    let elsewhere = destination.dir.path().join("elsewhere");
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &elsewhere));
    assert!(error.starts_with("collision:"), "{error}");
    assert_eq!(frozen(&destination), before);
    assert!(!elsewhere.exists());

    // A database that already holds this kit id under another project.
    let other = workspace();
    {
        let conn = other.db.get().unwrap();
        let q = insert_project(&conn);
        conn.execute(
            "INSERT INTO byron_kits (id, project_id, kit_path, label, scope_json, generator, tree_sha256, imported_at)
             VALUES (?1, ?2, '/kits/other.byron', 'other.byron', '{}', 'byron', ?3, '2026-11-24T00:00:00+00:00')",
            rusqlite::params![source.kit_id.to_string(), q.to_string(), "0".repeat(64)],
        )
        .unwrap();
    }
    let before = frozen(&other);
    let error = err_string(restore_project_v3(&other.db, &other.store, &archive, &restore_root(&other)));
    assert_eq!(error, format!("collision: byron_kits {} already exists", source.kit_id));
    assert_eq!(frozen(&other), before);
    assert!(!restore_root(&other).exists());

    // A database that already holds one of the note ids, under its own kit.
    let third = workspace();
    {
        let conn = third.db.get().unwrap();
        let q = insert_project(&conn);
        let kit = Uuid::new_v4();
        conn.execute(
            "INSERT INTO byron_kits (id, project_id, kit_path, label, scope_json, generator, tree_sha256, imported_at)
             VALUES (?1, ?2, '/kits/other.byron', 'other.byron', '{}', 'byron', ?3, '2026-11-24T00:00:00+00:00')",
            rusqlite::params![kit.to_string(), q.to_string(), "0".repeat(64)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO byron_notes (id, project_id, kit_id, target_kind, target_id, note, created_at)
             VALUES (?1, ?2, ?3, 'chunk', 'c', 'theirs', '2026-11-24T00:00:00+00:00')",
            rusqlite::params![source.chunk_note, q.to_string(), kit.to_string()],
        )
        .unwrap();
    }
    let before = frozen(&third);
    let error = err_string(restore_project_v3(&third.db, &third.store, &archive, &restore_root(&third)));
    assert_eq!(error, format!("collision: byron_notes {} already exists", source.chunk_note));
    assert_eq!(frozen(&third), before);
}

#[test]
fn a_kit_glossary_or_note_segment_that_names_nothing_is_carried_and_never_rebinds() {
    // Unlinked but still there: the kit's glossary travels with the kit.
    let unlinked = kit_world();
    let glossary = byron_kit::get_kit(&unlinked.ws.db, unlinked.kit_id).unwrap().glossary_id.expect("the fixture kit has a glossary");
    crate::services::project_resources::unlink_glossary(&unlinked.ws.db, &unlinked.project, &glossary).unwrap();
    let terms = byron_kit::kit_snapshot(&unlinked.ws.db, unlinked.kit_id).unwrap().glossary_terms;
    assert!(!terms.is_empty());
    let archive = backup_kit_project(&unlinked, "unlinked.housecat");
    let destination = workspace();
    restore_project_v3(&destination.db, &destination.store, &archive, &restore_root(&destination)).unwrap();
    assert_eq!(byron_kit::kit_snapshot(&destination.db, unlinked.kit_id).unwrap().glossary_terms, terms);

    // Unlinked and then deleted, and the segment a note was written on gone
    // too: both ids now name nothing, which the schema allows. (A glossary
    // the project still names in its settings and that does not exist is the
    // older refusal, `archive_dependency_unavailable`, and stays one.)
    let source = kit_world();
    let glossary = byron_kit::get_kit(&source.ws.db, source.kit_id).unwrap().glossary_id.unwrap();
    crate::services::project_resources::unlink_glossary(&source.ws.db, &source.project, &glossary).unwrap();
    GlossaryRepository::new(&source.ws.db).delete_glossary(&glossary).unwrap();
    source.ws.db.get().unwrap().execute("DELETE FROM segments WHERE id = ?1", [source.undelivered.to_string()]).unwrap();
    let rows = kit_rows(&source.ws.db);
    assert_eq!(rows["byron_segment_chunks"].len(), 1, "the binding went with its segment");
    assert_eq!(rows["byron_notes"].len(), 2, "the note stays");
    let archive = backup_kit_project(&source, "dangling.housecat");
    let read = read_archive(&archive, &ARCHIVE_LIMITS).unwrap();
    assert!(read.tables["glossaries"].is_empty());

    // Restored as they stand where the ids still name nothing.
    let destination = workspace();
    restore_project_v3(&destination.db, &destination.store, &archive, &restore_root(&destination)).unwrap();
    assert_eq!(kit_rows(&destination.db), rows);
    assert_eq!(count(&destination.db, "glossaries"), 0);

    // Refused where the glossary id would bind to a glossary of this database.
    let holds_glossary = workspace();
    holds_glossary
        .db
        .get()
        .unwrap()
        .execute(
            "INSERT INTO glossaries (id, name, source_lang, target_lang) VALUES (?1, 'Theirs', 'en', 'ja')",
            [glossary.to_string()],
        )
        .unwrap();
    let before = frozen(&holds_glossary);
    let error = err_string(restore_project_v3(&holds_glossary.db, &holds_glossary.store, &archive, &restore_root(&holds_glossary)));
    assert!(error.starts_with("collision:") && error.contains(&format!("names glossary {glossary}")), "{error}");
    assert_eq!(frozen(&holds_glossary), before);

    // And where the note's segment id would bind to another project's segment.
    let holds_segment = workspace();
    {
        let conn = holds_segment.db.get().unwrap();
        let q = insert_project(&conn);
        let file = Uuid::new_v4();
        conn.execute(
            "INSERT INTO project_files (id, project_id, filename, format, relative_path) VALUES (?1, ?2, 'q.txt', 'txt', 'q.txt')",
            rusqlite::params![file.to_string(), q.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments (id, file_id, project_id, idx, source, target, target_present) VALUES (?1, ?2, ?3, 0, 'theirs', '', 0)",
            rusqlite::params![source.undelivered.to_string(), file.to_string(), q.to_string()],
        )
        .unwrap();
    }
    let before = frozen(&holds_segment);
    let error = err_string(restore_project_v3(&holds_segment.db, &holds_segment.store, &archive, &restore_root(&holds_segment)));
    assert!(error.starts_with("collision:") && error.contains(&format!("names segment {}", source.undelivered)), "{error}");
    assert_eq!(frozen(&holds_segment), before);
}

// ---------------------------------------------------------------------------
// Hostile archives
// ---------------------------------------------------------------------------

type Tamper = Box<dyn Fn(&KitWorld, &mut Vec<(String, Vec<u8>)>)>;

fn rows_tamper(table: &'static str, edit: impl Fn(&KitWorld, &mut Vec<serde_json::Value>) + 'static) -> Tamper {
    Box::new(move |world, members| edit_table_rows(members, table, |rows| edit(world, rows)))
}

fn note_index(rows: &[serde_json::Value], id: &str) -> usize {
    rows.iter().position(|row| row["id"] == serde_json::json!(id)).unwrap()
}

#[test]
fn a_tampered_kit_archive_is_refused_with_zero_published_result() {
    let world = kit_world();
    let archive = backup_kit_project(&world, "kit.housecat");
    let stranger = "ffffffff-ffff-4fff-bfff-ffffffffffff";
    let cases: Vec<(&str, &str, Tamper)> = vec![
        (
            "a chunk binding for a segment that is not in the archive",
            "outside the archive",
            // The last row, and a key that sorts last, so the member stays in key order.
            rows_tamper("byron_segment_chunks", move |_, rows| rows.last_mut().unwrap()["segment_id"] = serde_json::json!(stranger)),
        ),
        (
            "a chunk binding for a kit that is not in the archive",
            "references a kit outside the archive",
            rows_tamper("byron_segment_chunks", move |_, rows| rows[0]["kit_id"] = serde_json::json!(stranger)),
        ),
        (
            "a chunk binding whose position Byron cannot order",
            "is not a story position",
            rows_tamper("byron_segment_chunks", |_, rows| rows[0]["position"] = serde_json::json!("first")),
        ),
        (
            "a note for a kit that is not in the archive",
            "references a kit outside the archive",
            rows_tamper("byron_notes", move |_, rows| rows[0]["kit_id"] = serde_json::json!(stranger)),
        ),
        (
            "a note that belongs to another project",
            "byron_notes row",
            rows_tamper("byron_notes", move |_, rows| rows[0]["project_id"] = serde_json::json!(stranger)),
        ),
        (
            "a note on a fact the kit did not deliver",
            "which its kit did not deliver",
            rows_tamper("byron_notes", |world, rows| {
                let index = note_index(rows, &world.fact_note);
                rows[index]["target_id"] = serde_json::json!("fact-nobody-delivered");
            }),
        ),
        (
            "a note longer than a returns file admits",
            "longer than a translator-returns file admits",
            rows_tamper("byron_notes", |_, rows| rows[0]["note"] = serde_json::json!("x".repeat(byron_kit::MAX_NOTE_BYTES + 1))),
        ),
        (
            "a note of an unknown kind",
            "is not fact or chunk",
            rows_tamper("byron_notes", |_, rows| rows[0]["target_kind"] = serde_json::json!("segment")),
        ),
        (
            "records for a kit that is not in the archive",
            "references a kit outside the archive",
            rows_tamper("byron_kit_records", move |_, rows| {
                for row in rows.iter_mut() {
                    row["kit_id"] = serde_json::json!(stranger);
                }
            }),
        ),
        (
            "a record of an unknown kind",
            "is not entity, alias or fact",
            rows_tamper("byron_kit_records", |_, rows| rows.last_mut().unwrap()["kind"] = serde_json::json!("gossip")),
        ),
        (
            "a kit that belongs to another project",
            "byron_kits row",
            rows_tamper("byron_kits", move |_, rows| rows[0]["project_id"] = serde_json::json!(stranger)),
        ),
        (
            "a kit whose tree hash is not a digest",
            "tree_sha256",
            rows_tamper("byron_kits", |_, rows| rows[0]["tree_sha256"] = serde_json::json!("abc")),
        ),
        (
            "a kit whose scope is not JSON",
            "scope_json is not JSON",
            rows_tamper("byron_kits", |_, rows| rows[0]["scope_json"] = serde_json::json!("{")),
        ),
        (
            "a kit row with a column the codec does not register",
            "unregistered field",
            rows_tamper("byron_kits", |_, rows| rows[0]["notebook"] = serde_json::json!("x")),
        ),
        (
            "a kit row without its path",
            "missing field",
            rows_tamper("byron_kits", |_, rows| {
                rows[0].as_object_mut().unwrap().remove("kit_path");
            }),
        ),
        (
            "a manifest that lists only some of the kit tables",
            "manifest lists 37 tables, the codec has 35 (or 39 with the Byron kit tables)",
            Box::new(|_, members| {
                members.retain(|(name, _)| !matches!(name.as_str(), "byron_kit_records.json" | "byron_notes.json"));
                set_manifest(members, |manifest| manifest["tables"].as_array_mut().unwrap().truncate(37));
            }),
        ),
        (
            "kit members in another order",
            "fixed order",
            Box::new(|_, members| set_manifest(members, |manifest| manifest["tables"].as_array_mut().unwrap().swap(35, 36))),
        ),
    ];
    for (label, expected, edit) in &cases {
        let tampered = world.ws.dir.path().join(format!("tampered-{}.housecat", Uuid::new_v4()));
        tamper(&archive, &tampered, |members| edit(&world, members));
        let destination = workspace();
        let root = restore_root(&destination);
        let before = frozen(&destination);
        let error = err_string(restore_project_v3(&destination.db, &destination.store, &tampered, &root));
        assert!(error.contains(expected), "{label}: {error}");
        assert_eq!(frozen(&destination), before, "{label}");
        assert!(!root.exists(), "{label}");
    }

    // An archive with the 35 tables has no member for a kit table.
    let plain = create_project(&world.ws, "plain-project");
    let plain_archive = world.ws.dir.path().join("plain.housecat");
    backup_project_v3(&world.ws.db, &world.ws.store, plain, &plain_archive).unwrap();
    let smuggled = world.ws.dir.path().join("smuggled.housecat");
    tamper(&plain_archive, &smuggled, |members| {
        members.push(("byron_kits.json".into(), br#"{"name":"byron_kits","rows":[]}"#.to_vec()));
    });
    let destination = workspace();
    let before = frozen(&destination);
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &smuggled, &restore_root(&destination)));
    assert!(error.contains("undeclared member"), "{error}");
    assert_eq!(frozen(&destination), before);
}

// ---------------------------------------------------------------------------
// Journal, recovery and rollback own the kit rows
// ---------------------------------------------------------------------------

fn staging_dirs(ws: &Workspace) -> Vec<PathBuf> {
    std::fs::read_dir(ws.dir.path().join(".housecat-restores"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect()
}

#[test]
fn a_crashed_restore_of_a_kit_archive_recovers_or_rolls_back_the_kit_rows_with_the_rest() {
    let source = kit_world();
    let rows = kit_rows(&source.ws.db);
    let archive = backup_kit_project(&source, "kit.housecat");

    // A crash after each durable step: the next open completes the restore.
    for fault in [RestoreFault::AfterCommit, RestoreFault::AfterPromotion, RestoreFault::AfterDurability] {
        let destination = workspace();
        set_restore_fault(Some(fault));
        let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &restore_root(&destination)));
        set_restore_fault(None);
        assert!(error.contains("injected"), "{fault:?}: {error}");
        assert_eq!(count(&destination.db, "restore_journal"), 1, "{fault:?}");
        let reopened = Database::new(destination.dir.path().join("housecat.db")).unwrap();
        assert_eq!(count(&reopened, "restore_journal"), 0, "{fault:?}");
        assert_eq!(kit_rows(&reopened), rows, "{fault:?}");
        byron_kit::list_kit_segments(&reopened, source.kit_id).unwrap();
    }

    // Staging lost after the commit: the whole inserted graph is deleted,
    // kit rows included, and nothing of the restore is left.
    let destination = workspace();
    let root = restore_root(&destination);
    let before = frozen(&destination);
    set_restore_fault(Some(RestoreFault::AfterCommit));
    err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    set_restore_fault(None);
    assert_eq!(kit_rows(&destination.db), rows, "committed, not yet activated");
    let staging = staging_dirs(&destination);
    assert_eq!(staging.len(), 1);
    std::fs::remove_dir_all(&staging[0]).unwrap();
    let outcome = recover_admission(&destination.db, &destination.store).unwrap();
    assert!(matches!(outcome, RecoveryOutcome::RolledBack { .. }), "{outcome:?}");
    assert_eq!(frozen(&destination).tables, before.tables);
    assert!(!root.exists());

    // A note written on the restored kit before recovery is not the
    // restore's to delete: rollback is a conflict and removes nothing.
    let destination = workspace();
    set_restore_fault(Some(RestoreFault::AfterCommit));
    err_string(restore_project_v3(&destination.db, &destination.store, &archive, &restore_root(&destination)));
    set_restore_fault(None);
    std::fs::remove_dir_all(&staging_dirs(&destination)[0]).unwrap();
    destination
        .db
        .get()
        .unwrap()
        .execute(
            "INSERT INTO byron_notes (id, project_id, kit_id, target_kind, target_id, note, created_at)
             VALUES ('hc-bypass', ?1, ?2, 'chunk', 'c', 'written meanwhile', '2026-11-24T00:00:00+00:00')",
            rusqlite::params![source.project.to_string(), source.kit_id.to_string()],
        )
        .unwrap();
    let held = frozen(&destination);
    let outcome = recover_admission(&destination.db, &destination.store).unwrap();
    match &outcome {
        RecoveryOutcome::Conflict { reason, .. } => assert!(reason.contains("byron_notes hc-bypass"), "{reason}"),
        other => panic!("expected a conflict, got {other:?}"),
    }
    assert_eq!(frozen(&destination).tables, held.tables, "no partial cleanup");
}

// ---------------------------------------------------------------------------
// What a kit project needs before it can be archived at all
// ---------------------------------------------------------------------------

#[test]
fn a_kit_scene_without_an_adopted_source_generation_fails_the_backup_like_any_file() {
    let ws = workspace();
    let kit = ws.dir.path().join("fixture.byron");
    fixture::export_fixture_kit_pair(&kit, &ws.dir.path().join("fixture-r2.byron")).unwrap();
    let project = create_project(&ws, "housecat-project");
    byron_kit::import_kit(&ws.db, project, &kit).unwrap();
    let destination = ws.dir.path().join("unadopted.housecat");
    let error = err_string(backup_project_v3(&ws.db, &ws.store, project, &destination));
    assert!(error.starts_with("asset_snapshot_unavailable:"), "{error}");
    assert!(!destination.exists());
}
