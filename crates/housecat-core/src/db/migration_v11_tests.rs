//! Schema 11: the one-shot step, its report, the `.pre-v11` copy, and the
//! source scan that keeps the retired speaker-link table retired.
//!
//! In the style of `migrations_convergence_tests.rs`: each test opens a real
//! fixture database in a temp dir through `Database::new`, the same path the
//! app takes.

use super::super::{get_version, requires_compatibility_mutation, schema_divergence};
use super::*;
use crate::db::Database;
use crate::models::{CharacterCard, TmType, TranslationMemory};
use rusqlite::Connection;
use std::path::PathBuf;
use tempfile::{tempdir, TempDir};
use uuid::Uuid;

const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/schema-convergence");

fn load_fixture(name: &str) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let path = dir.path().join(name.replace(".sql", ".db"));
    let sql = std::fs::read_to_string(PathBuf::from(FIXTURE_DIR).join(name)).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(&sql).unwrap();
    (dir, path)
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn card_sheet_of(conn: &Connection, card: &str) -> (Option<String>, Option<String>) {
    conn.query_row("SELECT character_id, phase_id FROM character_cards WHERE id = ?1", [card], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
}

#[test]
fn schema_version_is_eleven() {
    assert_eq!(crate::db::SCHEMA_VERSION, 11);
    assert_eq!(V11, crate::db::SCHEMA_VERSION);
}

#[test]
fn a_v10_database_opens_at_v11_with_its_cards_made_sheets_and_its_links_converted() {
    let (_dir, path) = load_fixture("v10.sql");
    {
        let raw = Connection::open(&path).unwrap();
        assert_eq!(get_version(&raw).unwrap(), 10);
        assert!(requires_compatibility_mutation(&raw).unwrap(), "a v10 database needs the v11 step");
    }
    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    assert_eq!(get_version(&conn).unwrap(), 11);
    assert!(!table_exists(&conn, LEGACY_SPEAKER_LINK_TABLE).unwrap());

    // The card became the sheet of a character keyed from its id: not the
    // fixture's existing "Hero" character, though the names are the same.
    let (character, phase) = card_sheet_of(&conn, "card-v3");
    let sheet = card_sheet::sheet_for_card(&SheetCard {
        id: "card-v3".into(),
        project_id: "project-v2".into(),
        name: "Hero".into(),
        created_at: String::new(),
    });
    assert_eq!(character.as_deref(), Some(sheet.character_id.as_str()));
    assert_eq!(phase.as_deref(), Some(sheet.phase_id.as_str()));
    assert_ne!(character.as_deref(), Some("char-v6"));
    let key: String = conn.query_row("SELECT key FROM characters WHERE id = ?1", [&sheet.character_id], |r| r.get(0)).unwrap();
    assert_eq!(key, "card-sheet/card-v3");

    // The fixture's link "Hero" -> card-v3 collides with its global alias
    // "Hero" -> char-v6: a conflict, recorded, and the alias is untouched.
    let stored = stored_v11_report(&conn).unwrap().expect("the step stores its report");
    assert_eq!(stored.from_version, 10);
    assert_eq!(stored.report.sheets.len(), 1);
    assert!(stored.report.aliases.is_empty());
    let conflicts: Vec<_> = stored.report.conflicts().collect();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].link.speaker, "Hero");
    assert_eq!(
        conflicts[0].outcome,
        LinkOutcome::Conflict { resolves_to_character_id: "char-v6".into() }
    );
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM character_aliases WHERE alias_normalized='hero'"), 1);
    assert!(stored.text.contains("CONFLICTS"), "{}", stored.text);
    assert!(stored.text.contains("one-way"));

    // The report is readable beside the database, and the copy taken
    // before the step is there.
    let report_file = v11_report_path(&path);
    let text = std::fs::read_to_string(&report_file).unwrap();
    assert!(text.contains("card-sheet/card-v3"), "{text}");
    assert!(text.contains(&pre_v11_path(&path).display().to_string()));
    let pre = Connection::open(pre_v11_path(&path)).unwrap();
    assert_eq!(get_version(&pre).unwrap(), 10);
    assert!(table_exists(&pre, LEGACY_SPEAKER_LINK_TABLE).unwrap());

    // Translation memories accept a client TM now; nothing else changed.
    assert!(!tm_type_check_needs_widening(&conn).unwrap());
    assert!(stored.report.tm_table_rebuilt);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM translation_units WHERE tm_id='tm-v2'"), 1);
    for index in ["idx_tm_langs", "idx_tm_type", "idx_tm_client"] {
        assert!(schema_object_exists(&conn, "index", index).unwrap(), "{index}");
    }
    conn.execute(
        "INSERT INTO translation_memories (id, name, tm_type, source_lang, target_lang) VALUES ('tm-client', 'Client', 'client', 'en', 'ja')",
        [],
    )
    .unwrap();
    // The units' foreign key still points at the rebuilt table: deleting
    // the memory cascades as before.
    conn.execute("DELETE FROM translation_memories WHERE id = 'tm-v2'", []).unwrap();
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM translation_units WHERE tm_id='tm-v2'"), 0);
    assert!(conn
        .execute("INSERT INTO translation_memories (id, name, tm_type, source_lang, target_lang) VALUES ('x', 'x', 'nonsense', 'en', 'ja')", [])
        .is_err());
}

#[test]
fn a_second_open_does_nothing_and_reports_nothing_new() {
    let (_dir, path) = load_fixture("v10.sql");
    drop(Database::new(path.clone()).unwrap());
    let snapshot = |path: &PathBuf| {
        let conn = Connection::open(path).unwrap();
        (
            count(&conn, "SELECT COUNT(*) FROM characters"),
            count(&conn, "SELECT COUNT(*) FROM character_phases"),
            count(&conn, "SELECT COUNT(*) FROM character_aliases"),
            count(&conn, "SELECT COUNT(*) FROM schema_migration_reports"),
            conn.query_row("SELECT created_at FROM schema_migration_reports WHERE version = 11", [], |r| r.get::<_, String>(0)).unwrap(),
        )
    };
    let first = snapshot(&path);
    let report_text = std::fs::read(v11_report_path(&path)).unwrap();
    let pre = std::fs::read(pre_v11_path(&path)).unwrap();
    {
        let raw = Connection::open(&path).unwrap();
        assert!(!requires_compatibility_mutation(&raw).unwrap());
        assert!(!schema_divergence(&raw).unwrap().requires_mutation());
    }
    drop(Database::new(path.clone()).unwrap());
    assert_eq!(snapshot(&path), first);
    assert_eq!(std::fs::read(v11_report_path(&path)).unwrap(), report_text);
    assert_eq!(std::fs::read(pre_v11_path(&path)).unwrap(), pre);
}

#[test]
fn an_existing_pre_v11_copy_is_never_overwritten() {
    let (_dir, path) = load_fixture("v10.sql");
    std::fs::write(pre_v11_path(&path), b"the first copy").unwrap();
    drop(Database::new(path.clone()).unwrap());
    assert_eq!(std::fs::read(pre_v11_path(&path)).unwrap(), b"the first copy");
    // No partial copy is left behind.
    let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains("pre-v11.partial"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn a_v10_database_that_needs_the_older_compatibility_repairs_still_opens_at_v11() {
    // Both burned card lineages at schema 10: the legacy repair, convergence
    // and the v11 step all run in the one open.
    let (_dir, path) = load_fixture("real-schema10-both-lineages.sql");
    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    assert_eq!(get_version(&conn).unwrap(), 11);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM character_cards WHERE character_id IS NULL OR phase_id IS NULL"), 0);
    let stored = stored_v11_report(&conn).unwrap().unwrap();
    assert_eq!(stored.report.sheets.len() as i64, count(&conn, "SELECT COUNT(*) FROM character_cards"));
}

#[test]
fn a_v9_database_walks_ten_then_eleven_in_one_transaction() {
    let (_dir, path) = load_fixture("v9.sql");
    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    assert_eq!(get_version(&conn).unwrap(), 11);
    assert_eq!(stored_v11_report(&conn).unwrap().unwrap().from_version, 9);
    assert!(!table_exists(&conn, LEGACY_SPEAKER_LINK_TABLE).unwrap());
}

#[test]
fn a_link_with_no_conflict_becomes_a_project_alias_and_resolves_to_the_card() {
    let (_dir, path) = load_fixture("v10.sql");
    {
        let raw = Connection::open(&path).unwrap();
        // Without the fixture's global alias the link converts cleanly.
        raw.execute("DELETE FROM character_aliases", []).unwrap();
        raw.execute(
            "INSERT INTO speaker_card_links (project_id, speaker, card_id) VALUES ('project-v2', 'HERO ', 'card-v3')",
            [],
        )
        .unwrap();
    }
    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    let stored = stored_v11_report(&conn).unwrap().unwrap();
    // "Hero" and "HERO " normalize alike: one alias, the other already resolves.
    assert_eq!(stored.report.aliases.len(), 1);
    assert_eq!(stored.report.skipped_links.len(), 1);
    assert_eq!(stored.report.skipped_links[0].outcome, LinkOutcome::AlreadyResolves);
    let (character, _) = card_sheet_of(&conn, "card-v3");
    let alias: (String, Option<String>) = conn
        .query_row("SELECT character_id, project_id FROM character_aliases WHERE alias_normalized = 'hero'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(Some(alias.0), character);
    assert_eq!(alias.1.as_deref(), Some("project-v2"));
    assert_eq!(
        card_sheet::card_for_speaker_on(&conn, "project-v2", "hero", None).unwrap().as_deref(),
        Some("card-v3")
    );
}

#[test]
fn deleting_a_character_or_phase_never_deletes_its_card_and_deleting_a_card_keeps_the_character() {
    let db = Database::in_memory().unwrap();
    let project = crate::db::test_support::insert_test_project(&db);
    let repo = crate::db::CharacterCardRepository::new(&db);
    let card = CharacterCard::new(project, "Ines".into());
    repo.create_card(&card).unwrap();
    let conn = db.get().unwrap();
    let (character, phase) = card_sheet_of(&conn, &card.id.to_string());
    let (character, phase) = (character.unwrap(), phase.unwrap());

    // Phase deleted: the card stays, without a phase.
    conn.execute("DELETE FROM character_phases WHERE id = ?1", [&phase]).unwrap();
    assert_eq!(card_sheet_of(&conn, &card.id.to_string()), (Some(character.clone()), None));
    // Character deleted: the card stays, without a character; its revisions too.
    conn.execute("DELETE FROM characters WHERE id = ?1", [&character]).unwrap();
    assert_eq!(card_sheet_of(&conn, &card.id.to_string()), (None, None));
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM character_card_revisions"), 1);
    drop(conn);

    // A card without a character is given its sheet back when it is mapped.
    repo.set_speaker_link(&project, "INES", Some(&card.id)).unwrap();
    let conn = db.get().unwrap();
    assert_eq!(card_sheet_of(&conn, &card.id.to_string()).0, Some(character.clone()));

    // Card deleted: the narrative character stays.
    conn.execute("DELETE FROM character_cards WHERE id = ?1", [card.id.to_string()]).unwrap();
    assert_eq!(count(&conn, &format!("SELECT COUNT(*) FROM characters WHERE id = '{character}'")), 1);
}

#[test]
fn a_phase_has_at_most_one_card() {
    let db = Database::in_memory().unwrap();
    let project = crate::db::test_support::insert_test_project(&db);
    let repo = crate::db::CharacterCardRepository::new(&db);
    let first = CharacterCard::new(project, "A".into());
    repo.create_card(&first).unwrap();
    let mut second = CharacterCard::new(project, "B".into());
    second.character_id = first.character_id;
    second.phase_id = first.phase_id;
    assert!(repo.create_card(&second).is_err(), "two cards on one phase");
}

#[test]
fn a_client_tm_is_quarantined() {
    let db = Database::in_memory().unwrap();
    let mut tm = TranslationMemory::new_master(
        "Client supplied".into(),
        crate::models::LanguageCode::new_unchecked("en"),
        crate::models::LanguageCode::new_unchecked("ja"),
    );
    tm.tm_type = TmType::Client;
    crate::db::TmRepository::new(&db).create_tm(&tm).unwrap();
    let back = crate::db::TmRepository::new(&db).get_tm(&tm.id).unwrap().unwrap();
    assert_eq!(back.tm_type, TmType::Client);
    assert!(back.tm_type.is_quarantined());
    assert_eq!(back.tm_type.match_origin(), crate::models::TmSourceType::Client);
    assert_eq!(serde_json::to_value(TmType::Client).unwrap(), serde_json::json!("client"));
}

#[test]
fn a_fresh_database_runs_the_step_with_nothing_to_convert_and_writes_no_report_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("fresh.db");
    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    let stored = stored_v11_report(&conn).unwrap().unwrap();
    assert_eq!(stored.from_version, 0);
    assert!(!stored.report.changed_anything());
    assert!(!v11_report_path(&path).exists());
    assert!(!pre_v11_path(&path).exists());
    let _ = Uuid::nil();
}

/// The retired table may be named only by the v11 step and the old-archive
/// reader. Anything else that reads (or writes) it is a regression: speaker
/// tags resolve through `character_aliases` alone.
#[test]
fn nothing_else_names_the_retired_speaker_link_table() {
    // Built from two halves so this file does not hold the name it hunts.
    let needle = format!("{}_{}", "speaker_card", "links");
    let const_name = "LEGACY_SPEAKER_LINK_TABLE";
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let allowed: [&str; 4] = [
        // The v11 migration step.
        "crates/housecat-core/src/db/migration_v11.rs",
        // Its tests build schema-10 fixtures.
        "crates/housecat-core/src/db/migration_v11_tests.rs",
        // The old-archive reader (format 2 and format 3, schema 10).
        "crates/housecat-core/src/db/legacy_archive.rs",
        // Its tests build schema-10 archives.
        "crates/housecat-core/src/db/legacy_archive_tests.rs",
    ];
    // Old-database fixtures are data, not code.
    let fixtures = root.join("crates/housecat-core/tests/fixtures");
    let mut offenders = Vec::new();
    let mut stack = vec![root.join("crates"), root.join("src-tauri/src")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if name == "target" || name == "node_modules" || name.starts_with('.') || path.starts_with(&fixtures) {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if !matches!(path.extension().and_then(|e| e.to_str()), Some("rs" | "sql" | "slint" | "ts" | "toml")) {
                continue;
            }
            let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            if allowed.contains(&relative.as_str()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            if text.contains(&needle) || text.contains(const_name) {
                offenders.push(relative);
            }
        }
    }
    offenders.sort();
    assert!(offenders.is_empty(), "the retired speaker-link table is named outside the v11 step and the old-archive reader: {offenders:?}");
}
