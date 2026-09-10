use super::*;
use crate::models::{GlossaryEntry, QaCategory, QaRuleSettings, TermStatus};

fn terminology_rule(
    id: &str,
    name: &str,
    category: QaCategory,
    severity: QaSeverity,
    enabled: bool,
) -> QaRule {
    QaRule {
        id: id.to_owned(),
        name: name.to_owned(),
        category,
        severity,
        enabled,
        settings: QaRuleSettings::default(),
    }
}

fn profile(rules: Vec<QaRule>) -> QaProfile {
    QaProfile {
        name: "Terminology tests".to_owned(),
        rules,
        auto_check: true,
        block_on_error: true,
        block_on_warning: false,
    }
}

fn glossary_entry(id: u128, source: &str, preferred: &str) -> GlossaryEntry {
    let glossary_id = Uuid::from_u128(0xfeed);
    let mut entry = GlossaryEntry::new(glossary_id, source.to_owned(), preferred.to_owned());
    entry.id = Uuid::from_u128(id);
    entry
}

fn snapshot(entries: Vec<GlossaryEntry>) -> GlossarySnapshot {
    GlossarySnapshot::new("qa-engine-test-snapshot", entries).expect("valid glossary snapshot")
}

/// An **absent** target when `target` is empty, and a present one otherwise.
///
/// The old body derived presence from emptiness, which cannot express the
/// present-empty pair at all. This preserves what every existing test here
/// meant — `segment("cat", "")` is the never-translated segment — and
/// [`segment_with_pair`] states the other case explicitly.
fn segment(source: &str, target: &str) -> Segment {
    segment_with_pair(source, target, !target.is_empty())
}

fn segment_with_pair(source: &str, target: &str, present: bool) -> Segment {
    assert!(present || target.is_empty(), "an absent target must be empty");
    let mut segment = Segment::new(
        Uuid::from_u128(0xf11e),
        Uuid::from_u128(0xcafe),
        0,
        source.to_owned(),
    );
    segment.target = target.to_owned();
    segment.target_present = present;
    segment
}

fn context<'a>(snapshot: &'a GlossarySnapshot) -> QaTerminologyContext<'a> {
    QaTerminologyContext {
        source_locale: "en",
        target_locale: "ja",
        snapshot,
    }
}

fn assert_span(span: Option<&TextSpan>, expected: Option<(usize, usize)>) {
    match (span, expected) {
        (Some(actual), Some((start, end))) => {
            assert_eq!(actual.start, start);
            assert_eq!(actual.end, end);
        }
        (None, None) => {}
        (actual, expected) => panic!("span mismatch: actual={actual:?}, expected={expected:?}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn assert_issue(
    issue: &QaIssue,
    rule_id: &str,
    rule_name: &str,
    category: QaCategory,
    severity: QaSeverity,
    source_span: Option<(usize, usize)>,
    target_span: Option<(usize, usize)>,
    suggestion: Option<&str>,
) {
    assert_eq!(issue.rule_id, rule_id);
    assert_eq!(issue.rule_name, rule_name);
    assert_eq!(issue.category, category);
    assert_eq!(issue.severity, severity);
    assert_span(issue.source_span.as_ref(), source_span);
    assert_span(issue.target_span.as_ref(), target_span);
    assert_eq!(issue.suggestion.as_deref(), suggestion);
    assert!(!issue.auto_fixable);
}

fn both_terminology_rules() -> Vec<QaRule> {
    vec![
        terminology_rule(
            "missing_terminology",
            "Missing preferred term",
            QaCategory::Terminology,
            QaSeverity::Warning,
            true,
        ),
        terminology_rule(
            "forbidden_terminology",
            "Forbidden target term",
            QaCategory::Terminology,
            QaSeverity::Error,
            true,
        ),
    ]
}

#[test]
fn canonical_and_source_synonym_accept_preferred_and_admitted_targets() {
    let mut entry = glossary_entry(1, "border", "境界");
    entry.source_synonyms = vec!["boundary".to_owned()];
    entry.target_synonyms = vec!["ボーダー".to_owned()];
    entry.forbidden_terms = vec!["境目".to_owned()];
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(both_terminology_rules()));
    let context = context(&snapshot);

    for candidate in [
        segment("Use the border.", "境界を使う。"),
        segment("Respect the boundary.", "境界を使う。"),
        segment("Use the border.", "ボーダーを使う。"),
        segment("Respect the boundary.", "ボーダーを使う。"),
    ] {
        let result = engine
            .check_segment_with_terminology(&candidate, &context)
            .expect("recognition succeeds");
        assert!(result.issues.is_empty(), "{:?}", result.issues);
        assert!(result.passed);
        assert_eq!(result.max_severity, None);
    }
}

#[test]
fn missing_and_forbidden_coexist_in_profile_rule_order() {
    let mut entry = glossary_entry(2, "border", "境界");
    entry.forbidden_terms = vec!["境目".to_owned()];
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(both_terminology_rules()));
    let candidate = segment("Use border.", "境目");

    let result = engine
        .check_segment_with_terminology(&candidate, &context(&snapshot))
        .expect("recognition succeeds");

    assert_eq!(result.issues.len(), 2);
    assert_issue(
        &result.issues[0],
        "missing_terminology",
        "Missing preferred term",
        QaCategory::Terminology,
        QaSeverity::Warning,
        Some((4, 10)),
        None,
        Some("境界"),
    );
    assert!(result.issues[0].message.contains("border"));
    assert!(result.issues[0].message.contains("境界"));
    assert_issue(
        &result.issues[1],
        "forbidden_terminology",
        "Forbidden target term",
        QaCategory::Terminology,
        QaSeverity::Error,
        Some((4, 10)),
        Some((0, 6)),
        Some("境界"),
    );
    assert!(result.issues[1].message.contains("境目"));
    assert!(result.issues[1].message.contains("境界"));
    assert!(!result.passed);
    assert_eq!(result.max_severity, Some(QaSeverity::Error));
}

#[test]
fn preferred_and_forbidden_target_emits_only_forbidden() {
    let mut entry = glossary_entry(3, "border", "境界");
    entry.forbidden_terms = vec!["境目".to_owned()];
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(both_terminology_rules()));
    let candidate = segment("border", "境界と境目");

    let result = engine
        .check_segment_with_terminology(&candidate, &context(&snapshot))
        .expect("recognition succeeds");

    assert_eq!(result.issues.len(), 1);
    assert_issue(
        &result.issues[0],
        "forbidden_terminology",
        "Forbidden target term",
        QaCategory::Terminology,
        QaSeverity::Error,
        Some((0, 6)),
        Some((9, 15)),
        Some("境界"),
    );
}

#[test]
fn source_trigger_and_approval_gate_all_target_findings() {
    let mut approved = glossary_entry(4, "border", "境界");
    approved.forbidden_terms = vec!["境目".to_owned()];
    let mut pending = glossary_entry(5, "window", "窓");
    pending.forbidden_terms = vec!["ウィンドウ".to_owned()];
    pending.status = TermStatus::Pending;
    let snapshot = snapshot(vec![approved, pending]);
    let engine = QaEngine::new(profile(both_terminology_rules()));

    let no_source_trigger = engine
        .check_segment_with_terminology(
            &segment("Open the door.", "境目を開く。"),
            &context(&snapshot),
        )
        .expect("recognition succeeds");
    assert!(no_source_trigger.issues.is_empty());

    let unapproved = engine
        .check_segment_with_terminology(
            &segment("Open the window.", "ウィンドウを開く。"),
            &context(&snapshot),
        )
        .expect("recognition succeeds");
    assert!(unapproved.issues.is_empty());
}

#[test]
fn target_hit_for_another_entry_does_not_satisfy_missing_entry() {
    let first = glossary_entry(6, "alpha", "one");
    let second = glossary_entry(7, "beta", "two");
    let snapshot = snapshot(vec![first, second]);
    let engine = QaEngine::new(profile(vec![terminology_rule(
        "missing_terminology",
        "Missing",
        QaCategory::Terminology,
        QaSeverity::Error,
        true,
    )]));

    let result = engine
        .check_segment_with_terminology(&segment("alpha beta", "two"), &context(&snapshot))
        .expect("recognition succeeds");

    assert_eq!(result.issues.len(), 1);
    assert_issue(
        &result.issues[0],
        "missing_terminology",
        "Missing",
        QaCategory::Terminology,
        QaSeverity::Error,
        Some((0, 5)),
        None,
        Some("one"),
    );
}

#[test]
fn repeated_sources_and_forbidden_targets_keep_occurrence_multiplicity() {
    let mut entry = glossary_entry(8, "cat", "feline");
    entry.forbidden_terms = vec!["kitty".to_owned()];
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(both_terminology_rules()));

    let result = engine
        .check_segment_with_terminology(&segment("cat cat", "kitty kitty"), &context(&snapshot))
        .expect("recognition succeeds");

    assert_eq!(result.issues.len(), 4);
    assert_issue(
        &result.issues[0],
        "missing_terminology",
        "Missing preferred term",
        QaCategory::Terminology,
        QaSeverity::Warning,
        Some((0, 3)),
        None,
        Some("feline"),
    );
    assert_issue(
        &result.issues[1],
        "missing_terminology",
        "Missing preferred term",
        QaCategory::Terminology,
        QaSeverity::Warning,
        Some((4, 7)),
        None,
        Some("feline"),
    );
    for (issue, target_span) in result.issues[2..].iter().zip([Some((0, 5)), Some((6, 11))]) {
        assert_issue(
            issue,
            "forbidden_terminology",
            "Forbidden target term",
            QaCategory::Terminology,
            QaSeverity::Error,
            Some((0, 3)),
            target_span,
            Some("feline"),
        );
    }
}

#[test]
fn identical_configured_forbidden_forms_remain_distinct() {
    let mut entry = glossary_entry(14, "cat", "feline");
    entry.forbidden_terms = vec!["kitty".to_owned(), "kitty".to_owned()];
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(vec![terminology_rule(
        "forbidden_terminology",
        "Forbidden",
        QaCategory::Terminology,
        QaSeverity::Error,
        true,
    )]));

    let result = engine
        .check_segment_with_terminology(&segment("cat", "kitty"), &context(&snapshot))
        .expect("recognition succeeds");

    assert_eq!(result.issues.len(), 2);
    for issue in &result.issues {
        assert_issue(
            issue,
            "forbidden_terminology",
            "Forbidden",
            QaCategory::Terminology,
            QaSeverity::Error,
            Some((0, 3)),
            Some((0, 5)),
            Some("feline"),
        );
    }
}

#[test]
fn disabled_rules_severity_overrides_and_repeated_rules_are_independent() {
    let mut entry = glossary_entry(9, "cat", "feline");
    entry.forbidden_terms = vec!["kitty".to_owned()];
    let snapshot = snapshot(vec![entry]);
    let candidate = segment("cat", "kitty");

    let forbidden_only = QaEngine::new(profile(vec![
        terminology_rule(
            "missing_terminology",
            "Disabled missing",
            QaCategory::Terminology,
            QaSeverity::Error,
            false,
        ),
        terminology_rule(
            "forbidden_terminology",
            "Forbidden note override",
            QaCategory::Formatting,
            QaSeverity::Note,
            true,
        ),
    ]))
    .check_segment_with_terminology(&candidate, &context(&snapshot))
    .expect("recognition succeeds");
    assert_eq!(forbidden_only.issues.len(), 1);
    assert_issue(
        &forbidden_only.issues[0],
        "forbidden_terminology",
        "Forbidden note override",
        QaCategory::Formatting,
        QaSeverity::Note,
        Some((0, 3)),
        Some((0, 5)),
        Some("feline"),
    );

    let repeated_missing = QaEngine::new(profile(vec![
        terminology_rule(
            "missing_terminology",
            "First missing",
            QaCategory::Terminology,
            QaSeverity::Warning,
            true,
        ),
        terminology_rule(
            "forbidden_terminology",
            "Disabled forbidden",
            QaCategory::Terminology,
            QaSeverity::Error,
            false,
        ),
        terminology_rule(
            "missing_terminology",
            "Second missing",
            QaCategory::Consistency,
            QaSeverity::Error,
            true,
        ),
    ]))
    .check_segment_with_terminology(&candidate, &context(&snapshot))
    .expect("recognition succeeds");
    assert_eq!(repeated_missing.issues.len(), 2);
    assert_issue(
        &repeated_missing.issues[0],
        "missing_terminology",
        "First missing",
        QaCategory::Terminology,
        QaSeverity::Warning,
        Some((0, 3)),
        None,
        Some("feline"),
    );
    assert_issue(
        &repeated_missing.issues[1],
        "missing_terminology",
        "Second missing",
        QaCategory::Consistency,
        QaSeverity::Error,
        Some((0, 3)),
        None,
        Some("feline"),
    );
}

/// The absent target `("", 0)`: nobody has translated this, so the preferred
/// term really is missing. Unchanged by the presence work — see
/// `present_empty_target_creates_no_terminology_issue` for the other half of
/// the pair, which the old helper could not express.
#[test]
fn empty_target_still_creates_a_missing_issue() {
    let entry = glossary_entry(10, "cat", "猫");
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(vec![terminology_rule(
        "missing_terminology",
        "Missing",
        QaCategory::Terminology,
        QaSeverity::Error,
        true,
    )]));

    let result = engine
        .check_segment_with_terminology(&segment("cat", ""), &context(&snapshot))
        .expect("recognition succeeds");

    assert_eq!(result.issues.len(), 1);
    assert_issue(
        &result.issues[0],
        "missing_terminology",
        "Missing",
        QaCategory::Terminology,
        QaSeverity::Error,
        Some((0, 3)),
        None,
        Some("猫"),
    );
}

#[test]
fn present_empty_target_creates_no_terminology_issue() {
    let entry = glossary_entry(15, "cat", "猫");
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(vec![terminology_rule(
        "missing_terminology",
        "Missing",
        QaCategory::Terminology,
        QaSeverity::Error,
        true,
    )]));

    let result = engine
        .check_segment_with_terminology(&segment_with_pair("cat", "", true), &context(&snapshot))
        .expect("recognition succeeds");

    assert!(result.issues.is_empty(), "{:?}", result.issues);
}

#[test]
fn astral_and_combining_spans_slice_the_original_source_and_target() {
    let mut entry = glossary_entry(11, "café", "coffeehouse");
    entry.forbidden_terms = vec!["é".to_owned()];
    entry.exact_match = false;
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(both_terminology_rules()));
    let candidate = segment("😀 Cafe\u{301}", "😀 e\u{301}");

    let result = engine
        .check_segment_with_terminology(&candidate, &context(&snapshot))
        .expect("recognition succeeds");

    assert_eq!(result.issues.len(), 2);
    assert_issue(
        &result.issues[0],
        "missing_terminology",
        "Missing preferred term",
        QaCategory::Terminology,
        QaSeverity::Warning,
        Some((5, 11)),
        None,
        Some("coffeehouse"),
    );
    assert_eq!(&candidate.source[5..11], "Cafe\u{301}");
    assert_issue(
        &result.issues[1],
        "forbidden_terminology",
        "Forbidden target term",
        QaCategory::Terminology,
        QaSeverity::Error,
        Some((5, 11)),
        Some((5, 8)),
        Some("coffeehouse"),
    );
    assert_eq!(&candidate.target[5..8], "e\u{301}");
}

#[test]
fn malformed_locale_aborts_the_whole_batch() {
    let entry = glossary_entry(12, "cat", "猫");
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(vec![terminology_rule(
        "missing_terminology",
        "Missing",
        QaCategory::Terminology,
        QaSeverity::Error,
        true,
    )]));
    let segments = vec![segment("cat", "猫"), segment("cat", "")];
    let bad_context = QaTerminologyContext {
        source_locale: "not_a_locale",
        target_locale: "ja",
        snapshot: &snapshot,
    };

    let error = engine
        .check_batch_with_terminology(&segments, &bad_context)
        .expect_err("the batch must not return partial success");
    assert_eq!(
        error,
        RecognitionError::InvalidLocale {
            side: "source",
            value: "not_a_locale".to_owned(),
        }
    );
}

#[test]
fn profiles_without_terminology_rules_skip_invalid_locale_recognition() {
    let snapshot = snapshot(Vec::new());
    let engine = QaEngine::new(profile(vec![terminology_rule(
        "empty_target",
        "Empty target",
        QaCategory::Completeness,
        QaSeverity::Error,
        true,
    )]));
    let invalid_context = QaTerminologyContext {
        source_locale: "not_a_locale",
        target_locale: "also_not_a_locale",
        snapshot: &snapshot,
    };

    let batch = engine
        .check_batch_with_terminology(&[segment("source", "")], &invalid_context)
        .expect("terminology recognition is not invoked");

    assert_eq!(batch.total_segments, 1);
    assert_eq!(batch.segments_with_errors, 1);
    assert_eq!(batch.results[0].issues.len(), 1);
    assert_eq!(batch.results[0].issues[0].rule_id, "empty_target");
}

#[test]
fn batch_keeps_inconsistency_and_recomputes_complete_counts() {
    let entry = glossary_entry(13, "cat", "feline");
    let snapshot = snapshot(vec![entry]);
    let engine = QaEngine::new(profile(vec![
        terminology_rule(
            "missing_terminology",
            "Missing",
            QaCategory::Terminology,
            QaSeverity::Error,
            true,
        ),
        terminology_rule(
            "inconsistent_translation",
            "Inconsistent",
            QaCategory::Consistency,
            QaSeverity::Warning,
            true,
        ),
    ]));
    let segments = vec![
        segment("repeat", "one"),
        segment("repeat", "two"),
        segment("cat", "dog"),
    ];

    let batch = engine
        .check_batch_with_terminology(&segments, &context(&snapshot))
        .expect("batch succeeds");

    assert_eq!(batch.total_segments, 3);
    assert_eq!(batch.segments_with_errors, 1);
    assert_eq!(batch.segments_with_warnings, 2);
    assert_eq!(batch.segments_passed, 0);
    assert_eq!(batch.results.len(), 3);
    assert_eq!(batch.category_summary.get("Terminology"), Some(&1));
    assert_eq!(batch.category_summary.get("Consistency"), Some(&2));
    for result in &batch.results[..2] {
        assert!(result.passed);
        assert_eq!(result.max_severity, Some(QaSeverity::Warning));
        assert_eq!(result.issues.len(), 1);
        assert_eq!(result.issues[0].rule_id, "inconsistent_translation");
    }
    assert!(!batch.results[2].passed);
    assert_eq!(batch.results[2].max_severity, Some(QaSeverity::Error));
    assert_issue(
        &batch.results[2].issues[0],
        "missing_terminology",
        "Missing",
        QaCategory::Terminology,
        QaSeverity::Error,
        Some((0, 3)),
        None,
        Some("feline"),
    );
}
