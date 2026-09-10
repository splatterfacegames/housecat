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
