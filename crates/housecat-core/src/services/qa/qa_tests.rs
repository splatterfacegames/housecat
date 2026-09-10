use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use rusqlite::params;

use super::*;
use crate::db::{GlossaryRepository, ProjectRepository};
use crate::models::{
    FileFormat, FileStats, Glossary, LanguageCode, Project, ProjectFile, QaCategory, QaRule,
    QaRuleSettings, QaSeverity,
};

const PROJECT_ID: Uuid = Uuid::from_u128(0x100);
const FILE_ID: Uuid = Uuid::from_u128(0x200);
const SEGMENT_ID: Uuid = Uuid::from_u128(0x300);
const GLOSSARY_ID: Uuid = Uuid::from_u128(0x400);
const ENTRY_ID: Uuid = Uuid::from_u128(0x500);

fn rule(id: &str, severity: QaSeverity, enabled: bool) -> QaRule {
    QaRule {
        id: id.to_owned(),
        name: format!("Test {id}"),
        category: if id.contains("terminology") {
            QaCategory::Terminology
        } else {
            QaCategory::Completeness
        },
        severity,
        enabled,
        settings: QaRuleSettings::default(),
    }
}

fn profile(rules: Vec<QaRule>) -> QaProfile {
    QaProfile {
        name: "Stored QA".to_owned(),
        rules,
        auto_check: true,
        block_on_error: true,
        block_on_warning: false,
    }
}

fn terminology_profile() -> QaProfile {
    profile(vec![
        rule("missing_terminology", QaSeverity::Warning, true),
        rule("forbidden_terminology", QaSeverity::Error, true),
    ])
}

fn create_project(
    db: &Database,
    id: Uuid,
    source_locale: &str,
    target_locale: &str,
    qa_profile: QaProfile,
    glossary_ids: Vec<Uuid>,
) {
    let mut project = Project::new(
        "QA project".to_owned(),
        LanguageCode::new_unchecked(source_locale),
        LanguageCode::new_unchecked(target_locale),
        PathBuf::from("qa-project"),
    );
    project.id = id;
    project.settings.qa_profile = qa_profile;
    project.settings.glossary_ids = glossary_ids;
    ProjectRepository::new(db)
        .create_project(&project)
        .expect("create project");
}

fn create_file(db: &Database, id: Uuid, project_id: Uuid) {
    let now = chrono::Utc::now();
    ProjectRepository::new(db)
        .add_file(&ProjectFile {
            id,
            project_id,
            filename: format!("{id}.txt"),
            format: FileFormat::Txt,
            relative_path: PathBuf::from(format!("{id}.txt")),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: HashMap::new(),
        })
        .expect("create file");
}

fn create_segment(
    db: &Database,
    id: Uuid,
    file_id: Uuid,
    project_id: Uuid,
    index: u32,
    source: &str,
    target: &str,
) {
    // An empty target here means the absent pair `("", 0)`, which is what every
    // pre-existing test in this file meant. `create_segment_with_pair` states
    // the present-empty case, which cannot be derived from the text.
    create_segment_with_pair(
        db,
        id,
        file_id,
        project_id,
        index,
        source,
        target,
        !target.is_empty(),
    );
}

#[allow(clippy::too_many_arguments)]
fn create_segment_with_pair(
    db: &Database,
    id: Uuid,
    file_id: Uuid,
    project_id: Uuid,
    index: u32,
    source: &str,
    target: &str,
    target_present: bool,
) {
    let mut segment = Segment::new(file_id, project_id, index, source.to_owned());
    segment.id = id;
    segment.target = target.to_owned();
    segment.target_present = target_present;
    SegmentRepository::new(db)
        .create_segment(&segment)
        .expect("create segment");
}

fn create_glossary(db: &Database, id: Uuid, source_locale: &str, target_locale: &str) {
    let mut glossary = Glossary::new(
        format!("Glossary {id}"),
        LanguageCode::new_unchecked(source_locale),
        LanguageCode::new_unchecked(target_locale),
    );
    glossary.id = id;
    GlossaryRepository::new(db)
        .create_glossary(&glossary)
        .expect("create glossary");
}

/// Turn the `settings.glossary_ids` these fixtures write into
/// `project_glossary_links` rows, by running the real one-shot adoption step —
/// the same one every database open runs.
///
/// `project_glossary_links` is the authority now. A fixture that writes only
/// the settings mirror is exactly a project created before L05-04, so adopting
/// it here is what a real database does on its next open, not a shortcut.
fn adopt_glossary_links(db: &Database) {
    let conn = db.get().expect("connection");
    crate::db::migrations::adopt_settings_glossary_links(&conn).expect("adopt glossary links");
}

/// Link a glossary at an explicit priority, through the one service that
/// writes links.
fn link_glossary_at(db: &Database, project_id: Uuid, glossary_id: Uuid, priority: i32) {
    crate::services::project_resources::link_glossary(db, &project_id, &glossary_id, Some(priority))
        .expect("link glossary");
}

fn create_entry(
    db: &Database,
    id: Uuid,
    glossary_id: Uuid,
    source: &str,
    target: &str,
) -> GlossaryEntry {
    let mut entry = GlossaryEntry::new(glossary_id, source.to_owned(), target.to_owned());
    entry.id = id;
    GlossaryRepository::new(db)
        .add_entry(&entry)
        .expect("create glossary entry");
    entry
}

fn basic_fixture(qa_profile: QaProfile) -> Database {
    let db = Database::in_memory().expect("database");
    create_project(&db, PROJECT_ID, "en", "fr", qa_profile, vec![GLOSSARY_ID]);
    create_file(&db, FILE_ID, PROJECT_ID);
    create_segment(&db, SEGMENT_ID, FILE_ID, PROJECT_ID, 0, "cat", "chat");
    create_glossary(&db, GLOSSARY_ID, "en", "fr");
    create_entry(&db, ENTRY_ID, GLOSSARY_ID, "cat", "chat");
    adopt_glossary_links(&db);
    db
}

fn snapshot_id(prepared: &PreparedQa) -> &str {
    prepared
        .snapshot
        .as_ref()
        .expect("terminology snapshot")
        .id()
        .as_str()
}

fn assert_corrupt(error: QaServiceError) {
    assert!(
        matches!(error, QaServiceError::CorruptStoredData { .. }),
        "unexpected error: {error:?}"
    );
}

/// The presence invariant, through the service rather than the engine: the
/// pair is what `row_to_segment` loads and what QA must decide on.
#[test]
fn absent_target_errors_and_present_empty_target_does_not_through_the_service() {
    for (present, expect_error) in [(false, true), (true, false)] {
        let db = Database::in_memory().expect("database");
        create_project(
            &db,
            PROJECT_ID,
            "en",
            "fr",
            profile(vec![rule("empty_target", QaSeverity::Error, true)]),
            Vec::new(),
        );
        create_file(&db, FILE_ID, PROJECT_ID);
        create_segment_with_pair(&db, SEGMENT_ID, FILE_ID, PROJECT_ID, 0, "cat", "", present);

        let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("QA succeeds");
        assert_eq!(
            result
                .issues
                .iter()
                .any(|issue| issue.rule_id == "empty_target"),
            expect_error,
            "target_present={present}: {:?}",
            result.issues
        );

        let batch = run_project_qa(&db, &PROJECT_ID, None).expect("project QA succeeds");
        assert_eq!(batch.results.len(), 1);
        assert_eq!(
            batch.results[0]
                .issues
                .iter()
                .any(|issue| issue.rule_id == "empty_target"),
            expect_error,
        );
    }
}

/// The lane's match gate says "no panic". Every rule in the default profile,
/// including the terminology projection that used to carry three `expect`s,
/// runs over adversarial stored glossary and segment content — astral planes,
/// combining marks, bidi controls, lone punctuation, an RTL target — and must
/// return, not unwind.
#[test]
fn adversarial_stored_content_never_panics_through_either_entry_point() {
    let db = Database::in_memory().expect("database");
    create_project(
        &db,
        PROJECT_ID,
        "en",
        "ar",
        QaProfile::default(),
        vec![GLOSSARY_ID],
    );
    create_file(&db, FILE_ID, PROJECT_ID);
    create_glossary(&db, GLOSSARY_ID, "en", "ar");

    // A glossary entry whose terms are themselves adversarial.
    let mut entry = create_entry(&db, ENTRY_ID, GLOSSARY_ID, "cat", "\u{202E}قطة\u{202C}");
    entry.source_synonyms = vec!["😀".to_owned(), "e\u{301}".to_owned()];
    entry.target_synonyms = vec!["\u{200B}".to_owned()];
    entry.forbidden_terms = vec!["هر".to_owned(), "\u{FFFD}".to_owned()];
    entry.exact_match = false;
    GlossaryRepository::new(&db)
        .update_entry(&entry)
        .expect("update adversarial entry");
    adopt_glossary_links(&db);

    let hostile = [
        ("cat", "\u{202E}قطة\u{202C}"),
        ("😀 cat <b>{0}</b> %1$s", "\u{FEFF}😀 هر <b>{0}</b> %1$s"),
        ("Cafe\u{301} 1,000 on 2024-01-15", "\u{5D0}\u{5D1} 1.000"),
        ("...", "\u{2028}\u{2029}\u{0}"),
        ("   ", "\u{3000}\u{3000}"),
        ("cat", "\u{200B}"),
    ];
    for (index, (source, target)) in hostile.iter().enumerate() {
        create_segment(
            &db,
            Uuid::from_u128(0x300 + index as u128),
            FILE_ID,
            PROJECT_ID,
            index as u32,
            source,
            target,
        );
    }

    for index in 0..hostile.len() {
        let id = Uuid::from_u128(0x300 + index as u128);
        let result = run_segment_qa(&db, &id, None).expect("QA returns rather than panicking");
        assert_spans_slice(&db, &id, &result);
    }

    let batch = run_project_qa(&db, &PROJECT_ID, None).expect("project QA returns");
    assert_eq!(batch.results.len(), hostile.len());
    for result in &batch.results {
        assert_spans_slice(&db, &result.segment_id, result);
    }
}

/// Generic over every fixture: an emitted span must slice its own string.
/// A span that lands mid-scalar panics on the slice, so this is the assertion.
fn assert_spans_slice(db: &Database, segment_id: &Uuid, result: &QaResult) {
    let segment = SegmentRepository::new(db)
        .get_segment(segment_id)
        .expect("load segment")
        .expect("segment exists");
    for issue in &result.issues {
        if let Some(span) = &issue.source_span {
            let _ = &segment.source[span.start..span.end];
        }
        if let Some(span) = &issue.target_span {
            let _ = &segment.target[span.start..span.end];
        }
    }
}

/// The locale the service resolves must actually reach the locale-sensitive
/// rules; otherwise `number_mismatch` is still guessing.
#[test]
fn project_locales_reach_the_number_rule() {
    let cases = [
        ("en", "en", "1.5", "15", true),
        ("en", "en", "1,000", "1000", false),
        ("en", "de", "1.5", "1,5", false),
        ("en", "de", "1,000", "1.000", false),
        ("en", "de", "1.5", "15", true),
    ];

    for (source_locale, target_locale, source, target, expect_finding) in cases {
        let db = Database::in_memory().expect("database");
        create_project(
            &db,
            PROJECT_ID,
            source_locale,
            target_locale,
            profile(vec![rule("number_mismatch", QaSeverity::Warning, true)]),
            Vec::new(),
        );
        create_file(&db, FILE_ID, PROJECT_ID);
        create_segment(&db, SEGMENT_ID, FILE_ID, PROJECT_ID, 0, source, target);

        let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("QA succeeds");
        assert_eq!(
            result
                .issues
                .iter()
                .any(|issue| issue.rule_id == "number_mismatch"),
            expect_finding,
            "{source_locale}->{target_locale}: {source:?} vs {target:?}: {:?}",
            result.issues
        );
    }
}

/// Item 6 through the service, where the scope actually has to be resolved
/// from `speaker_id`/`phase_id` against the cast.
#[test]
fn voice_splits_a_consistency_group_only_while_voice_is_enabled() {
    for voice_enabled in [false, true] {
        let db = Database::in_memory().expect("database");
        let mut project = Project::new(
            "Voice QA".to_owned(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            PathBuf::from("voice-qa"),
        );
        project.id = PROJECT_ID;
        project.settings.qa_profile =
            profile(vec![rule("inconsistent_translation", QaSeverity::Warning, true)]);
        project.settings.glossary_ids = Vec::new();
        project.settings.voice.enabled = voice_enabled;
        ProjectRepository::new(&db)
            .create_project(&project)
            .expect("create project");
        create_file(&db, FILE_ID, PROJECT_ID);

        let repo = crate::db::CharacterRepository::new(&db);
        let mut cast = Vec::new();
        for (key, name) in [("miyako", "Miyako"), ("kaoru", "Kaoru")] {
            let mut character = crate::models::Character::new(key.to_owned(), name.to_owned());
            character.id = Uuid::new_v4();
            repo.create_character(&character).expect("create character");
            let phase = crate::models::CharacterPhase::new(
                character.id,
                format!("{key}-p1"),
                "Act 1".to_owned(),
                0,
            );
            repo.create_phase(&phase).expect("create phase");
            cast.push((character.id, phase.id));
        }

        for (index, (target, (speaker_id, phase_id))) in
            ["嫌い。", "だいっきらい！"].iter().zip(cast).enumerate()
        {
            let mut segment =
                Segment::new(FILE_ID, PROJECT_ID, index as u32, "I hate it.".to_owned());
            segment.id = Uuid::from_u128(0x300 + index as u128);
            segment.target = (*target).to_owned();
            segment.target_present = true;
            segment.speaker_id = Some(speaker_id);
            segment.phase_id = Some(phase_id);
            SegmentRepository::new(&db)
                .create_segment(&segment)
                .expect("create segment");
        }

        let batch = run_project_qa(&db, &PROJECT_ID, None).expect("project QA succeeds");
        let reported = batch.results.iter().any(|result| {
            result
                .issues
                .iter()
                .any(|issue| issue.rule_id == "inconsistent_translation")
        });
        assert_eq!(
            reported, !voice_enabled,
            "voice_enabled={voice_enabled}: {:?}",
            batch.results
        );
    }
}

#[test]
fn selected_scope_ignores_unselected_contradictory_glossary() {
    let db = basic_fixture(terminology_profile());
    let unselected = Uuid::from_u128(0x401);
    create_glossary(&db, unselected, "en", "fr");
    let mut entry = create_entry(&db, Uuid::from_u128(0x501), unselected, "cat", "wrong");
    entry.forbidden_terms = vec!["chat".to_owned()];
    GlossaryRepository::new(&db)
        .update_entry(&entry)
        .expect("update contradictory entry");

    let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("QA succeeds");
    assert!(result.issues.is_empty(), "{:?}", result.issues);
}

#[test]
fn two_selected_glossaries_and_more_than_a_thousand_entries_are_loaded() {
    let db = Database::in_memory().expect("database");
    let second_glossary = Uuid::from_u128(0x402);
    create_project(
        &db,
        PROJECT_ID,
        "en",
        "fr",
        profile(vec![rule("missing_terminology", QaSeverity::Warning, true)]),
        vec![GLOSSARY_ID, second_glossary],
    );
    create_file(&db, FILE_ID, PROJECT_ID);
    create_segment(
        &db,
        SEGMENT_ID,
        FILE_ID,
        PROJECT_ID,
        0,
        "cat needle",
        "chat",
    );
    create_glossary(&db, GLOSSARY_ID, "en", "fr");
    create_glossary(&db, second_glossary, "en", "fr");
    create_entry(&db, ENTRY_ID, GLOSSARY_ID, "cat", "chat");
    adopt_glossary_links(&db);

    let mut conn = db.get().expect("connection");
    let tx = conn.transaction().expect("transaction");
    {
        let mut insert = tx
            .prepare(
                "INSERT INTO glossary_entries
                 (id, glossary_id, source_term, target_term, pos, status, source_definition,
                  target_definition, source_example, target_example, forbidden_terms,
                  source_synonyms, target_synonyms, subject, notes, case_sensitive, exact_match,
                  created_at, modified_at)
                 VALUES (?1, ?2, ?3, ?4, NULL, 'approved', NULL, NULL, NULL, NULL,
                         NULL, NULL, NULL, NULL, NULL, 0, 1, ?5, ?5)",
            )
            .expect("prepare insert");
        for index in 0..1001_u128 {
            let source = if index == 1000 {
                "needle".to_owned()
            } else {
                format!("irrelevant{index}")
            };
            insert
                .execute(params![
                    Uuid::from_u128(0x1000 + index).to_string(),
                    second_glossary.to_string(),
                    source,
                    "aiguille",
                    "2026-01-02T03:04:05Z"
                ])
                .expect("insert entry");
        }
    }
    tx.commit().expect("commit entries");
    drop(conn);

    let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("QA succeeds");
    assert_eq!(result.issues.len(), 1);
    assert_eq!(result.issues[0].rule_id, "missing_terminology");
    assert_eq!(result.issues[0].severity, QaSeverity::Warning);
    assert_eq!(result.issues[0].suggestion.as_deref(), Some("aiguille"));
    let span = result.issues[0].source_span.as_ref().expect("source span");
    assert_eq!((span.start, span.end), (4, 10));
}

#[test]
fn source_synonym_and_all_target_form_outcomes_use_real_recognition() {
    let db = basic_fixture(terminology_profile());
    let repo = GlossaryRepository::new(&db);
    let mut entry = repo
        .get_entry(&ENTRY_ID)
        .expect("read entry")
        .expect("entry");
    entry.source_synonyms = vec!["feline".to_owned()];
    entry.target_synonyms = vec!["minou".to_owned()];
    entry.forbidden_terms = vec!["félin".to_owned()];
    repo.update_entry(&entry).expect("update entry");

    for accepted in ["chat", "minou"] {
        let conn = db.get().expect("connection");
        conn.execute(
            "UPDATE segments SET source = 'feline', target = ?1, target_present = 1 WHERE id = ?2",
            params![accepted, SEGMENT_ID.to_string()],
        )
        .expect("update segment");
        drop(conn);
        let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("QA succeeds");
        assert!(result.issues.is_empty(), "{:?}", result.issues);
    }

    let conn = db.get().expect("connection");
    conn.execute(
        "UPDATE segments SET target = 'félin', target_present = 1 WHERE id = ?1",
        [SEGMENT_ID.to_string()],
    )
    .expect("update segment");
    drop(conn);
    let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("QA succeeds");
    assert_eq!(result.issues.len(), 2);
    assert_eq!(result.issues[0].rule_id, "missing_terminology");
    assert_eq!(result.issues[0].severity, QaSeverity::Warning);
    assert_eq!(result.issues[0].suggestion.as_deref(), Some("chat"));
    let source = result.issues[0].source_span.as_ref().expect("source span");
    assert_eq!((source.start, source.end), (0, 6));
    assert!(result.issues[0].target_span.is_none());
    assert!(!result.issues[0].auto_fixable);
    assert_eq!(result.issues[1].rule_id, "forbidden_terminology");
    assert_eq!(result.issues[1].severity, QaSeverity::Error);
    assert_eq!(result.issues[1].suggestion.as_deref(), Some("chat"));
    let target = result.issues[1].target_span.as_ref().expect("target span");
    assert_eq!((target.start, target.end), (0, 6));
    assert!(!result.issues[1].auto_fixable);
}

#[test]
fn unapproved_draft_is_excluded_before_irrelevant_fields_are_decoded() {
    let db = basic_fixture(terminology_profile());
    let draft_id = Uuid::from_u128(0x502);
    let conn = db.get().expect("connection");
    conn.execute(
        "INSERT INTO glossary_entries
         (id, glossary_id, source_term, target_term, status, forbidden_terms, source_synonyms,
          target_synonyms, case_sensitive, exact_match, created_at, modified_at)
         VALUES (?1, ?2, '', '', 'pending', '{broken', '{broken', '{broken', 7, 8,
                 'bad-time', 'bad-time')",
        params![draft_id.to_string(), GLOSSARY_ID.to_string()],
    )
    .expect("insert incomplete draft");
    drop(conn);

    let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("draft is excluded");
    assert!(result.issues.is_empty());
}

#[test]
fn corrupt_project_settings_never_fall_back_to_success() {
    for raw in [
        "[1,2]",
        "{broken",
        r#"{"glossary_ids":null}"#,
        r#"{"glossary_ids":"not-an-array"}"#,
        r#"{"qa_profile":null}"#,
    ] {
        let db = basic_fixture(terminology_profile());
        let conn = db.get().expect("connection");
        conn.execute(
            "UPDATE projects SET settings = ?1 WHERE id = ?2",
            params![raw, PROJECT_ID.to_string()],
        )
        .expect("corrupt settings");
        drop(conn);
        assert_corrupt(
            run_project_qa(&db, &PROJECT_ID, None).expect_err("corrupt settings must fail"),
        );
    }
}

#[test]
fn valid_empty_legacy_settings_uses_explicit_defaults() {
    let db = basic_fixture(terminology_profile());
    let conn = db.get().expect("connection");
    conn.execute(
        "UPDATE projects SET settings = '{}' WHERE id = ?1",
        [PROJECT_ID.to_string()],
    )
    .expect("write legacy settings");
    conn.execute(
        "UPDATE segments SET target = '', target_present = 0 WHERE id = ?1",
        [SEGMENT_ID.to_string()],
    )
    .expect("empty target");
    drop(conn);

    let prepared =
        prepare_segment_qa(&db, &SEGMENT_ID, None, || {}).expect("legacy defaults prepare");
    assert!(prepared.snapshot.is_some(), "default terminology rules run");
    assert!(snapshot_id(&prepared).starts_with(SNAPSHOT_ID_VERSION));
    let result = run_prepared_segment(prepared).expect("legacy defaults are valid");
    assert!(result
        .issues
        .iter()
        .any(|issue| issue.rule_id == "empty_target"));
}

#[test]
fn corrupt_approved_resource_fields_fail_strictly() {
    let mutations = [
        ("id = 'not-a-uuid'", false),
        ("forbidden_terms = '{broken'", false),
        ("source_synonyms = '[\"ok\", 7]'", false),
        ("target_synonyms = '{}'", false),
        ("status = 'mystery'", true),
        ("case_sensitive = 2", false),
        ("exact_match = -1", false),
        ("pos = 'mystery'", false),
        ("created_at = 'not-a-time'", false),
        ("modified_at = ''", false),
    ];

    for (set_clause, ignore_checks) in mutations {
        let db = basic_fixture(terminology_profile());
        let conn = db.get().expect("connection");
        if ignore_checks {
            conn.execute_batch("PRAGMA ignore_check_constraints = ON")
                .expect("disable checks for corrupt fixture");
        }
        conn.execute(
            &format!("UPDATE glossary_entries SET {set_clause} WHERE id = ?1"),
            [ENTRY_ID.to_string()],
        )
        .expect("corrupt resource");
        drop(conn);
        assert_corrupt(
            run_project_qa(&db, &PROJECT_ID, None)
                .expect_err("corrupt selected resource must fail"),
        );
    }
}

#[test]
fn corrupt_qa_consumed_segment_fields_fail_strictly() {
    let mutations = [
        ("id = 'not-a-uuid'", false),
        ("idx = -1", false),
        ("idx = 4294967296", false),
        ("edit_revision = -1", true),
        ("edit_revision = 9.223372036854776e18", false),
        ("locked = 2", false),
        ("staged = -1", false),
        ("status = 'mystery'", true),
        ("metadata = '{broken'", false),
        ("notes = '{}'", false),
        ("match_info = '[]'", false),
    ];

    for (set_clause, ignore_checks) in mutations {
        let db = basic_fixture(profile(Vec::new()));
        let conn = db.get().expect("connection");
        if ignore_checks {
            conn.execute_batch("PRAGMA ignore_check_constraints = ON")
                .expect("disable checks for corrupt fixture");
        }
        conn.execute(
            &format!("UPDATE segments SET {set_clause} WHERE id = ?1"),
            [SEGMENT_ID.to_string()],
        )
        .expect("corrupt segment");
        drop(conn);
        assert_corrupt(
            run_project_qa(&db, &PROJECT_ID, None).expect_err("corrupt segment must fail"),
        );
    }
}

#[test]
fn missing_and_incompatible_selected_glossaries_are_errors() {
    let missing_id = Uuid::from_u128(0x499);
    let db = Database::in_memory().expect("database");
    create_project(
        &db,
        PROJECT_ID,
        "en",
        "fr",
        terminology_profile(),
        vec![missing_id],
    );
    create_file(&db, FILE_ID, PROJECT_ID);
    // The links are the authority, and the foreign key means a link to a
    // glossary that does not exist cannot normally be written. This one is
    // seeded with the key off, because the error it triggers is exactly the
    // defence against a database where the key was not enforced.
    {
        let conn = db.get().expect("connection");
        conn.execute_batch("PRAGMA foreign_keys = OFF")
            .expect("relax foreign keys");
        conn.execute(
            "INSERT INTO project_glossary_links (project_id, glossary_id, priority)
             VALUES (?1, ?2, 0)",
            params![PROJECT_ID.to_string(), missing_id.to_string()],
        )
        .expect("seed dangling link");
        conn.execute_batch("PRAGMA foreign_keys = ON")
            .expect("restore foreign keys");
    }
    let error = run_project_qa(&db, &PROJECT_ID, None).expect_err("missing glossary must fail");
    assert!(matches!(
        error,
        QaServiceError::MissingSelectedGlossary(id) if id == missing_id
    ));

    for (source, target) in [("de", "fr"), ("fr", "en")] {
        let db = Database::in_memory().expect("database");
        create_project(
            &db,
            PROJECT_ID,
            "en",
            "fr",
            terminology_profile(),
            vec![GLOSSARY_ID],
        );
        create_file(&db, FILE_ID, PROJECT_ID);
        create_glossary(&db, GLOSSARY_ID, source, target);
        adopt_glossary_links(&db);
        let error =
            run_project_qa(&db, &PROJECT_ID, None).expect_err("incompatible glossary must fail");
        assert!(matches!(
            error,
            QaServiceError::IncompatibleSelectedGlossary { glossary_id, .. }
                if glossary_id == GLOSSARY_ID
        ));
    }
}

#[test]
fn mixed_case_equivalent_full_locales_are_accepted() {
    let db = Database::in_memory().expect("database");
    create_project(
        &db,
        PROJECT_ID,
        "en-US",
        "fr-FR",
        terminology_profile(),
        vec![GLOSSARY_ID],
    );
    create_file(&db, FILE_ID, PROJECT_ID);
    create_segment(&db, SEGMENT_ID, FILE_ID, PROJECT_ID, 0, "cat", "chat");
    create_glossary(&db, GLOSSARY_ID, "EN-us", "FR-fr");
    create_entry(&db, ENTRY_ID, GLOSSARY_ID, "cat", "chat");
    adopt_glossary_links(&db);

    let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("canonical locales match");
    assert!(result.issues.is_empty());
}

#[test]
fn invalid_project_locale_fails_when_terminology_is_enabled() {
    let db = basic_fixture(terminology_profile());
    let conn = db.get().expect("connection");
    conn.execute(
        "UPDATE projects SET target_lang = 'not_a_locale' WHERE id = ?1",
        [PROJECT_ID.to_string()],
    )
    .expect("invalidate locale");
    drop(conn);

    assert_corrupt(
        run_segment_qa(&db, &SEGMENT_ID, None).expect_err("invalid project locale must fail"),
    );
}

#[test]
fn project_and_file_scope_mismatch_is_rejected() {
    let db = Database::in_memory().expect("database");
    let other_project = Uuid::from_u128(0x101);
    let other_file = Uuid::from_u128(0x201);
    create_project(&db, PROJECT_ID, "en", "fr", profile(Vec::new()), Vec::new());
    create_project(
        &db,
        other_project,
        "en",
        "fr",
        profile(Vec::new()),
        Vec::new(),
    );
    create_file(&db, FILE_ID, PROJECT_ID);
    create_file(&db, other_file, other_project);
    create_segment(&db, SEGMENT_ID, other_file, PROJECT_ID, 0, "cat", "chat");

    let error = run_project_qa(&db, &PROJECT_ID, None).expect_err("scope mismatch must fail");
    assert!(matches!(
        error,
        QaServiceError::InconsistentProjectFileScope {
            project_id: PROJECT_ID,
            file_id,
            segment_id: SEGMENT_ID
        } if file_id == other_file
    ));
}

#[test]
fn missing_project_segment_and_valid_empty_project_are_distinct() {
    let db = Database::in_memory().expect("database");
    assert!(matches!(
        run_project_qa(&db, &PROJECT_ID, None),
        Err(QaServiceError::MissingProject(id)) if id == PROJECT_ID
    ));
    assert!(matches!(
        run_segment_qa(&db, &SEGMENT_ID, None),
        Err(QaServiceError::MissingSegment(id)) if id == SEGMENT_ID
    ));

    create_project(&db, PROJECT_ID, "en", "fr", profile(Vec::new()), Vec::new());
    let result = run_project_qa(&db, &PROJECT_ID, None).expect("empty project is valid");
    assert_eq!(result.total_segments, 0);
    assert_eq!(result.segments_with_errors, 0);
    assert_eq!(result.segments_with_warnings, 0);
    assert_eq!(result.segments_passed, 0);
    assert!(result.results.is_empty());
}

#[test]
fn stored_profile_is_effective_and_explicit_override_wins() {
    let db = basic_fixture(profile(vec![rule(
        "missing_terminology",
        QaSeverity::Error,
        true,
    )]));
    let conn = db.get().expect("connection");
    conn.execute(
        "UPDATE segments SET target = '', target_present = 0 WHERE id = ?1",
        [SEGMENT_ID.to_string()],
    )
    .expect("empty target");
    drop(conn);

    let stored = run_segment_qa(&db, &SEGMENT_ID, None).expect("stored profile");
    assert_eq!(stored.issues.len(), 1);
    assert_eq!(stored.issues[0].rule_id, "missing_terminology");
    assert_eq!(stored.issues[0].severity, QaSeverity::Error);

    let override_profile = profile(vec![rule("empty_target", QaSeverity::Note, true)]);
    let overridden =
        run_segment_qa(&db, &SEGMENT_ID, Some(override_profile)).expect("override profile");
    assert_eq!(overridden.issues.len(), 1);
    assert_eq!(overridden.issues[0].rule_id, "empty_target");
    assert_eq!(overridden.issues[0].severity, QaSeverity::Note);
}

#[test]
fn disabled_terminology_skips_corrupt_selected_resource() {
    let db = basic_fixture(profile(vec![rule("empty_target", QaSeverity::Error, true)]));
    let conn = db.get().expect("connection");
    conn.execute(
        "UPDATE glossary_entries SET forbidden_terms = '{broken' WHERE id = ?1",
        [ENTRY_ID.to_string()],
    )
    .expect("corrupt unused resource");
    conn.execute(
        "UPDATE segments SET target = '', target_present = 0 WHERE id = ?1",
        [SEGMENT_ID.to_string()],
    )
    .expect("empty target");
    conn.execute(
        "UPDATE projects SET source_lang = 'not_a_locale' WHERE id = ?1",
        [PROJECT_ID.to_string()],
    )
    .expect("invalid unused locale");
    drop(conn);

    let result = run_segment_qa(&db, &SEGMENT_ID, None).expect("resource is not loaded");
    assert_eq!(result.issues.len(), 1);
    assert_eq!(result.issues[0].rule_id, "empty_target");
}

#[test]
fn duplicate_selected_glossary_ids_are_corrupt_settings() {
    let db = basic_fixture(terminology_profile());
    let conn = db.get().expect("connection");
    let mut settings: serde_json::Value = conn
        .query_row(
            "SELECT settings FROM projects WHERE id = ?1",
            [PROJECT_ID.to_string()],
            |row| row.get::<_, String>(0),
        )
        .map(|raw| serde_json::from_str(&raw).expect("settings JSON"))
        .expect("settings");
    settings["glossary_ids"] = serde_json::json!([GLOSSARY_ID, GLOSSARY_ID]);
    conn.execute(
        "UPDATE projects SET settings = ?1 WHERE id = ?2",
        params![settings.to_string(), PROJECT_ID.to_string()],
    )
    .expect("write duplicate selection");
    drop(conn);

    assert_corrupt(
        run_project_qa(&db, &PROJECT_ID, None).expect_err("duplicate selected glossary must fail"),
    );
}

#[test]
fn batch_preserves_final_issue_counters_and_order() {
    let db = basic_fixture(terminology_profile());
    let second = Uuid::from_u128(0x301);
    create_segment(&db, second, FILE_ID, PROJECT_ID, 1, "cat", "félin");
    let repo = GlossaryRepository::new(&db);
    let mut entry = repo
        .get_entry(&ENTRY_ID)
        .expect("read entry")
        .expect("entry");
    entry.forbidden_terms = vec!["félin".to_owned()];
    repo.update_entry(&entry).expect("update entry");

    let result = run_project_qa(&db, &PROJECT_ID, None).expect("batch QA");
    assert_eq!(result.total_segments, 2);
    assert_eq!(result.segments_with_errors, 1);
    assert_eq!(result.segments_with_warnings, 0);
    assert_eq!(result.segments_passed, 1);
    assert_eq!(result.results[0].segment_id, SEGMENT_ID);
    assert_eq!(result.results[1].segment_id, second);
    assert_eq!(result.results[1].issues.len(), 2);
    assert_eq!(result.results[1].issues[0].rule_id, "missing_terminology");
    assert_eq!(result.results[1].issues[1].rule_id, "forbidden_terminology");
    assert_eq!(result.category_summary.get("Terminology"), Some(&2));
}

fn identity_database(reverse_entries: bool) -> Database {
    let db = Database::in_memory().expect("database");
    let second_entry = Uuid::from_u128(0x501);
    create_project(
        &db,
        PROJECT_ID,
        "en-US",
        "fr-FR",
        terminology_profile(),
        vec![GLOSSARY_ID],
    );
    create_glossary(&db, GLOSSARY_ID, "en-us", "fr-fr");
    let entries = if reverse_entries {
        [(second_entry, "dog", "chien"), (ENTRY_ID, "cat", "chat")]
    } else {
        [(ENTRY_ID, "cat", "chat"), (second_entry, "dog", "chien")]
    };
    for (id, source, target) in entries {
        create_entry(&db, id, GLOSSARY_ID, source, target);
    }
    adopt_glossary_links(&db);
    db
}

#[test]
fn snapshot_identity_is_deterministic_and_tracks_scope_and_recognition_content() {
    let first_db = identity_database(false);
    let second_db = identity_database(true);
    let first = prepare_project_qa(&first_db, &PROJECT_ID, None, || {}).expect("prepare first");
    let repeated =
        prepare_project_qa(&first_db, &PROJECT_ID, None, || {}).expect("prepare repeated");
    let permuted =
        prepare_project_qa(&second_db, &PROJECT_ID, None, || {}).expect("prepare permuted");
    assert_eq!(snapshot_id(&first), snapshot_id(&repeated));
    assert_eq!(snapshot_id(&first), snapshot_id(&permuted));

    let unchanged_modified_at: String = first_db
        .get()
        .expect("connection")
        .query_row(
            "SELECT modified_at FROM glossary_entries WHERE id = ?1",
            [ENTRY_ID.to_string()],
            |row| row.get(0),
        )
        .expect("timestamp");
    first_db
        .get()
        .expect("connection")
        .execute(
            "UPDATE glossary_entries SET target_term = 'minou', modified_at = ?1 WHERE id = ?2",
            params![unchanged_modified_at, ENTRY_ID.to_string()],
        )
        .expect("change content without timestamp");
    let changed_content =
        prepare_project_qa(&first_db, &PROJECT_ID, None, || {}).expect("changed content");
    assert_ne!(snapshot_id(&first), snapshot_id(&changed_content));

    // Scope is changed by linking, because the links are the authority.
    let second_glossary = Uuid::from_u128(0x401);
    create_glossary(&first_db, second_glossary, "en-US", "fr-FR");
    link_glossary_at(&first_db, PROJECT_ID, second_glossary, 1);
    let changed_scope =
        prepare_project_qa(&first_db, &PROJECT_ID, None, || {}).expect("changed scope");
    assert_ne!(snapshot_id(&changed_content), snapshot_id(&changed_scope));

    // Reordering the links is not a change of scope. Priority decides which
    // glossary is presented first when two define the same term; it does not
    // change which terms QA checks, so it must not invalidate the snapshot.
    crate::services::project_resources::set_glossary_link_priority(
        &first_db,
        &PROJECT_ID,
        &second_glossary,
        -1,
    )
    .expect("permute selection");
    let permuted_scope =
        prepare_project_qa(&first_db, &PROJECT_ID, None, || {}).expect("permuted scope");
    assert_eq!(snapshot_id(&changed_scope), snapshot_id(&permuted_scope));
}

#[test]
fn unapproved_draft_changes_do_not_change_recognition_identity() {
    let db = identity_database(false);
    let before = prepare_project_qa(&db, &PROJECT_ID, None, || {}).expect("before draft");
    let conn = db.get().expect("connection");
    conn.execute(
        "INSERT INTO glossary_entries
         (id, glossary_id, source_term, target_term, status, case_sensitive, exact_match,
          created_at, modified_at)
         VALUES (?1, ?2, 'draft one', 'brouillon', 'pending', 0, 1, ?3, ?3)",
        params![
            Uuid::from_u128(0x599).to_string(),
            GLOSSARY_ID.to_string(),
            "2026-01-02T03:04:05Z"
        ],
    )
    .expect("insert draft");
    drop(conn);
    let after_insert =
        prepare_project_qa(&db, &PROJECT_ID, None, || {}).expect("after draft insert");
    assert_eq!(snapshot_id(&before), snapshot_id(&after_insert));

    let conn = db.get().expect("connection");
    conn.execute(
        "UPDATE glossary_entries SET source_term = 'draft two', modified_at = '2030-01-01'
         WHERE id = ?1",
        [Uuid::from_u128(0x599).to_string()],
    )
    .expect("update draft");
    drop(conn);
    let after_update =
        prepare_project_qa(&db, &PROJECT_ID, None, || {}).expect("after draft update");
    assert_eq!(snapshot_id(&before), snapshot_id(&after_update));
}

#[test]
fn wal_reader_observes_one_snapshot_and_releases_it_before_recognition() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let path = temp.path().join("qa-wal.sqlite3");
    let db = Database::new(path.clone()).expect("database");
    let second_glossary = Uuid::from_u128(0x401);
    create_project(
        &db,
        PROJECT_ID,
        "en",
        "fr",
        profile(vec![rule("missing_terminology", QaSeverity::Error, true)]),
        vec![GLOSSARY_ID],
    );
    create_file(&db, FILE_ID, PROJECT_ID);
    create_segment(&db, SEGMENT_ID, FILE_ID, PROJECT_ID, 0, "old", "absent");
    create_glossary(&db, GLOSSARY_ID, "en", "fr");
    create_glossary(&db, second_glossary, "en", "fr");
    create_entry(&db, ENTRY_ID, GLOSSARY_ID, "old", "ancien");
    create_entry(
        &db,
        Uuid::from_u128(0x501),
        second_glossary,
        "placeholder",
        "placeholder-target",
    );
    adopt_glossary_links(&db);

    let (first_read_sender, first_read_receiver) = mpsc::channel();
    let (continue_sender, continue_receiver) = mpsc::channel();
    let reader_db = db.clone();
    let reader = thread::spawn(move || {
        prepare_project_qa(&reader_db, &PROJECT_ID, None, || {
            first_read_sender.send(()).expect("signal first read");
            continue_receiver.recv().expect("continue reader");
        })
        .expect("prepare old snapshot")
    });

    first_read_receiver
        .recv()
        .expect("reader reached first read");
    let mut writer = rusqlite::Connection::open(&path).expect("writer connection");
    writer
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .expect("configure writer");
    let writer_tx = writer.transaction().expect("writer transaction");
    // The selection is the links, so the concurrent writer changes those.
    writer_tx
        .execute(
            "DELETE FROM project_glossary_links WHERE project_id = ?1",
            [PROJECT_ID.to_string()],
        )
        .expect("clear project selection");
    writer_tx
        .execute(
            "INSERT INTO project_glossary_links (project_id, glossary_id, priority)
             VALUES (?1, ?2, 0)",
            params![PROJECT_ID.to_string(), second_glossary.to_string()],
        )
        .expect("update project selection");
    writer_tx
        .execute(
            "UPDATE segments SET source = 'new' WHERE id = ?1",
            [SEGMENT_ID.to_string()],
        )
        .expect("update segment");
    writer_tx
        .execute(
            "UPDATE glossary_entries SET source_term = 'new', target_term = 'nouveau'
             WHERE glossary_id = ?1",
            [second_glossary.to_string()],
        )
        .expect("update glossary content");
    writer_tx.commit().expect("commit concurrent changes");
    continue_sender.send(()).expect("release reader");

    let old_prepared = reader.join().expect("reader joins");
    assert_eq!(old_prepared.segments[0].source, "old");
    let old_identity = snapshot_id(&old_prepared).to_owned();

    let checkpoint: (i64, i64, i64) = writer
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .expect("checkpoint after preparation");
    assert_eq!(checkpoint.0, 0, "read transaction remained open");

    let old_result = run_prepared_project(old_prepared, None).expect("run old snapshot");
    assert_eq!(
        old_result.results[0].issues[0].suggestion.as_deref(),
        Some("ancien")
    );

    let new_prepared = prepare_project_qa(&db, &PROJECT_ID, None, || {}).expect("new snapshot");
    assert_eq!(new_prepared.segments[0].source, "new");
    assert_ne!(old_identity, snapshot_id(&new_prepared));
    let new_result = run_prepared_project(new_prepared, None).expect("run new snapshot");
    assert_eq!(
        new_result.results[0].issues[0].suggestion.as_deref(),
        Some("nouveau")
    );
}

// ====================================================================
// L05-04 item 3: adoption is faithful
// ====================================================================

/// A pre-existing project — glossaries named only in `settings.glossary_ids`,
/// no link rows — produces, once adopted, **exactly** the findings a project
/// whose glossaries were linked outright produces. Asserted on the findings
/// themselves, not on a count: a rule id, a severity, a span and a suggestion
/// each have to survive the change of authority.
#[test]
fn qa_on_an_adopted_pre_existing_project_finds_exactly_what_a_linked_one_finds() {
    /// Rule id, severity, source span, target span and suggestion — everything
    /// a caller renders.
    type Finding = (
        String,
        QaSeverity,
        Option<(usize, usize)>,
        Option<(usize, usize)>,
        Option<String>,
    );

    fn findings(db: &Database) -> Vec<Finding> {
        run_project_qa(db, &PROJECT_ID, None)
            .expect("QA succeeds")
            .results
            .into_iter()
            .flat_map(|result| result.issues)
            .map(|issue| {
                (
                    issue.rule_id,
                    issue.severity,
                    issue.source_span.map(|span| (span.start, span.end)),
                    issue.target_span.map(|span| (span.start, span.end)),
                    issue.suggestion,
                )
            })
            .collect()
    }

    /// The same corpus twice: `linked` is a project of the kind this slice
    /// creates, `adopted` is one of the kind that already exists.
    fn corpus(link_outright: bool) -> Database {
        let db = Database::in_memory().expect("database");
        let second_glossary = Uuid::from_u128(0x402);
        create_project(
            &db,
            PROJECT_ID,
            "en",
            "fr",
            terminology_profile(),
            // The mirror is written either way; only the links differ.
            vec![GLOSSARY_ID, second_glossary],
        );
        create_file(&db, FILE_ID, PROJECT_ID);
        create_segment(&db, SEGMENT_ID, FILE_ID, PROJECT_ID, 0, "cat", "chien");
        create_segment(
            &db,
            Uuid::from_u128(0x301),
            FILE_ID,
            PROJECT_ID,
            1,
            "the dog barks",
            "le chien aboie",
        );
        create_glossary(&db, GLOSSARY_ID, "en", "fr");
        create_glossary(&db, second_glossary, "en", "fr");
        create_entry(&db, ENTRY_ID, GLOSSARY_ID, "cat", "chat");
        let mut forbidden = create_entry(&db, Uuid::from_u128(0x502), second_glossary, "dog", "chien");
        forbidden.forbidden_terms = vec!["clebs".to_owned()];
        GlossaryRepository::new(&db)
            .update_entry(&forbidden)
            .expect("update entry");
        if link_outright {
            link_glossary_at(&db, PROJECT_ID, GLOSSARY_ID, 0);
            link_glossary_at(&db, PROJECT_ID, second_glossary, 1);
        } else {
            adopt_glossary_links(&db);
        }
        db
    }

    let linked = corpus(true);
    let adopted = corpus(false);

    let expected = findings(&linked);
    assert!(
        expected.iter().any(|finding| finding.0 == "missing_terminology"),
        "the fixture must actually produce a terminology finding: {expected:?}"
    );
    assert_eq!(findings(&adopted), expected);

    // And the second open changes nothing about them.
    adopt_glossary_links(&adopted);
    assert_eq!(findings(&adopted), expected);
}
