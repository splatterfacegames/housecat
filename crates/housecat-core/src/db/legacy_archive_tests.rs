//! An archive written before schema 11 restores into a schema-11 database,
//! its speaker links converted with the migration's function; the
//! hostile-archive refusals still hold.

use std::collections::HashSet;

use super::*;
use crate::db::project_archive_v3::MANIFEST_MEMBER;
use crate::services::archive::archive_tests::{err_string, raw_members, seed, tamper, workspace};
use crate::services::archive::{backup_project_v3, restore_project_v3};

fn rows_of(members: &[(String, Vec<u8>)], table: &str) -> serde_json::Value {
    let entry = members.iter().find(|(n, _)| *n == format!("{table}.json")).unwrap();
    serde_json::from_slice(&entry.1).unwrap()
}

fn set_rows(members: &mut [(String, Vec<u8>)], table: &str, value: &serde_json::Value) {
    let entry = members.iter_mut().find(|(n, _)| *n == format!("{table}.json")).unwrap();
    entry.1 = serde_json::to_vec(value).unwrap();
}

/// Rewrite a schema-11 archive as schema 10 wrote it: the cards without
/// their character columns, no sheet characters, and the retired link
/// member holding `links`.
fn as_v10(source: &std::path::Path, destination: &std::path::Path, links: Vec<serde_json::Value>) {
    tamper(source, destination, |members| {
        let mut characters = rows_of(members, "characters");
        let sheets: HashSet<String> = characters["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["key"].as_str().unwrap().starts_with(card_sheet::SHEET_CHARACTER_KEY_PREFIX))
            .map(|r| r["id"].as_str().unwrap().to_string())
            .collect();
        characters["rows"].as_array_mut().unwrap().retain(|r| !sheets.contains(r["id"].as_str().unwrap()));
        set_rows(members, "characters", &characters);
        for table in ["character_phases", "project_characters", "character_aliases"] {
            let mut value = rows_of(members, table);
            value["rows"].as_array_mut().unwrap().retain(|r| !sheets.contains(r["character_id"].as_str().unwrap()));
            set_rows(members, table, &value);
        }
        let mut cards = rows_of(members, "character_cards");
        for card in cards["rows"].as_array_mut().unwrap() {
            let card = card.as_object_mut().unwrap();
            card.remove("character_id");
            card.remove("phase_id");
        }
        set_rows(members, "character_cards", &cards);
        let member = format!("{LEGACY_SPEAKER_LINK_TABLE}.json");
        members.push((
            member.clone(),
            serde_json::to_vec(&serde_json::json!({ "name": LEGACY_SPEAKER_LINK_TABLE, "rows": links })).unwrap(),
        ));
        let index = members.iter().position(|(n, _)| n == MANIFEST_MEMBER).unwrap();
        let mut manifest: serde_json::Value = serde_json::from_slice(&members[index].1).unwrap();
        manifest["source_database_schema"] = serde_json::json!(V10_SOURCE_SCHEMA);
        let tables = manifest["tables"].as_array_mut().unwrap();
        let at = tables.iter().position(|t| t["name"] == "character_card_revisions").unwrap() + 1;
        tables.insert(
            at,
            serde_json::json!({
                "name": LEGACY_SPEAKER_LINK_TABLE, "member": member, "rows": 0, "bytes": 0, "sha256": "0".repeat(64)
            }),
        );
        members[index].1 = serde_json::to_vec(&manifest).unwrap();
    });
}

fn link(project: &uuid::Uuid, speaker: &str, card: &uuid::Uuid) -> serde_json::Value {
    serde_json::json!({ "project_id": project.to_string(), "speaker": speaker, "card_id": card.to_string() })
}

#[test]
fn an_old_archive_with_speaker_links_restores_with_them_as_aliases() {
    let source = workspace();
    let seeded = seed(&source);
    let current = source.dir.path().join("p.housecat");
    backup_project_v3(&source.db, &source.store, seeded.p, &current).unwrap();
    let old = source.dir.path().join("p-v10.housecat");
    // "Miyako" already resolves (a global alias of the seed's narrative
    // character): a conflict, left as it is. "Kaito" becomes an alias. (A
    // member's rows are in key order, as the codec requires.)
    as_v10(&current, &old, vec![link(&seeded.p, "Kaito", &seeded.card), link(&seeded.p, "Miyako", &seeded.card)]);
    assert!(raw_members(&old).iter().any(|(n, _)| *n == format!("{LEGACY_SPEAKER_LINK_TABLE}.json")));

    let destination = workspace();
    let root = destination.dir.path().join("restored").join("P");
    let receipt = restore_project_v3(&destination.db, &destination.store, &old, &root).unwrap();
    let conversion = receipt.legacy_conversion.expect("an old archive is converted");
    assert_eq!(conversion.aliases.len(), 1, "{conversion:?}");
    assert_eq!(conversion.aliases[0].alias, "Kaito");
    assert_eq!(conversion.skipped_links.len(), 1, "{:?}", conversion.skipped_links);
    assert_eq!(conversion.skipped_links[0].link.speaker, "Miyako");
    assert!(matches!(conversion.skipped_links[0].outcome, card_sheet::LinkOutcome::Conflict { .. }));
    let conn = destination.db.get().unwrap();
    let link_table: bool = conn
        .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = ?1)", [LEGACY_SPEAKER_LINK_TABLE], |r| r.get(0))
        .unwrap();
    assert!(!link_table);
    let sheet = card_sheet::sheet_character_id(&seeded.card.to_string()).to_string();
    let character: String = conn
        .query_row("SELECT character_id FROM character_cards WHERE id = ?1", [seeded.card.to_string()], |r| r.get(0))
        .unwrap();
    assert_eq!(character, sheet, "the card is the sheet keyed from its id");
    assert_eq!(
        card_sheet::card_for_speaker_on(&conn, &seeded.p.to_string(), "kaito", None).unwrap(),
        Some(seeded.card.to_string()),
        "the old link resolves through the alias"
    );
}

#[test]
fn an_old_archive_whose_links_leave_the_project_or_the_archive_is_refused() {
    let source = workspace();
    let seeded = seed(&source);
    let current = source.dir.path().join("p.housecat");
    backup_project_v3(&source.db, &source.store, seeded.p, &current).unwrap();
    let stranger = uuid::Uuid::new_v4();
    for (label, bad, expected) in [
        ("foreign-project", link(&seeded.q, "X", &seeded.card), "outside the project"),
        ("foreign-card", link(&seeded.p, "X", &stranger), "outside the archive"),
    ] {
        let old = source.dir.path().join(format!("{label}.housecat"));
        as_v10(&current, &old, vec![bad]);
        let destination = workspace();
        let root = destination.dir.path().join("restored").join("P");
        let error = err_string(restore_project_v3(&destination.db, &destination.store, &old, &root));
        assert!(error.contains(expected), "{label}: {error}");
        assert!(!root.exists(), "{label}: nothing published");
        let projects: i64 =
            destination.db.get().unwrap().query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0)).unwrap();
        assert_eq!(projects, 0, "{label}: nothing restored");
    }
}

#[test]
fn the_archive_sheet_rows_are_the_rows_the_migration_writes() {
    let db = crate::db::Database::in_memory().unwrap();
    let project = crate::db::test_support::insert_test_project(&db);
    let conn = db.get().unwrap();
    conn.execute(
        "INSERT INTO character_cards (id, project_id, name, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params!["c1", project.to_string(), "Hero", "{}", "2020-01-01T00:00:00Z"],
    )
    .unwrap();
    let made = card_sheet::ensure_card_sheet_on(&conn, "c1").unwrap().unwrap();
    let (character, phase) = sheet_rows(&made);
    let live: (String, String, String, Option<String>, String, String) = conn
        .query_row(
            "SELECT id, key, name, default_phase_id, notes, created_at FROM characters WHERE id = ?1",
            [&made.character_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .unwrap();
    assert_eq!(Some(live.0.as_str()), row_text(&character, "id"));
    assert_eq!(Some(live.1.as_str()), row_text(&character, "key"));
    assert_eq!(Some(live.2.as_str()), row_text(&character, "name"));
    assert_eq!(live.3.as_deref(), row_text(&character, "default_phase_id"));
    assert_eq!(Some(live.4.as_str()), row_text(&character, "notes"));
    assert_eq!(Some(live.5.as_str()), row_text(&character, "created_at"));
    let phase_key: String =
        conn.query_row("SELECT key FROM character_phases WHERE id = ?1", [&made.phase_id], |r| r.get(0)).unwrap();
    assert_eq!(Some(phase_key.as_str()), row_text(&phase, "key"));
}
