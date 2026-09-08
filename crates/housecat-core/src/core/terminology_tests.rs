//! Tests registered by L00 after the initial terminology module compile recovers.

use std::collections::HashSet;

use super::terminology::{
    GlossarySnapshot, RecognitionError, SourceForm, TargetForm, TerminologyRecognitionRequest,
    TerminologyRecognizer,
};
use crate::models::{GlossaryEntry, TermStatus};
use uuid::Uuid;

fn utf16_offset(text: &str, utf8_offset: usize) -> usize {
    assert!(text.is_char_boundary(utf8_offset));
    text[..utf8_offset].encode_utf16().count()
}

fn source_form_name(form: SourceForm) -> &'static str {
    match form {
        SourceForm::Canonical => "canonical",
        SourceForm::Synonym { .. } => "source_synonym",
    }
}

fn target_form_name(form: TargetForm) -> &'static str {
    match form {
        TargetForm::Preferred => "preferred",
        TargetForm::AdmittedSynonym { .. } => "admitted_synonym",
        TargetForm::Forbidden { .. } => "forbidden",
    }
}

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
fn unapproved_entry_with_an_active_entry_id_cannot_leak_target_hits() {
    let approved = entry(20, "border", "境界");
    let mut pending = entry(20, "unused", "BAD");
    pending.status = TermStatus::Pending;
    pending.forbidden_terms = vec!["BAD".into()];

    let result = recognize(vec![approved, pending], "border", Some("BAD"), "en", "en");

    assert_eq!(result.source_hits.len(), 1);
    assert!(
        result.target_hits.is_empty(),
        "a pending duplicate ID must not inherit the approved entry's activation"
    );
}

#[test]
fn japanese_locale_matching_is_case_insensitive_for_identifier_boundaries() {
    let mut api = entry(21, "API", "API");
    api.case_sensitive = true;

    for source_locale in ["ja", "JA", "ja-JP", "JA-jp"] {
        let result = recognize(
            vec![api.clone()],
            "猫APIを使う。",
            None,
            source_locale,
            "en",
        );
        assert_eq!(
            result.source_hits.len(),
            1,
            "{source_locale} must select the Japanese identifier boundary policy"
        );
        assert_eq!(result.source_hits[0].matched_text, "API");
    }
}

#[test]
fn locale_parser_uses_icu_grammar_and_canonicalization() {
    for (input, canonical) in [
        ("en", "en"),
        ("ja", "ja"),
        ("JA-JP", "ja-JP"),
        ("zh-Hans", "zh-Hans"),
        ("sr-Latn-RS", "sr-Latn-RS"),
        ("ja-u-ca-japanese", "ja-u-ca-japanese"),
        ("ja-x-private", "ja-x-private"),
    ] {
        assert_eq!(
            super::terminology::parse_locale("source", input)
                .unwrap()
                .as_str(),
            canonical,
            "{input}"
        );
    }
    for invalid in ["ja-x", "ja-US-JP", "ja-u-", "ja-x-", "ja--JP"] {
        assert!(matches!(
            super::terminology::parse_locale("source", invalid),
            Err(RecognitionError::InvalidLocale { .. })
        ));
    }
}

#[test]
fn japanese_identifier_boundaries_cover_digits_underscores_and_marks() {
    let numeric = entry(22, "123", "123");
    let underscore = entry(23, "_id", "_id");
    let marked = entry(24, "API\u{0301}", "API");

    let numeric_hit = recognize(vec![numeric.clone()], "猫123を使う。", None, "ja", "en");
    assert_eq!(numeric_hit.source_hits.len(), 1);
    assert_eq!(
        (
            numeric_hit.source_hits[0].span.start,
            numeric_hit.source_hits[0].span.end
        ),
        (3, 6)
    );
    assert!(recognize(vec![numeric], "猫1234を使う。", None, "ja", "en")
        .source_hits
        .is_empty());

    assert_eq!(
        recognize(vec![underscore.clone()], "猫_idを使う。", None, "ja", "en")
            .source_hits
            .len(),
        1
    );
    assert!(
        recognize(vec![underscore], "猫_id_を使う。", None, "ja", "en")
            .source_hits
            .is_empty()
    );

    assert_eq!(
        recognize(
            vec![marked.clone()],
            "猫API\u{0301}を使う。",
            None,
            "ja",
            "en"
        )
        .source_hits
        .len(),
        1
    );
    assert!(
        recognize(vec![marked], "猫API\u{0301}xを使う。", None, "ja", "en")
            .source_hits
            .is_empty()
    );

    let api = entry(27, "API", "API");
    assert_eq!(
        recognize(vec![api.clone()], "猫APIαを使う。", None, "ja", "en")
            .source_hits
            .len(),
        1,
        "Greek is a cross-script delimiter for a Latin identifier"
    );
    assert!(
        recognize(vec![api], "x\u{20DD}APIを使う。", None, "ja", "en")
            .source_hits
            .is_empty(),
        "an enclosing mark continues the adjacent Latin identifier base"
    );
}

#[test]
fn japanese_mixed_terms_apply_identifier_checks_only_at_identifier_endpoints() {
    let api_cat = entry(25, "API猫", "api cat");
    assert_eq!(
        recognize(vec![api_cat.clone()], "API猫x", None, "ja", "en")
            .source_hits
            .len(),
        1,
        "the Japanese end uses a UniDic token boundary, not the preceding API script"
    );
    assert!(recognize(vec![api_cat], "xAPI猫", None, "ja", "en")
        .source_hits
        .is_empty());

    let cat_api = entry(26, "猫API", "cat api");
    assert_eq!(
        recognize(vec![cat_api.clone()], "猫APIを使う。", None, "ja", "en")
            .source_hits
            .len(),
        1
    );
    assert!(recognize(vec![cat_api], "猫APIxを使う。", None, "ja", "en")
        .source_hits
        .is_empty());
}

#[test]
fn japanese_token_spans_require_order_utf8_boundaries_and_matching_surfaces() {
    let valid =
        super::terminology::validate_japanese_token_spans("猫 dog", [(0, 3, "猫"), (4, 7, "dog")])
            .unwrap();
    assert_eq!((valid[0].start, valid[0].end), (0, 3));
    assert_eq!((valid[1].start, valid[1].end), (4, 7));

    for malformed in [
        vec![(0, 7, "猫")],
        vec![(1, 3, "猫")],
        vec![(3, 6, "dog"), (0, 3, "猫")],
        vec![(0, 3, "dog")],
    ] {
        assert!(matches!(
            super::terminology::validate_japanese_token_spans("猫dog", malformed),
            Err(RecognitionError::JapaneseTokenization(_))
        ));
    }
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
fn deterministic_generated_unicode_projection_corpus_preserves_original_spans() {
    // This is a bounded, deterministic corpus of normalization and full-fold equivalences. It
    // exercises the runtime atom-vs-whole projection guard; it is not a claim of exhaustive
    // Unicode conformance.
    let forms = [
        ("café", "Cafe\u{301}"),
        ("Å", "A\u{30A}"),
        ("à\u{315}", "a\u{315}\u{300}"),
        ("strasse", "Straße"),
        ("i\u{307}stanbul", "İstanbul"),
        ("σ", "Σ"),
        ("k", "K"),
    ];
    for (form_index, &(term, original_form)) in forms.iter().enumerate() {
        for prefix in ["", "😀 ", "prefix "] {
            for suffix in ["", ".", " 😀"] {
                let source = format!("{prefix}{original_form}{suffix}");
                let result = recognize(
                    vec![entry((700 + form_index) as u128, term, "target")],
                    &source,
                    None,
                    "en",
                    "en",
                );
                assert_eq!(
                    result.source_hits.len(),
                    1,
                    "term={term:?}, original={original_form:?}, source={source:?}"
                );
                let hit = &result.source_hits[0];
                assert_eq!(
                    &source[hit.span.start..hit.span.end],
                    original_form,
                    "term={term:?}, source={source:?}"
                );
                assert_eq!(hit.matched_text, original_form);
                assert_eq!(
                    [
                        utf16_offset(&source, hit.span.start),
                        utf16_offset(&source, hit.span.end)
                    ],
                    [
                        prefix.encode_utf16().count(),
                        prefix.encode_utf16().count() + original_form.encode_utf16().count()
                    ],
                    "term={term:?}, source={source:?}"
                );
            }
        }
    }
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
fn fixture_file_executes_all_eighteen_source_and_target_expectations() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../tests/acceptance/competitive/terminology/recognition-v1.json"
    ))
    .unwrap();
    assert_eq!(fixture["fixture_version"], "1.1");
    let mut entries = Vec::new();
    let mut entry_ids = HashSet::new();
    for (index, value) in fixture["entries"].as_array().unwrap().iter().enumerate() {
        let fixture_entry_id = value["id"].as_str().unwrap().to_owned();
        assert!(
            entry_ids.insert(fixture_entry_id.clone()),
            "duplicate fixture entry id: {fixture_entry_id}"
        );
        let mut item = entry(
            (100 + index) as u128,
            value["source_term"].as_str().unwrap(),
            value["target_term"].as_str().unwrap(),
        );
        item.case_sensitive = value["case_sensitive"].as_bool().unwrap();
        item.exact_match = value["exact_match"].as_bool().unwrap();
        item.source_synonyms = value["source_synonyms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        item.target_synonyms = value["target_synonyms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        item.forbidden_terms = value["forbidden_terms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        entries.push((
            fixture_entry_id,
            value["source_locale"].as_str().unwrap().to_owned(),
            item,
        ));
    }
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 18);
    let mut case_ids = HashSet::new();
    for case in cases {
        let case_id = case["id"].as_str().unwrap();
        assert!(
            case_ids.insert(case_id.to_owned()),
            "duplicate fixture case id: {case_id}"
        );
    }
    let case_inputs = fixture["case_inputs"]
        .as_object()
        .expect("case_inputs must be an object");
    assert_eq!(
        case_inputs.len(),
        cases.len(),
        "case_inputs must cover cases once"
    );
    for case_id in case_inputs.keys() {
        assert!(
            case_ids.contains(case_id),
            "unknown case_inputs key: {case_id}"
        );
    }
    let target_expectations = fixture["target_expectations"]
        .as_object()
        .expect("target_expectations must be an object");
    assert_eq!(
        target_expectations.len(),
        cases.len(),
        "target_expectations must cover cases once"
    );
    for case_id in target_expectations.keys() {
        assert!(
            case_ids.contains(case_id),
            "unknown target_expectations key: {case_id}"
        );
    }
    for case in cases {
        let case_id = case["id"].as_str().unwrap();
        let expected_source_hits = case["expected"]["highlighting"]["source_hits"]
            .as_array()
            .unwrap();
        let expected_target_hits = target_expectations
            .get(case_id)
            .unwrap_or_else(|| panic!("missing target_expectations for {case_id}"))
            .as_array()
            .unwrap_or_else(|| panic!("target_expectations for {case_id} must be an array"));
        let config = case_inputs
            .get(case_id)
            .unwrap_or_else(|| panic!("missing case_inputs for {case_id}"));
        let locale = config["source_locale"]
            .as_str()
            .unwrap_or_else(|| panic!("missing source_locale for {case_id}"));
        let target_locale = config["target_locale"]
            .as_str()
            .unwrap_or_else(|| panic!("missing target_locale for {case_id}"));
        let active = config["active_entry_ids"]
            .as_array()
            .unwrap_or_else(|| panic!("missing active_entry_ids for {case_id}"));
        let mut active_ids = HashSet::new();
        for active_id in active {
            let active_id = active_id
                .as_str()
                .unwrap_or_else(|| panic!("non-string active entry id for {case_id}"));
            assert!(
                active_ids.insert(active_id),
                "duplicate active entry id {active_id} for {case_id}"
            );
            assert!(
                entries.iter().any(|(id, _, _)| active_id == id.as_str()),
                "unknown active entry {active_id} for {case_id}"
            );
        }
        let source = case["source"].as_str().unwrap();
        let target = case["target"]
            .as_str()
            .unwrap_or_else(|| panic!("target is required for target expectations: {case_id}"));
        let snapshot = GlossarySnapshot::new(
            "fixture-v1.1",
            entries
                .iter()
                .filter(|(id, _, _)| active.iter().any(|value| value.as_str() == Some(id)))
                .map(|(_, _, entry)| entry.clone())
                .collect(),
        )
        .unwrap();
        let result = TerminologyRecognizer::recognize(TerminologyRecognitionRequest {
            source,
            target: Some(target),
            source_locale: locale,
            target_locale,
            snapshot: &snapshot,
        })
        .unwrap();
        assert_eq!(
            result.source_hits.len(),
            expected_source_hits.len(),
            "source hit count for {case_id}"
        );
        for (hit, expected) in result.source_hits.iter().zip(expected_source_hits) {
            let (_, _, entry) = entries
                .iter()
                .find(|(id, _, _)| id == expected["entry_id"].as_str().unwrap())
                .unwrap();
            assert_eq!(hit.entry_id, entry.id, "{case_id}");
            assert_eq!(
                source_form_name(hit.form),
                expected["form"].as_str().unwrap(),
                "source form for {case_id}"
            );
            assert_eq!(hit.matched_text, expected["text"].as_str().unwrap());
            assert_eq!(
                [hit.span.start, hit.span.end],
                [
                    expected["utf8"][0].as_u64().unwrap() as usize,
                    expected["utf8"][1].as_u64().unwrap() as usize
                ]
            );
            assert_eq!(
                [
                    utf16_offset(source, hit.span.start),
                    utf16_offset(source, hit.span.end)
                ],
                [
                    expected["utf16"][0].as_u64().unwrap() as usize,
                    expected["utf16"][1].as_u64().unwrap() as usize
                ],
                "source UTF-16 span for {case_id}"
            );
        }
        assert_eq!(
            result.target_hits.len(),
            expected_target_hits.len(),
            "target hit count for {case_id}"
        );
        for (hit, expected) in result.target_hits.iter().zip(expected_target_hits) {
            let (_, _, entry) = entries
                .iter()
                .find(|(id, _, _)| id == expected["entry_id"].as_str().unwrap())
                .unwrap_or_else(|| panic!("unknown target expected entry for {case_id}"));
            assert_eq!(hit.entry_id, entry.id, "{case_id}");
            assert_eq!(
                target_form_name(hit.form),
                expected["form"].as_str().unwrap(),
                "target form for {case_id}"
            );
            assert_eq!(hit.matched_text, expected["text"].as_str().unwrap());
            assert_eq!(
                [hit.span.start, hit.span.end],
                [
                    expected["utf8"][0].as_u64().unwrap() as usize,
                    expected["utf8"][1].as_u64().unwrap() as usize
                ],
                "target UTF-8 span for {case_id}"
            );
            assert_eq!(
                [
                    utf16_offset(target, hit.span.start),
                    utf16_offset(target, hit.span.end)
                ],
                [
                    expected["utf16"][0].as_u64().unwrap() as usize,
                    expected["utf16"][1].as_u64().unwrap() as usize
                ],
                "target UTF-16 span for {case_id}"
            );
        }
    }
}
