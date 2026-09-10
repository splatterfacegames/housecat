//! One positive and one negative fixture for every QA rule, a generic
//! assertion that no emitted span can fail to slice its own string, and an RTL
//! fixture set.
//!
//! Fifteen of the twenty-six rules had no test at all, and neither RTL nor any
//! bidi content was seeded anywhere despite the lane's match gate naming RTL
//! explicitly. Where writing the negative fixture exposed a defect, the case
//! asserts **today's** behaviour and says in its own comment that today's
//! behaviour is wrong; those are reported, not silently fixed, because they are
//! outside items 1-6 of this packet.

use super::*;
use crate::models::{default_qa_rules, QaCategory};

/// One rule, one segment, one expected verdict.
struct Case {
    rule: &'static str,
    source: &'static str,
    target: &'static str,
    /// `true` when the rule must report this segment.
    expect: bool,
    /// Presence. Only the `empty_target` fixtures need to state it.
    present: bool,
    /// Why this case exists, in the words of the report it feeds.
    note: &'static str,
}

const fn case(rule: &'static str, source: &'static str, target: &'static str, expect: bool) -> Case {
    Case {
        rule,
        source,
        target,
        expect,
        present: true,
        note: "",
    }
}

const fn noted(
    rule: &'static str,
    source: &'static str,
    target: &'static str,
    expect: bool,
    note: &'static str,
) -> Case {
    Case {
        rule,
        source,
        target,
        expect,
        present: true,
        note,
    }
}

/// Every rule that a single segment can decide on its own. `inconsistent_translation`
/// needs a batch and the two terminology rules need a glossary snapshot; those
/// three are covered in `tests` and `terminology_tests` respectively, and
/// `every_rule_has_a_positive_and_a_negative_fixture` checks that nothing has
/// quietly fallen out of both places.
const CASES: &[Case] = &[
    // --- Completeness ---
    Case {
        rule: "empty_target",
        source: "Hello",
        target: "",
        expect: true,
        present: false,
        note: "absent target: nobody translated this",
    },
    Case {
        rule: "empty_target",
        source: "Hello",
        target: "",
        expect: false,
        present: true,
        note: "present-empty target: a decision, not an omission",
    },
    case("untranslated", "Hello", "Hello", true),
    case("untranslated", "Hello", "Bonjour", false),
    // --- Consistency ---
    case("leading_trailing_spaces", " Hello ", "Bonjour", true),
    noted(
        "leading_trailing_spaces",
        " Hello ",
        "\u{3000}こんにちは\u{3000}",
        false,
        "one ideographic space is one space (item 4)",
    ),
    case("double_spaces", "Hello world", "Bonjour  monde", true),
    case("double_spaces", "Hello  world", "Bonjour  monde", false),
    case("capitalization", "Hello world", "bonjour monde", true),
    case("capitalization", "Hello world", "Bonjour monde", false),
    case("double_word", "Very good", "très très bien", true),
    case("double_word", "Very good", "très bien", false),
    noted(
        "double_word",
        "Very very good",
        "とてもとてもいい",
        false,
        "DEFECT: split_whitespace tokenisation makes this rule inert for \
         Japanese, Chinese and Thai — the repetition is real and unreported",
    ),
    case("suspicious_characters", "Hello", "Bonjour\u{200B}", true),
    case("suspicious_characters", "Hello\u{200B}", "Bonjour\u{200B}", false),
    // --- Punctuation ---
    case("ending_punctuation", "Hello.", "Bonjour", true),
    case("ending_punctuation", "Hello.", "Bonjour.", false),
    case("bracket_balance", "Hi (there)", "Salut (là", true),
    case("bracket_balance", "Hi (there)", "Salut (là)", false),
    case("repeated_punctuation", "Hello", "Bonjour!!", true),
    case("repeated_punctuation", "Hello!!", "Bonjour!!", false),
    // --- Tags and placeholders ---
    case("missing_tags", "<b>Hi</b>", "Salut", true),
    case("missing_tags", "<b>Hi</b>", "<b>Salut</b>", false),
    case("extra_tags", "Hi", "<b>Salut</b>", true),
    case("extra_tags", "<b>Hi</b>", "<b>Salut</b>", false),
    case("tag_order", "<b>a</b><i>b</i>", "<i>b</i><b>a</b>", true),
    case("tag_order", "<b>a</b><i>b</i>", "<b>x</b><i>y</i>", false),
    case("placeholder_mismatch", "Hi {name}", "Salut", true),
    case("placeholder_mismatch", "Hi {name}", "Salut {name}", false),
    case("printf_placeholders", "Hello %s and %d", "Bonjour %s", true),
    case("printf_placeholders", "Hello %s", "Bonjour %s", false),
    case(
        "messageformat_placeholders",
        "Hello {0} {1}",
        "Bonjour {0}",
        true,
    ),
    case("messageformat_placeholders", "Hello {0}", "Bonjour {0}", false),
    // --- Formatting ---
    case("number_mismatch", "5 items", "articles", true),
    case("number_mismatch", "5 items", "5 articles", false),
    case("date_format", "Due 2024-01-15", "Échéance", true),
    case("date_format", "Due 2024-01-15", "Échéance 2024-01-15", false),
    case("currency", "Costs $12.00", "Coûte", true),
    case("currency", "Costs $12.00", "Coûte $12.00", false),
    noted(
        "currency",
        "Costs $12.00",
        "Coûte $99.00",
        false,
        "DEFECT: the rule compares how many currency amounts each side has,          never which. A target that changes the amount but keeps the shape          passes, and it is `number_mismatch` alone that notices",
    ),
    case("measurement", "It is 10 km", "C'est loin", true),
    case("measurement", "It is 10 km", "C'est 10 km", false),
    noted(
        "measurement",
        "It is 10 km",
        "C'est 99 km",
        false,
        "DEFECT: counts only, exactly as `currency` does — and a unit          conversion, which is the thing this rule is named for, is invisible          to it either way",
    ),
    case("url_preservation", "See https://example.com", "Voir", true),
    case(
        "url_preservation",
        "See https://example.com",
        "Voir https://example.com",
        false,
    ),
    case("email_preservation", "Mail a@b.com", "Écrire", true),
    case("email_preservation", "Mail a@b.com", "Écrire a@b.com", false),
    // --- Length ---
    case("max_length", "Hi", "Bonjour tout le monde", true),
    case("max_length", "Hello there", "Bonjour", false),
];

/// Rules a single segment cannot decide, with the test that does cover them.
const COVERED_ELSEWHERE: &[(&str, &str)] = &[
    (
        "inconsistent_translation",
        "core::qa_engine::tests — check_batch_inconsistency_* and the voice tests",
    ),
    (
        "missing_terminology",
        "core::qa_engine::terminology_tests — needs a glossary snapshot",
    ),
    (
        "forbidden_terminology",
        "core::qa_engine::terminology_tests — needs a glossary snapshot",
    ),
];

fn single_rule_profile(rule_id: &str) -> QaProfile {
    let rules: Vec<QaRule> = default_qa_rules()
        .into_iter()
        .filter(|rule| rule.id == rule_id)
        .collect();
    assert_eq!(rules.len(), 1, "{rule_id} is not a default rule");
    QaProfile {
        name: format!("Only {rule_id}"),
        rules,
        auto_check: true,
        block_on_error: true,
        block_on_warning: false,
    }
}

fn segment_of(case: &Case) -> Segment {
    let mut segment = Segment::new(
        Uuid::from_u128(0xf11e),
        Uuid::from_u128(0xcafe),
        0,
        case.source.to_owned(),
    );
    segment.target = case.target.to_owned();
    segment.target_present = case.present;
    segment
}

/// Run one case and return the result, asserting the expected verdict.
fn run(case: &Case, locales: Option<(&str, &str)>) -> QaResult {
    let engine = match locales {
        Some((source, target)) => {
            QaEngine::new(single_rule_profile(case.rule)).with_locales(source, target)
        }
        None => QaEngine::new(single_rule_profile(case.rule)),
    };
    let segment = segment_of(case);
    let result = engine.check_segment(&segment);
    let reported = result.issues.iter().any(|issue| issue.rule_id == case.rule);
    assert_eq!(
        reported, case.expect,
        "{}: {:?} -> {:?} ({}) gave {:?}",
        case.rule, case.source, case.target, case.note, result.issues
    );
    assert_spans_slice(&segment, &result);
    result
}

/// The generic span invariant: every emitted span must slice its own string.
/// A span that lands mid-scalar panics here, which is the assertion.
fn assert_spans_slice(segment: &Segment, result: &QaResult) {
    for issue in &result.issues {
        if let Some(span) = &issue.source_span {
            assert!(
                segment.source.get(span.start..span.end).is_some(),
                "{} emitted an unsliceable source span {span:?} for {:?}",
                issue.rule_id,
                segment.source
            );
        }
        if let Some(span) = &issue.target_span {
            assert!(
                segment.target.get(span.start..span.end).is_some(),
                "{} emitted an unsliceable target span {span:?} for {:?}",
                issue.rule_id,
                segment.target
            );
        }
    }
}

#[test]
fn every_rule_case_gives_the_expected_verdict() {
    for case in CASES {
        run(case, Some(("en", "fr")));
    }
}

#[test]
fn every_rule_has_a_positive_and_a_negative_fixture() {
    for rule in default_qa_rules() {
        if let Some((_, where_)) = COVERED_ELSEWHERE.iter().find(|(id, _)| *id == rule.id) {
            assert!(!where_.is_empty());
            continue;
        }
        let positives = CASES
            .iter()
            .filter(|case| case.rule == rule.id && case.expect)
            .count();
        let negatives = CASES
            .iter()
            .filter(|case| case.rule == rule.id && !case.expect)
            .count();
        assert!(positives >= 1, "{} has no positive fixture", rule.id);
        assert!(negatives >= 1, "{} has no negative fixture", rule.id);
    }
    // And nothing in the table names a rule that no longer exists.
    let known: Vec<String> = default_qa_rules().into_iter().map(|r| r.id).collect();
    for case in CASES {
        assert!(
            known.iter().any(|id| id == case.rule),
            "{} is not a rule",
            case.rule
        );
    }
}

#[test]
fn the_default_profile_still_has_every_category_covered() {
    // A cheap guard that a rule added to the default profile without a fixture
    // trips `every_rule_has_a_positive_and_a_negative_fixture` rather than
    // slipping past it because its category was never exercised.
    let categories: Vec<QaCategory> = default_qa_rules().into_iter().map(|r| r.category).collect();
    assert!(categories.contains(&QaCategory::Completeness));
    assert!(categories.contains(&QaCategory::Tags));
    assert!(categories.contains(&QaCategory::Formatting));
}

// ============================================================
// RTL fixture set
// ============================================================

/// An RTL case, with the verdict on the finding it produces.
struct RtlCase {
    rule: &'static str,
    source: &'static str,
    target: &'static str,
    /// What the rule does today.
    reports: bool,
    /// Whether that is the right answer.
    verdict: Verdict,
    note: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Verdict {
    /// The finding (or its absence) is correct.
    Correct,
    /// The rule reports something that is not a defect in the translation.
    FalsePositive,
    /// The rule stays silent about something that is a defect.
    FalseNegative,
}

const ARABIC: &str = "مرحبا";
const HEBREW: &str = "שלום";

const RTL_CASES: &[RtlCase] = &[
    RtlCase {
        rule: "missing_tags",
        source: "<b>Hello</b>",
        target: "<b>مرحبا</b>",
        reports: false,
        verdict: Verdict::Correct,
        note: "tags survive an RTL target unchanged",
    },
    RtlCase {
        rule: "tag_order",
        source: "<b>a</b><i>b</i>",
        target: "<i>ب</i><b>أ</b>",
        reports: true,
        verdict: Verdict::Correct,
        note: "bidi reordering is a rendering property; the stored logical \
               order really did change, so reporting it is right",
    },
    RtlCase {
        rule: "placeholder_mismatch",
        source: "Hello {name}",
        target: "{name} مرحبا",
        reports: false,
        verdict: Verdict::Correct,
        note: "an RTL target legitimately moves a placeholder; the rule \
               compares sorted sets, so it does not care",
    },
    RtlCase {
        rule: "printf_placeholders",
        source: "%1$s and %2$s",
        target: "%2$s و %1$s",
        reports: false,
        verdict: Verdict::Correct,
        note: "positional printf arguments swap in RTL and must not be flagged",
    },
    RtlCase {
        rule: "number_mismatch",
        source: "5 items",
        target: "٥ عناصر",
        reports: true,
        verdict: Verdict::FalsePositive,
        note: "DEFECT: Arabic-Indic ٥ is the digit five. The number pattern \
               matches it (regex `\\d` is Unicode-aware) but normalisation \
               compares code points, so every Arabic target using native \
               digits is reported as dropping its numbers",
    },
    RtlCase {
        rule: "number_mismatch",
        source: "1,000 units",
        target: "1,000 יחידות",
        reports: false,
        verdict: Verdict::Correct,
        note: "Western digits in a Hebrew target compare cleanly",
    },
    RtlCase {
        rule: "suspicious_characters",
        source: "Hello",
        target: "\u{202B}שלום\u{202C}",
        reports: true,
        verdict: Verdict::FalsePositive,
        note: "DEFECT: RTL embedding and pop-directional-formatting are how a \
               bidi target controls its own rendering. Flagging them tells \
               every RTL translator their correct text is suspicious",
    },
    RtlCase {
        rule: "suspicious_characters",
        source: "Hello",
        target: "\u{200F}שלום",
        reports: false,
        verdict: Verdict::Correct,
        note: "U+200F RIGHT-TO-LEFT MARK is absent from the suspicious list \
               entirely, which is the right answer here — but note the list \
               is inconsistent: it flags the embeddings and not the marks",
    },
    RtlCase {
        rule: "capitalization",
        source: "Hello world",
        target: "مرحبا بالعالم",
        reports: false,
        verdict: Verdict::Correct,
        note: "Arabic is caseless and cannot mismatch",
    },
    RtlCase {
        rule: "ending_punctuation",
        source: "Really?",
        target: "حقا؟",
        reports: true,
        verdict: Verdict::FalsePositive,
        note: "DEFECT: U+061F ARABIC QUESTION MARK is a sentence terminator. \
               `is_sentence_end` knows ASCII and CJK terminators only, so a \
               correctly punctuated Arabic target is reported as mismatched",
    },
    RtlCase {
        rule: "ending_punctuation",
        source: "Hello.",
        target: "שלום.",
        reports: false,
        verdict: Verdict::Correct,
        note: "Hebrew uses the ASCII full stop",
    },
    RtlCase {
        rule: "double_spaces",
        source: "Hello world",
        target: "مرحبا  بالعالم",
        reports: true,
        verdict: Verdict::Correct,
        note: "a double space is a double space in any direction",
    },
    RtlCase {
        rule: "url_preservation",
        source: "See https://example.com",
        target: "انظر https://example.com",
        reports: false,
        verdict: Verdict::Correct,
        note: "a URL embedded in an RTL run is still the same URL",
    },
];

#[test]
fn rtl_fixture_set_records_what_each_rule_does() {
    assert!(ARABIC.chars().count() == 5 && HEBREW.chars().count() == 4);
    for rtl in RTL_CASES {
        let case = Case {
            rule: rtl.rule,
            source: rtl.source,
            target: rtl.target,
            expect: rtl.reports,
            present: true,
            note: rtl.note,
        };
        // `ar`/`he` are both dot-decimal locales, so the number cases are
        // decided by digits, not by separator convention.
        run(&case, Some(("en", "ar")));
    }
}

/// The false positives are a report, not a fix in this slice. This test exists
/// so that fixing one of them fails loudly here and the report is updated with
/// it rather than quietly going stale.
#[test]
fn rtl_false_positives_are_the_ones_named_in_the_report() {
    let flagged: Vec<&str> = RTL_CASES
        .iter()
        .filter(|rtl| rtl.verdict == Verdict::FalsePositive)
        .map(|rtl| rtl.rule)
        .collect();
    assert_eq!(
        flagged,
        vec![
            "number_mismatch",
            "suspicious_characters",
            "ending_punctuation"
        ]
    );
    assert!(
        !RTL_CASES
            .iter()
            .any(|rtl| rtl.verdict == Verdict::FalseNegative),
        "a false negative was recorded but not listed in the report"
    );
}
