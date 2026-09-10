use std::path::PathBuf;

use super::*;
use crate::core::terminology::{SourceForm, TargetForm};
use crate::db::{GlossaryRepository, ProjectRepository};
use crate::models::{Glossary, LanguageCode, Project, TermStatus};

const PROJECT_ID: Uuid = Uuid::from_u128(0x100);
const GLOSSARY_ID: Uuid = Uuid::from_u128(0x400);
const ENTRY_ID: Uuid = Uuid::from_u128(0x500);

fn create_project(db: &Database, source_locale: &str, target_locale: &str) {
    let mut project = Project::new(
        "Terminology project".to_owned(),
        LanguageCode::new_unchecked(source_locale),
        LanguageCode::new_unchecked(target_locale),
        PathBuf::from("terminology-project"),
    );
    project.id = PROJECT_ID;
    project.settings.glossary_ids = vec![GLOSSARY_ID];
    ProjectRepository::new(db)
        .create_project(&project)
        .expect("create project");
}

fn create_glossary(db: &Database, source_locale: &str, target_locale: &str) {
    let mut glossary = Glossary::new(
        "Glossary".to_owned(),
        LanguageCode::new_unchecked(source_locale),
        LanguageCode::new_unchecked(target_locale),
    );
    glossary.id = GLOSSARY_ID;
    GlossaryRepository::new(db)
        .create_glossary(&glossary)
        .expect("create glossary");
}

fn add_entry(db: &Database, id: Uuid, source: &str, target: &str) -> GlossaryEntry {
    let mut entry = GlossaryEntry::new(GLOSSARY_ID, source.to_owned(), target.to_owned());
    entry.id = id;
    GlossaryRepository::new(db)
        .add_entry(&entry)
        .expect("add entry");
    entry
}

fn update(db: &Database, entry: &GlossaryEntry) {
    GlossaryRepository::new(db)
        .update_entry(entry)
        .expect("update entry");
}

fn english_fixture() -> Database {
    let db = Database::in_memory().expect("database");
    create_project(&db, "en", "fr");
    create_glossary(&db, "en", "fr");
    db
}

fn japanese_fixture() -> Database {
    let db = Database::in_memory().expect("database");
    create_project(&db, "ja", "en");
    create_glossary(&db, "ja", "en");
    db
}

#[test]
fn a_source_synonym_activates_its_entry() {
    let db = english_fixture();
    let mut entry = add_entry(&db, ENTRY_ID, "cat", "chat");
    entry.source_synonyms = vec!["feline".to_owned()];
    update(&db, &entry);

    let recognized = recognize_project_text(&db, &PROJECT_ID, "the feline sleeps", None)
        .expect("recognition");

    assert_eq!(recognized.source_hits.len(), 1);
    let hit = &recognized.source_hits[0];
    assert_eq!(hit.entry_id, ENTRY_ID);
    assert_eq!(hit.matched_text, "feline");
    assert_eq!(hit.form, SourceForm::Synonym { index: 0 });
    assert_eq!(hit.span.start, 4);
    assert_eq!(hit.span.end, 10);
    // The activated entry travels with the result so a caller can suggest its
    // preferred target without re-querying or re-matching.
    assert_eq!(recognized.entries.len(), 1);
    assert_eq!(recognized.entries[0].target_term, "chat");
}

#[test]
fn japanese_token_boundaries_reach_every_service_caller() {
    let db = japanese_fixture();
    add_entry(&db, ENTRY_ID, "猫", "cat");

    let inside_phrase =
        recognize_project_text(&db, &PROJECT_ID, "猫です", None).expect("recognition");
    assert_eq!(inside_phrase.source_hits.len(), 1);
    assert_eq!(inside_phrase.source_hits[0].span.start, 0);
    assert_eq!(inside_phrase.source_hits[0].span.end, 3);

    let inside_compound =
        recognize_project_text(&db, &PROJECT_ID, "黒猫", None).expect("recognition");
    assert!(inside_compound.source_hits.is_empty());
    assert!(inside_compound.entries.is_empty());
}

#[test]
fn target_hits_are_reported_only_for_activated_entries() {
    let db = english_fixture();
    let mut entry = add_entry(&db, ENTRY_ID, "cat", "chat");
    entry.forbidden_terms = vec!["matou".to_owned()];
    update(&db, &entry);
    let other = Uuid::from_u128(0x501);
    add_entry(&db, other, "dog", "chien");

    let recognized = recognize_project_text(&db, &PROJECT_ID, "the cat", Some("le matou"))
        .expect("recognition");

    assert_eq!(recognized.source_hits.len(), 1);
    assert_eq!(recognized.target_hits.len(), 1);
    assert_eq!(recognized.target_hits[0].entry_id, ENTRY_ID);
    assert_eq!(
        recognized.target_hits[0].form,
        TargetForm::Forbidden { index: 0 }
    );
}

#[test]
fn unapproved_entries_never_enter_the_snapshot() {
    let db = english_fixture();
    let mut entry = add_entry(&db, ENTRY_ID, "cat", "chat");
    entry.status = TermStatus::Pending;
    update(&db, &entry);

    let recognized =
        recognize_project_text(&db, &PROJECT_ID, "the cat sleeps", None).expect("recognition");
    assert!(recognized.source_hits.is_empty());
}

#[test]
fn the_snapshot_identity_is_content_addressed_and_stable() {
    let db = english_fixture();
    add_entry(&db, ENTRY_ID, "cat", "chat");

    let first = recognize_project_text(&db, &PROJECT_ID, "cat", None).expect("recognition");
    let second = recognize_project_text(&db, &PROJECT_ID, "other text", None).expect("recognition");
    assert_eq!(first.snapshot_id, second.snapshot_id);
    assert!(first.snapshot_id.as_str().starts_with(SNAPSHOT_ID_VERSION));

    let mut entry = add_entry(&db, Uuid::from_u128(0x502), "dog", "chien");
    entry.source_synonyms = vec!["hound".to_owned()];
    update(&db, &entry);
    let third = recognize_project_text(&db, &PROJECT_ID, "cat", None).expect("recognition");
    assert_ne!(first.snapshot_id, third.snapshot_id);
}

#[test]
fn recognition_and_qa_share_one_snapshot() {
    // The identity is the proof: QA's prepared snapshot and the service's
    // snapshot are built by the same provider from the same project row.
    let db = english_fixture();
    add_entry(&db, ENTRY_ID, "cat", "chat");

    let selection = {
        let conn = db.get().expect("connection");
        load_selection(&conn, &PROJECT_ID).expect("selection")
    };
    let entries = {
        let conn = db.get().expect("connection");
        load_selected_entries(&conn, &selection).expect("entries")
    };
    let built = build_terminology(&selection, entries).expect("terminology");
    let recognized = recognize_project_text(&db, &PROJECT_ID, "cat", None).expect("recognition");
    assert_eq!(built.snapshot.id(), &recognized.snapshot_id);
}

#[test]
fn mt_hints_come_from_the_same_recognition() {
    let db = english_fixture();
    let mut entry = add_entry(&db, ENTRY_ID, "cat", "chat");
    entry.source_synonyms = vec!["feline".to_owned()];
    entry.notes = Some("animal".to_owned());
    update(&db, &entry);
    add_entry(&db, Uuid::from_u128(0x503), "dog", "chien");

    let hints = glossary_hints_for_source(&db, &PROJECT_ID, "the feline sleeps").expect("hints");
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].source, "cat");
    assert_eq!(hints[0].target, "chat");
    assert_eq!(hints[0].notes.as_deref(), Some("animal"));
}

#[test]
fn a_missing_project_is_reported_not_treated_as_an_empty_glossary() {
    let db = english_fixture();
    let error = recognize_project_text(&db, &Uuid::from_u128(0x999), "cat", None)
        .expect_err("missing project");
    assert!(matches!(
        error,
        TerminologyServiceError::MissingProject(_)
    ));
}

#[test]
fn a_selected_glossary_with_the_wrong_locale_pair_is_refused() {
    let db = Database::in_memory().expect("database");
    create_project(&db, "en", "fr");
    create_glossary(&db, "en", "de");
    add_entry(&db, ENTRY_ID, "cat", "Katze");

    let error =
        recognize_project_text(&db, &PROJECT_ID, "cat", None).expect_err("incompatible glossary");
    assert!(matches!(
        error,
        TerminologyServiceError::IncompatibleSelectedGlossary { .. }
    ));
}
