use std::collections::HashMap;
use std::path::PathBuf;

use super::*;
use crate::db::{GlossaryRepository, ProjectRepository};
use crate::models::{
    FileFormat, FileStats, Glossary, GlossaryEntry, LanguageCode, Project, ProjectFile,
    SegmentStatus,
};
use crate::services::{project_resources, terminology};

struct Fixture {
    db: Database,
    project_id: Uuid,
    file_id: Uuid,
}

/// An English to French project with one glossary linked: `cat` is `chat`,
/// and `minou` is forbidden for it.
fn fixture() -> Fixture {
    let db = Database::in_memory().expect("database");
    let project = Project::new(
        "QA review".to_owned(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("fr"),
        PathBuf::from("qa-review"),
    );
    ProjectRepository::new(&db).create_project(&project).expect("project");
    let now = chrono::Utc::now();
    let file_id = Uuid::new_v4();
    ProjectRepository::new(&db)
        .add_file(&ProjectFile {
            id: file_id,
            project_id: project.id,
            filename: "lines.txt".into(),
            format: FileFormat::Txt,
            relative_path: PathBuf::from("lines.txt"),
            imported_at: now,
            modified_at: now,
            stats: FileStats::default(),
            metadata: HashMap::new(),
        })
        .expect("file");
    let glossary = Glossary::new(
        "Client".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("fr"),
    );
    GlossaryRepository::new(&db).create_glossary(&glossary).expect("glossary");
    let mut entry = GlossaryEntry::new(glossary.id, "cat".into(), "chat".into());
    entry.forbidden_terms = vec!["minou".into()];
    GlossaryRepository::new(&db).add_entry(&entry).expect("entry");
    project_resources::link_glossary(&db, &project.id, &glossary.id, None).expect("link");
    Fixture { db, project_id: project.id, file_id }
}

fn segment(fixture: &Fixture, index: u32, source: &str, target: &str) -> Uuid {
    let mut segment = Segment::new(fixture.file_id, fixture.project_id, index, source.into());
    segment.target = target.into();
    segment.target_present = !target.is_empty();
    if !target.is_empty() {
        segment.status = SegmentStatus::Translated;
    }
    SegmentRepository::new(&fixture.db).create_segment(&segment).expect("segment");
    segment.id
}

/// H-15's done-criterion: the editor's highlight, QA and the MT hint use one
/// matcher, so for every text they agree on which terms are there. The
/// highlight is `recognize_project_text` (what the Slint source pane and the
/// `glossary_match` action show), QA is the stored-segment run, and the hint
/// is what an MT request carries.
///
/// Recognition is by whole token, case-folded. That is the behaviour, stated
/// here rather than changed: `cats` is not the term `cat` in a source, and a
/// target that says `chats` does not satisfy `chat`, so QA reports the
/// preferred term as missing.
#[test]
fn highlight_qa_and_the_mt_hint_recognise_the_same_terms() {
    let fixture = fixture();
    let cases: &[(&str, &str, usize, bool, bool)] = &[
        // source, target, source hits, missing-term finding, forbidden finding
        ("The cat sleeps.", "Le chat dort.", 1, false, false),
        ("The CAT sleeps.", "Le Chat dort.", 1, false, false),
        ("The cats sleep.", "Les chats dorment.", 0, false, false),
        ("The cat sleeps.", "Les chats dorment.", 1, true, false),
        ("The cat sleeps.", "Le minou dort.", 1, true, true),
        ("A cat and a cat.", "Un chat.", 2, false, false),
        ("Concatenate it.", "Concaténez-le.", 0, false, false),
    ];
    for (index, (source, target, hits, missing, forbidden)) in cases.iter().enumerate() {
        let id = segment(&fixture, index as u32, source, target);
        let highlight =
            terminology::recognize_project_text(&fixture.db, &fixture.project_id, source, Some(target))
                .expect("highlight");
        let hints = terminology::glossary_hints_for_source(&fixture.db, &fixture.project_id, source)
            .expect("hints");
        let qa = qa::run_segment_qa(&fixture.db, &id, None).expect("qa");
        let case = format!("{source:?} / {target:?}");

        assert_eq!(highlight.source_hits.len(), *hits, "{case}: highlight");
        assert_eq!(hints.len(), usize::from(*hits > 0), "{case}: MT hints");
        assert!(hints.iter().all(|hint| hint.source == "cat" && hint.target == "chat"), "{case}");
        let missing_spans: Vec<(usize, usize)> = qa
            .issues
            .iter()
            .filter(|issue| issue.rule_id == "missing_terminology")
            .filter_map(|issue| issue.source_span.as_ref().map(|span| (span.start, span.end)))
            .collect();
        assert_eq!(!missing_spans.is_empty(), *missing, "{case}: QA missing term {missing_spans:?}");
        // Where QA says a term is missing, it points at a span the highlight marks.
        for span in &missing_spans {
            assert!(
                highlight.source_hits.iter().any(|hit| (hit.span.start, hit.span.end) == *span),
                "{case}: QA flagged {span:?}, which the highlight does not mark"
            );
        }
        let forbidden_found = qa.issues.iter().any(|issue| issue.rule_id == "forbidden_terminology");
        assert_eq!(forbidden_found, *forbidden, "{case}: QA forbidden term");
        let forbidden_hit = highlight
            .target_hits
            .iter()
            .any(|hit| matches!(hit.form, crate::core::terminology::TargetForm::Forbidden { .. }));
        assert_eq!(forbidden_hit, *forbidden, "{case}: highlight forbidden term");
    }
}

#[test]
fn an_ignored_finding_is_kept_across_a_reopen_and_applies_to_its_text_only() {
    let fixture = fixture();
    let id = segment(&fixture, 0, "The cat sleeps.", "Les chats dorment");
    let findings = segment_findings(&fixture.db, &id, None).expect("findings");
    let missing = findings
        .iter()
        .find(|finding| finding.rule_id == "missing_terminology")
        .expect("the term is missing")
        .clone();
    assert!(missing.ignored.is_none() && !missing.blocking, "a warning does not block by default");
    let again = segment_findings(&fixture.db, &id, None).expect("findings");
    assert!(again.iter().any(|finding| finding.key == missing.key), "keys are stable across runs");

    // A dry run writes nothing.
    let preview = ignore_finding(&fixture.db, &id, &missing.key, "Plural is right here", "test:local", Commit::RollBack)
        .expect("preview");
    assert!(preview.changed);
    assert!(project_overrides(&fixture.db, &fixture.project_id).unwrap().is_empty());

    let receipt = ignore_finding(&fixture.db, &id, &missing.key, "Plural is right here", "test:local", Commit::Write)
        .expect("ignore");
    assert!(receipt.changed);
    let repeat = ignore_finding(&fixture.db, &id, &missing.key, "Plural is right here", "test:local", Commit::Write)
        .expect("repeat");
    assert!(!repeat.changed, "the same override again changes nothing");

    // What a reopened project sees: everything read from the database again.
    let reopened = file_findings(&fixture.db, &fixture.file_id).expect("file findings");
    let still = reopened.iter().find(|finding| finding.key == missing.key).expect("still reported");
    assert_eq!(still.ignored.as_ref().map(|o| o.reason.as_str()), Some("Plural is right here"));
    assert_eq!(still.ignored.as_ref().map(|o| o.actor_id.as_str()), Some("test:local"));

    // Another target is another text: the override does not follow it.
    let other = segment_findings(&fixture.db, &id, Some("Les chats dorment toujours")).expect("findings");
    let fresh = other.iter().find(|finding| finding.rule_id == "missing_terminology").expect("missing");
    assert!(fresh.ignored.is_none() && fresh.key != missing.key);

    // Refusals.
    assert!(matches!(
        ignore_finding(&fixture.db, &id, &missing.key, "  ", "test:local", Commit::Write),
        Err(QaReviewError::EmptyReason)
    ));
    assert!(matches!(
        ignore_finding(&fixture.db, &id, "qa1:nothing", "why", "test:local", Commit::Write),
        Err(QaReviewError::NotAFinding { .. })
    ));

    assert!(restore_finding(&fixture.db, &id, &missing.key, Commit::Write).unwrap());
    assert!(!restore_finding(&fixture.db, &id, &missing.key, Commit::Write).unwrap());
    let restored = segment_findings(&fixture.db, &id, None).expect("findings");
    assert!(restored.iter().all(|finding| finding.ignored.is_none()));
}

#[test]
fn a_blocking_finding_stops_a_confirm_until_it_is_fixed_or_ignored() {
    let fixture = fixture();
    let id = segment(&fixture, 0, "The cat sleeps.", "");
    // A forbidden term is an error, and the default profile blocks on errors.
    let blockers = confirm_blockers(&fixture.db, &id, "Le minou dort.").expect("check");
    assert!(blockers.iter().any(|finding| finding.rule_id == "forbidden_terminology"), "{blockers:?}");
    assert!(confirm_blockers(&fixture.db, &id, "Le chat dort.").expect("check").is_empty());
    // A warning alone does not block unless the profile says so.
    assert!(confirm_blockers(&fixture.db, &id, "Les chats dorment.").expect("check").is_empty());

    // Ignored on the stored text, it no longer blocks that text.
    SegmentRepository::new(&fixture.db)
        .update_segment_target(&id, "Le minou dort.", SegmentStatus::Translated)
        .unwrap();
    for finding in confirm_blockers(&fixture.db, &id, "Le minou dort.").unwrap() {
        ignore_finding(&fixture.db, &id, &finding.key, "The client asked for it", "test:local", Commit::Write).unwrap();
    }
    assert!(confirm_blockers(&fixture.db, &id, "Le minou dort.").unwrap().is_empty());

    // With blocking off in the profile, nothing blocks.
    let mut project = ProjectRepository::new(&fixture.db).get_project(&fixture.project_id).unwrap().unwrap();
    project.settings.qa_profile.block_on_error = false;
    ProjectRepository::new(&fixture.db).update_project(&project).unwrap();
    let other = segment(&fixture, 1, "A cat.", "");
    assert!(confirm_blockers(&fixture.db, &other, "Un minou.").unwrap().is_empty());
}
