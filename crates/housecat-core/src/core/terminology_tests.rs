//! Tests registered by L00 after the initial terminology module compile recovers.

use super::terminology::{
    GlossarySnapshot, RecognitionError, SourceForm, TargetForm, TerminologyRecognitionRequest,
    TerminologyRecognizer,
};
use crate::models::{GlossaryEntry, TermStatus};
use uuid::Uuid;

fn entry(id: u128, source: &str, target: &str) -> GlossaryEntry {
    let mut entry = GlossaryEntry::new(Uuid::from_u128(id), source.into(), target.into());
    entry.id = Uuid::from_u128(id);
    entry.status = TermStatus::Approved;
    entry
}
fn recognize(
    entries: Vec<GlossaryEntry>,
    source: &str,
    target: Option<&str>,
    source_locale: &str,
    target_locale: &str,
) -> super::terminology::TerminologyRecognition {
    let snapshot = GlossarySnapshot::new("fixture-content-v1", entries).unwrap();
    TerminologyRecognizer::recognize(TerminologyRecognitionRequest {
        source,
        target,
        source_locale,
        target_locale,
        snapshot: &snapshot,
    })
    .unwrap()
}

#[test]
fn public_path_canonical_synonym_and_target_forms() {
    let mut border = entry(1, "border", "境界");
    border.source_synonyms = vec!["boundary".into()];
    border.target_synonyms = vec!["ボーダー".into()];
    border.forbidden_terms = vec!["境目".into()];
    let result = recognize(
        vec![border],
        "border and boundary",
        Some("境界、ボーダー、境目"),
        "en",
        "ja",
    );
    assert_eq!(result.source_hits.len(), 2);
    assert_eq!(result.source_hits[0].form, SourceForm::Canonical);
    assert_eq!(result.source_hits[1].form, SourceForm::Synonym { index: 0 });
    assert!(result
        .target_hits
        .iter()
        .any(|hit| hit.form == TargetForm::Preferred));
    assert!(result
        .target_hits
        .iter()
        .any(|hit| hit.form == TargetForm::AdmittedSynonym { index: 0 }));
    assert!(result
        .target_hits
        .iter()
        .any(|hit| hit.form == TargetForm::Forbidden { index: 0 }));
}

#[test]
fn source_only_suppresses_target_and_irrelevant_forbidden_hits() {
    let mut term = entry(2, "server", "サーバー");
    term.forbidden_terms = vec!["サーバ".into()];
    let source_only = recognize(vec![term.clone()], "server", None, "en", "ja");
    assert_eq!(source_only.source_hits.len(), 1);
    assert!(source_only.target_hits.is_empty());
    let irrelevant = recognize(vec![term], "window", Some("サーバ"), "en", "ja");
    assert!(irrelevant.source_hits.is_empty() && irrelevant.target_hits.is_empty());
}

#[test]
fn full_fold_spans_are_original_utf8_and_atom_splits_do_not_match() {
    let result = recognize(
        vec![entry(3, "strasse", "street")],
        "Die Straße.",
        Some("street"),
        "de",
        "en",
    );
    assert_eq!(result.source_hits[0].span.start, 4);
    assert_eq!(result.source_hits[0].span.end, 11);
    assert_eq!(result.source_hits[0].matched_text, "Straße");
    let partial = recognize(vec![entry(4, "s", "s")], "ß", None, "de", "en");
    assert!(partial.source_hits.is_empty());
}

#[test]
fn validation_excludes_unapproved_but_rejects_approved_empty_and_duplicates() {
    let mut excluded = entry(5, "", "");
    excluded.status = TermStatus::Pending;
    assert!(GlossarySnapshot::new("v", vec![excluded]).is_ok());
    assert!(matches!(
        GlossarySnapshot::new("v", vec![entry(6, "", "x")]),
        Err(RecognitionError::EmptyApprovedTerm { .. })
    ));
    assert!(matches!(
        GlossarySnapshot::new("v", vec![entry(7, "a", "b"), entry(7, "c", "d")]),
        Err(RecognitionError::DuplicateEntry(_))
    ));
}

#[test]
fn non_japanese_boundaries_and_astral_utf8_spans() {
    let result = recognize(
        vec![entry(8, "API", "API")],
        "😀 API APIs",
        None,
        "en",
        "ja",
    );
    assert_eq!(result.source_hits.len(), 1);
    assert_eq!(
        (
            result.source_hits[0].span.start,
            result.source_hits[0].span.end
        ),
        (5, 8)
    );
}

#[test]
fn contains_matching_returns_overlapping_original_spans() {
    let mut term = entry(9, "ana", "ana");
    term.exact_match = false;
    let result = recognize(vec![term], "banana", None, "en", "en");
    assert_eq!(result.source_hits.len(), 2);
    assert_eq!(
        (
            result.source_hits[0].span.start,
            result.source_hits[0].span.end
        ),
        (1, 4)
    );
    assert_eq!(
        (
            result.source_hits[1].span.start,
            result.source_hits[1].span.end
        ),
        (3, 6)
    );
}

#[test]
fn fixture_file_has_all_eighteen_contract_cases() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/acceptance/competitive/terminology/recognition-v1.json"
    ))
    .unwrap();
    assert_eq!(fixture["fixture_version"], "1.1");
    assert_eq!(fixture["cases"].as_array().unwrap().len(), 18);
}
