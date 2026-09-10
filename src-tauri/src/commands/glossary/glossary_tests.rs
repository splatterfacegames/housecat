//! The desktop adapter must not answer "does this term appear here?"
//! differently from the CLI, the MCP tool or QA. These tests pin that it is a
//! thin caller of `services::terminology` over a shared fixture corpus.

use std::path::PathBuf;

use housecat_core::db::{Database, GlossaryRepository, ProjectRepository};
use housecat_core::models::{Glossary, GlossaryEntry, LanguageCode, Project};
use housecat_core::services::terminology;
use uuid::Uuid;

use super::recognize_terms;

const PROJECT_ID: Uuid = Uuid::from_u128(0xa100);
const GLOSSARY_ID: Uuid = Uuid::from_u128(0xa400);
const ENTRY_ID: Uuid = Uuid::from_u128(0xa500);

/// The same corpus the headless agreement test uses.
pub const LATIN_CORPUS: &[&str] = &[
    "the cat sleeps",
    "the feline sleeps",
    "a Feline and a CAT",
    "concatenate",
    "nothing to see here",
];
pub const JAPANESE_CORPUS: &[&str] = &["猫です", "黒猫", "猫", "黒猫です"];

fn fixture(source_locale: &str, target_locale: &str, term: &str, synonym: &str) -> Database {
    let db = Database::in_memory().expect("database");
    let mut project = Project::new(
        "Adapter agreement".to_owned(),
        LanguageCode::new_unchecked(source_locale),
        LanguageCode::new_unchecked(target_locale),
        PathBuf::from("adapter-agreement"),
    );
    project.id = PROJECT_ID;
    project.settings.glossary_ids = vec![GLOSSARY_ID];
    ProjectRepository::new(&db)
        .create_project(&project)
        .expect("create project");

    let mut glossary = Glossary::new(
        "Adapter agreement".to_owned(),
        LanguageCode::new_unchecked(source_locale),
        LanguageCode::new_unchecked(target_locale),
    );
    glossary.id = GLOSSARY_ID;
    GlossaryRepository::new(&db)
        .create_glossary(&glossary)
        .expect("create glossary");

    let mut entry = GlossaryEntry::new(GLOSSARY_ID, term.to_owned(), "target".to_owned());
    entry.id = ENTRY_ID;
    if !synonym.is_empty() {
        entry.source_synonyms = vec![synonym.to_owned()];
    }
    GlossaryRepository::new(&db)
        .add_entry(&entry)
        .expect("add entry");
    // `project_glossary_links` is the authority for a project's glossaries;
    // this fixture writes the `settings.glossary_ids` mirror the way a
    // pre-L05-04 project does, and adoption is what a real open makes of it.
    housecat_core::db::migrations::adopt_settings_glossary_links(&db.get().expect("connection"))
        .expect("adopt glossary links");
    db
}

fn latin_fixture() -> Database {
    fixture("en", "fr", "cat", "feline")
}

fn japanese_fixture() -> Database {
    fixture("ja", "en", "猫", "")
}

fn as_json(db: &Database, text: &str) -> serde_json::Value {
    serde_json::to_value(recognize_terms(db, &PROJECT_ID, text, None).expect("recognition"))
        .expect("serialize")
}

fn service_json(db: &Database, text: &str) -> serde_json::Value {
    serde_json::to_value(
        terminology::recognize_project_text(db, &PROJECT_ID, text, None).expect("recognition"),
    )
    .expect("serialize")
}

#[test]
fn the_desktop_command_returns_exactly_the_service_result() {
    for (db, corpus) in [
        (latin_fixture(), LATIN_CORPUS),
        (japanese_fixture(), JAPANESE_CORPUS),
    ] {
        for text in corpus {
            assert_eq!(
                as_json(&db, text),
                service_json(&db, text),
                "adapter diverged from the service on {text:?}"
            );
        }
    }
}

#[test]
fn a_source_synonym_activates_its_entry_through_the_desktop_command() {
    let db = latin_fixture();
    let recognized = recognize_terms(&db, &PROJECT_ID, "the feline sleeps", None).expect("hit");
    assert_eq!(recognized.source_hits.len(), 1);
    assert_eq!(recognized.source_hits[0].matched_text, "feline");
    assert_eq!(recognized.entries.len(), 1);
    assert_eq!(recognized.entries[0].id, ENTRY_ID);
}

#[test]
fn japanese_token_boundaries_hold_through_the_desktop_command() {
    let db = japanese_fixture();
    assert_eq!(
        recognize_terms(&db, &PROJECT_ID, "猫です", None)
            .expect("hit")
            .source_hits
            .len(),
        1
    );
    assert!(recognize_terms(&db, &PROJECT_ID, "黒猫", None)
        .expect("no hit")
        .source_hits
        .is_empty());
}

#[test]
fn the_command_reports_a_missing_project_rather_than_an_empty_result() {
    let db = latin_fixture();
    let error =
        recognize_terms(&db, &Uuid::from_u128(0xdead), "cat", None).expect_err("missing project");
    assert!(error.contains("project not found"), "{error}");
}

// ====================================================================
// L05-04 item 2: a project's glossaries, through the desktop adapter
// ====================================================================

mod links {
    //! The shared script — link A appended, link B at priority 0, move A to
    //! priority 5, unlink B — run identically in
    //! `crates/housecat-headless/src/cli/glossary.rs` and in
    //! `crates/housecat-headless/src/mcp/server.rs`. All three assert these
    //! same rows and this same mirror.

    use super::*;

    use crate::commands::glossary::{
        link_project_glossary_inner, list_project_glossary_links_inner,
        reprioritise_project_glossary_inner, unlink_project_glossary_inner,
    };

    fn project_and_glossaries() -> (Database, Uuid, Uuid) {
        let db = Database::in_memory().expect("database");
        let project = Project::new(
            "Glossary links".to_owned(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            PathBuf::from("."),
        );
        ProjectRepository::new(&db)
            .create_project(&project)
            .expect("create project");
        let mut ids = Vec::new();
        for name in ["A", "B"] {
            let glossary = Glossary::new(
                name.to_owned(),
                LanguageCode::new_unchecked("ja-JP"),
                LanguageCode::new_unchecked("en-US"),
            );
            GlossaryRepository::new(&db)
                .create_glossary(&glossary)
                .expect("create glossary");
            ids.push(glossary.id);
        }
        // `Glossary::new` mints a UUID, so which of the two sorts first is not
        // knowable here; the script names them by role, not by order.
        let _ = &ids;
        (db, ids[0], ids[1])
    }

    fn rows(db: &Database, project: &Uuid) -> Vec<(String, i32)> {
        let conn = db.get().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT glossary_id, priority FROM project_glossary_links
                 WHERE project_id = ? ORDER BY priority, glossary_id",
            )
            .unwrap();
        let out = stmt
            .query_map([project.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        out
    }

    fn mirror(db: &Database, project: &Uuid) -> Vec<String> {
        let conn = db.get().unwrap();
        let raw: String = conn
            .query_row(
                "SELECT settings FROM projects WHERE id = ?",
                [project.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&raw).unwrap()["glossary_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn desktop_link_unlink_and_reprioritise_write_the_links_and_the_mirror() {
        let (db, a, b) = project_and_glossaries();
        let project: Uuid = ProjectRepository::new(&db).list_projects().unwrap()[0].id;

        link_project_glossary_inner(&db, &project.to_string(), &a.to_string(), None).unwrap();
        link_project_glossary_inner(&db, &project.to_string(), &b.to_string(), Some(0)).unwrap();
        reprioritise_project_glossary_inner(&db, &project.to_string(), &a.to_string(), 5).unwrap();
        unlink_project_glossary_inner(&db, &project.to_string(), &b.to_string()).unwrap();

        assert_eq!(rows(&db, &project), vec![(a.to_string(), 5)]);
        assert_eq!(mirror(&db, &project), vec![a.to_string()]);

        let listed = list_project_glossary_links_inner(&db, &project.to_string()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].glossary_id, a);
        assert_eq!(listed[0].priority, 5);
        assert_eq!(listed[0].name.as_deref(), Some("A"));
    }

    #[test]
    fn desktop_double_linking_and_unknown_glossaries_fail_by_name() {
        let (db, a, _b) = project_and_glossaries();
        let project: Uuid = ProjectRepository::new(&db).list_projects().unwrap()[0].id;
        link_project_glossary_inner(&db, &project.to_string(), &a.to_string(), None).unwrap();

        let repeat =
            link_project_glossary_inner(&db, &project.to_string(), &a.to_string(), None).unwrap_err();
        assert!(repeat.contains("already linked"), "{repeat}");

        let ghost = link_project_glossary_inner(
            &db,
            &project.to_string(),
            &Uuid::new_v4().to_string(),
            None,
        )
        .unwrap_err();
        assert!(ghost.contains("not found"), "{ghost}");
    }
}
