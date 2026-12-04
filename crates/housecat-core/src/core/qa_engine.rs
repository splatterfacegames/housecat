//! QA (Quality Assurance) Engine

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

use super::terminology::{
    GlossarySnapshot, RecognitionError, TargetForm, TerminologyRecognition,
    TerminologyRecognitionRequest, TerminologyRecognizer,
};
use crate::models::{
    BatchQaResult, QaIssue, QaProfile, QaResult, QaRule, QaSeverity, Segment, TextSpan, VoiceScope,
};

/// Immutable glossary and language context for terminology-aware QA checks.
pub struct QaTerminologyContext<'a> {
    pub source_locale: &'a str,
    pub target_locale: &'a str,
    pub snapshot: &'a GlossarySnapshot,
}

/// Every pattern a rule uses, compiled once per process rather than once per
/// segment per rule, and held as an `Option` so that a pattern which will not
/// compile disables its own rule instead of taking down the QA run with an
/// `unwrap`. `every_rule_pattern_compiles` asserts all of them are `Some`, so
/// the refusal path is a guarantee rather than a silent hole.
macro_rules! rule_patterns {
    ($($name:ident => $pattern:expr;)+) => {
        $(static $name: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($pattern).ok());)+

        /// Every compiled pattern, for the test that proves none of them refuse.
        #[cfg(test)]
        const ALL_RULE_PATTERNS: &[(&str, &LazyLock<Option<Regex>>)] =
            &[$((stringify!($name), &$name)),+];
    };
}

rule_patterns! {
    NUMBER_PATTERN => r"\d+(?:[.,]\d+)?";
    PLACEHOLDER_PATTERN => r"\{[^}]+\}|%[sd@]|%\d+\$[sd@]|\$\{[^}]+\}";
    TAG_PATTERN => r"<[^>]+>";
    URL_PATTERN => r"https?://[^\s<>\[\]]+";
    EMAIL_PATTERN => r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}";
    PRINTF_PATTERN =>
        r"%(?:\d+\$)?[-+#0 ]*(?:\d+|\*)?(?:\.(?:\d+|\*))?[hlLzjt]*[diouxXeEfFgGaAcspn%]";
    MESSAGEFORMAT_PATTERN => r"\{\d+(?:,[^}]+)?\}";
    DATE_PATTERN => r"(?x)
        \d{4}[-/]\d{1,2}[-/]\d{1,2} |           # ISO/standard: 2024-01-15
        \d{1,2}[-/\.]\d{1,2}[-/\.]\d{2,4} |     # Various: 01/15/2024, 15.01.24
        (?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|
         Jul(?:y)?|Aug(?:ust)?|Sep(?:tember)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)
        \s+\d{1,2},?\s+\d{4}                    # Written: January 15, 2024
        ";
    CURRENCY_PATTERN => r"(?x)
        [\$€£¥₹₽₩฿₪]\s*[\d,]+(?:\.\d{1,2})? |   # Symbol before: $100.00
        [\d,]+(?:\.\d{1,2})?\s*[\$€£¥₹₽₩฿₪] |   # Symbol after: 100$
        [\d,]+(?:\.\d{1,2})?\s*(?:USD|EUR|GBP|JPY|CNY|KRW|INR|RUB|BRL|CAD|AUD|CHF)
        ";
    MEASUREMENT_PATTERN => r"(?x)
        \d+(?:[.,]\d+)?\s*(?:km|m|cm|mm|mi|ft|in|yd|nm) |     # Length
        \d+(?:[.,]\d+)?\s*(?:kg|g|mg|lb|oz|t) |                # Weight
        \d+(?:[.,]\d+)?\s*(?:l|L|ml|mL|gal|qt|pt|fl\s?oz) |   # Volume
        \d+(?:[.,]\d+)?\s*(?:m²|m³|km²|ft²|sq\s?ft|sq\s?m) |  # Area/Volume
        \d+(?:[.,]\d+)?\s*°[CF] |                              # Temperature
        \d+(?:[.,]\d+)?\s*(?:mph|km/h|m/s|kph) |               # Speed
        \d+(?:[.,]\d+)?\s*(?:MB|GB|TB|KB|kB)                   # Digital storage
        ";
    REPEATED_PUNCTUATION_PATTERN => r"([.!?,;:]{2,})";
}

/// What kind of thing a [`ProtectedSpan`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectedKind {
    /// Inline markup: `<b>`, `</b>`, `<x id="1"/>`.
    Tag,
    /// A value the program fills in: `{key}`, `{0}`, `%s`, `%1$d`, `${name}`.
    Placeholder,
}

/// A run of text a translator must carry into the target whole: an inline
/// tag or a placeholder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedSpan {
    /// Byte offsets into the text.
    pub start: usize,
    pub end: usize,
    pub kind: ProtectedKind,
    pub text: String,
}

/// The tags and placeholders in `text`, in order, never overlapping.
///
/// These are found with the same patterns the tag and placeholder QA rules
/// use, so what an editor protects is exactly what QA will later check:
/// there is no second definition of "a tag" to drift from this one. Where two
/// patterns claim overlapping text the earlier, longer match wins.
///
/// One narrowing: the printf pattern admits a space flag, which makes
/// `"100% sure"` contain the conversion `% s`. A match with whitespace in it
/// is prose far more often than a format, so it is not protected here (the QA
/// rule still sees it).
pub fn protected_spans(text: &str) -> Vec<ProtectedSpan> {
    let mut found: Vec<ProtectedSpan> = Vec::new();
    let patterns: [(&LazyLock<Option<Regex>>, ProtectedKind); 4] = [
        (&TAG_PATTERN, ProtectedKind::Tag),
        (&PLACEHOLDER_PATTERN, ProtectedKind::Placeholder),
        (&MESSAGEFORMAT_PATTERN, ProtectedKind::Placeholder),
        (&PRINTF_PATTERN, ProtectedKind::Placeholder),
    ];
    for (pattern, kind) in patterns {
        let Some(pattern) = pattern.as_ref() else {
            continue;
        };
        for hit in pattern.find_iter(text) {
            let matched = hit.as_str();
            if kind == ProtectedKind::Placeholder
                && (matched.chars().any(char::is_whitespace) || matched == "%%")
            {
                continue;
            }
            found.push(ProtectedSpan {
                start: hit.start(),
                end: hit.end(),
                kind,
                text: matched.to_string(),
            });
        }
    }
    found.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut spans: Vec<ProtectedSpan> = Vec::new();
    for span in found {
        if spans.last().is_none_or(|last| span.start >= last.end) {
            spans.push(span);
        }
    }
    spans
}

/// The source's tags and placeholders the target does not have yet, in source
/// order. A tag that occurs twice in the source is wanted twice.
pub fn missing_protected(source: &str, target: &str) -> Vec<ProtectedSpan> {
    let mut present: Vec<String> = protected_spans(target)
        .into_iter()
        .map(|span| span.text)
        .collect();
    protected_spans(source)
        .into_iter()
        .filter(
            |wanted| match present.iter().position(|have| *have == wanted.text) {
                Some(index) => {
                    present.swap_remove(index);
                    false
                }
                None => true,
            },
        )
        .collect()
}

/// The placeholders a translation must preserve, in order.
///
/// A valid ICU block is not one big brace placeholder. Its syntax is read
/// first, then placeholders are taken from the text outside the block and
/// from each branch body, where `#` is the plural count placeholder.
fn placeholder_projection(text: &str) -> Vec<String> {
    let Some(segments) = super::icu::translatable_segments(text) else {
        return PLACEHOLDER_PATTERN
            .as_ref()
            .map(|pattern| {
                pattern
                    .find_iter(text)
                    .map(|found| found.as_str().to_string())
                    .collect()
            })
            .unwrap_or_default();
    };
    let mut placeholders = Vec::new();
    let Some(pattern) = PLACEHOLDER_PATTERN.as_ref() else {
        return placeholders;
    };
    for segment in segments {
        placeholders.extend(
            pattern
                .find_iter(&segment.text)
                .map(|found| found.as_str().to_string()),
        );
        if segment.hash_is_placeholder {
            for _ in 0..super::icu::count_markers(&segment.text) {
                placeholders.push("#".to_string());
            }
        }
    }
    placeholders
}

/// QA Engine for running quality checks
pub struct QaEngine {
    profile: QaProfile,
    /// The project's locales, when the caller knows them. Rules that cannot be
    /// decided without a locale refuse rather than guess while these are `None`.
    source_locale: Option<String>,
    target_locale: Option<String>,
    /// Voice scope per segment id, when the project has voice enabled.
    /// `None` means voice is off and batch rules behave exactly as they did
    /// before the voice model existed.
    voice_scopes: Option<std::collections::HashMap<Uuid, VoiceScope>>,
}

impl QaEngine {
    pub fn new(profile: QaProfile) -> Self {
        Self {
            profile,
            source_locale: None,
            target_locale: None,
            voice_scopes: None,
        }
    }

    /// Supply the voice scope of each segment in the batch.
    ///
    /// Only call this when `ProjectSettings.voice.enabled` is set. While it is
    /// not called the batch rules are byte-identical to their pre-voice
    /// behaviour, which `voice_disabled_groups_exactly_as_before` pins.
    pub fn with_voice_scopes(
        mut self,
        scopes: std::collections::HashMap<Uuid, VoiceScope>,
    ) -> Self {
        self.voice_scopes = Some(scopes);
        self
    }

    /// Supply the project's resolved source and target locales.
    ///
    /// `services::qa` already resolves both; without them the locale-sensitive
    /// rules stay in their refuse-to-guess mode rather than inventing a
    /// convention.
    pub fn with_locales(
        mut self,
        source_locale: impl Into<String>,
        target_locale: impl Into<String>,
    ) -> Self {
        self.source_locale = Some(source_locale.into());
        self.target_locale = Some(target_locale.into());
        self
    }

    /// Run context-free QA checks on a segment.
    ///
    /// Terminology rules require a glossary snapshot and are therefore not
    /// evaluated by this method. Use [`Self::check_segment_with_terminology`]
    /// when glossary-backed terminology findings are required.
    pub fn check_segment(&self, segment: &Segment) -> QaResult {
        let mut issues = Vec::new();

        if target_is_decided_empty(segment) {
            return QaResult::with_issues(segment.id, issues);
        }

        for rule in &self.profile.rules {
            if !rule.enabled {
                continue;
            }

            if let Some(issue) = self.check_rule(rule, segment) {
                issues.push(issue);
            }
        }

        QaResult::with_issues(segment.id, issues)
    }

    /// Run QA checks on a segment with one immutable terminology snapshot.
    pub fn check_segment_with_terminology(
        &self,
        segment: &Segment,
        context: &QaTerminologyContext<'_>,
    ) -> Result<QaResult, RecognitionError> {
        let mut issues = Vec::new();
        if target_is_decided_empty(segment) {
            return Ok(QaResult::with_issues(segment.id, issues));
        }

        let recognition = self.recognize_terminology(segment, context)?;

        for rule in &self.profile.rules {
            if !rule.enabled {
                continue;
            }

            match rule.id.as_str() {
                "missing_terminology" => {
                    if let Some(recognition) = recognition.as_ref() {
                        issues.extend(self.missing_terminology_issues(rule, recognition, context));
                    }
                }
                "forbidden_terminology" => {
                    if let Some(recognition) = recognition.as_ref() {
                        issues.extend(self.forbidden_terminology_issues(
                            rule,
                            recognition,
                            context,
                        ));
                    }
                }
                _ => {
                    if let Some(issue) = self.check_rule(rule, segment) {
                        issues.push(issue);
                    }
                }
            }
        }

        Ok(QaResult::with_issues(segment.id, issues))
    }

    /// Run context-free QA checks on multiple segments.
    ///
    /// Terminology rules require a glossary snapshot and are therefore not
    /// evaluated by this method. Use [`Self::check_batch_with_terminology`]
    /// when glossary-backed terminology findings are required.
    pub fn check_batch(&self, segments: &[Segment]) -> BatchQaResult {
        let mut batch = BatchQaResult::new();

        // Build inconsistency map for batch-level check
        let inconsistencies = self.find_inconsistent_translations(segments);

        for segment in segments {
            let mut result = self.check_segment(segment);

            // Add inconsistency issues from batch analysis
            if let Some(issue) = inconsistencies.get(&segment.id) {
                result.issues.push(issue.clone());
                // Recalculate max severity
                result.max_severity = result.issues.iter().map(|i| i.severity).max();
                result.passed = !result
                    .issues
                    .iter()
                    .any(|i| i.severity == QaSeverity::Error);
            }

            batch.add(result);
        }

        batch
    }

    /// Run QA checks on multiple segments using one immutable terminology
    /// snapshot and language pair shared by the supplied segments.
    pub fn check_batch_with_terminology(
        &self,
        segments: &[Segment],
        context: &QaTerminologyContext<'_>,
    ) -> Result<BatchQaResult, RecognitionError> {
        let mut batch = BatchQaResult::new();
        let inconsistencies = self.find_inconsistent_translations(segments);

        for segment in segments {
            let mut result = self.check_segment_with_terminology(segment, context)?;

            if let Some(issue) = inconsistencies.get(&segment.id) {
                result.issues.push(issue.clone());
                result = QaResult::with_issues(result.segment_id, result.issues);
            }

            batch.add(result);
        }

        Ok(batch)
    }

    fn recognize_terminology(
        &self,
        segment: &Segment,
        context: &QaTerminologyContext<'_>,
    ) -> Result<Option<TerminologyRecognition>, RecognitionError> {
        let enabled = self.profile.rules.iter().any(|rule| {
            rule.enabled
                && matches!(
                    rule.id.as_str(),
                    "missing_terminology" | "forbidden_terminology"
                )
        });
        if !enabled {
            return Ok(None);
        }

        TerminologyRecognizer::recognize(TerminologyRecognitionRequest {
            source: &segment.source,
            // Presence audit: an absent target is not an empty target, it is the
            // absence of one. `Some("")` asserted a target that does not exist;
            // `None` says what is true. The recognizer produces no target hits
            // for either, so no finding changes — only the claim does.
            target: segment.target_present.then_some(segment.target.as_str()),
            source_locale: context.source_locale,
            target_locale: context.target_locale,
            snapshot: context.snapshot,
        })
        .map(Some)
    }

    /// No panic path: the preferred term is looked up through
    /// [`preferred_terms`], which is total by construction, and a hit that
    /// somehow named no entry drops out of the projection instead of aborting
    /// the whole QA run.
    fn missing_terminology_issues(
        &self,
        rule: &QaRule,
        recognition: &TerminologyRecognition,
        context: &QaTerminologyContext<'_>,
    ) -> Vec<QaIssue> {
        let preferred_terms = preferred_terms(context.snapshot);
        recognition
            .source_hits
            .iter()
            .filter(|source_hit| {
                !recognition.target_hits.iter().any(|target_hit| {
                    target_hit.entry_id == source_hit.entry_id
                        && matches!(
                            target_hit.form,
                            TargetForm::Preferred | TargetForm::AdmittedSynonym { .. }
                        )
                })
            })
            .filter_map(|source_hit| {
                let preferred = preferred_terms.get(&source_hit.entry_id)?.to_string();
                Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!(
                        "Source term \"{}\" requires preferred target \"{preferred}\"",
                        source_hit.matched_text
                    ),
                    source_span: Some(source_hit.span.clone()),
                    target_span: None,
                    suggestion: Some(preferred),
                    auto_fixable: false,
                })
            })
            .collect()
    }

    /// No panic path, for the same reason as
    /// [`Self::missing_terminology_issues`], plus one more: a forbidden target
    /// hit is only ever produced for an entry the recognizer has already
    /// *activated* from a source hit (`TerminologyRecognizer::recognize`
    /// iterates target entries under `active.contains(&entry.id)`, and `active`
    /// is populated only where `find_source_hits` returned something). The
    /// source span therefore exists; if that invariant were ever broken, this
    /// drops the finding rather than taking down a QA run.
    fn forbidden_terminology_issues(
        &self,
        rule: &QaRule,
        recognition: &TerminologyRecognition,
        context: &QaTerminologyContext<'_>,
    ) -> Vec<QaIssue> {
        let preferred_terms = preferred_terms(context.snapshot);
        recognition
            .target_hits
            .iter()
            .filter(|target_hit| matches!(target_hit.form, TargetForm::Forbidden { .. }))
            .filter_map(|target_hit| {
                let source_span = recognition
                    .source_hits
                    .iter()
                    .find(|source_hit| source_hit.entry_id == target_hit.entry_id)?
                    .span
                    .clone();
                let preferred = preferred_terms.get(&target_hit.entry_id)?.to_string();
                Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!(
                        "Forbidden target term \"{}\" found; use preferred term \"{preferred}\"",
                        target_hit.matched_text
                    ),
                    source_span: Some(source_span),
                    target_span: Some(target_hit.span.clone()),
                    suggestion: Some(preferred),
                    auto_fixable: false,
                })
            })
            .collect()
    }

    /// Find segments with inconsistent translations (same source, different targets)
    fn find_inconsistent_translations(
        &self,
        segments: &[Segment],
    ) -> std::collections::HashMap<Uuid, QaIssue> {
        use std::collections::HashMap;

        let mut issues: HashMap<Uuid, QaIssue> = HashMap::new();

        // Check if the rule is enabled
        let rule = self
            .profile
            .rules
            .iter()
            .find(|r| r.id == "inconsistent_translation" && r.enabled);
        let rule = match rule {
            Some(r) => r,
            None => return issues,
        };

        // Group segments by normalized source text
        let mut source_groups: HashMap<String, Vec<&Segment>> = HashMap::new();
        for segment in segments {
            let normalized = segment.source.trim().to_lowercase();
            source_groups.entry(normalized).or_default().push(segment);
        }

        // Find inconsistencies
        for (_source, group) in source_groups {
            if group.len() < 2 {
                continue;
            }

            // Two characters who legitimately render the same source line
            // differently are not an inconsistency, so the group is first split
            // into voices. The rule for "same voice" is not restated here:
            // `VoiceScope::compare` is the single place in the codebase allowed
            // to make that judgement, and only its `OutOfScope` verdict — a
            // different character, or a different named phase of one — parts
            // two segments. With voice disabled there is one part, containing
            // everything, and the loop below runs exactly as it always did.
            for group in self.partition_by_voice(group) {
                // Presence audit: **presence-gated, and deliberately still
                // text-filtered**. Only a present target can be a translation
                // variant at all. A present-empty target is a decision that this
                // source renders as nothing, and comparing "nothing" against a
                // rendering as if the two were rival wordings would report a
                // consistency defect that does not exist — so it stays out of the
                // variant set, exactly as it did before, but now because it has no
                // content rather than because emptiness was read as absence.
                let translations: Vec<&str> = group
                    .iter()
                    .filter(|s| s.target_present && !s.target.trim().is_empty())
                    .map(|s| s.target.trim())
                    .collect();

                if translations.len() < 2 {
                    continue;
                }

                // Check if translations are inconsistent
                let first = translations[0];
                let has_inconsistency = translations.iter().skip(1).any(|t| *t != first);

                if has_inconsistency {
                    // Get unique translation variants for the message
                    let mut unique_translations: Vec<&str> = translations.clone();
                    unique_translations.sort();
                    unique_translations.dedup();

                    let variants_preview: Vec<String> = unique_translations
                        .iter()
                        .take(3)
                        .map(|t| {
                            let mut chars = t.chars();
                            let preview: String = chars.by_ref().take(30).collect();
                            let suffix = if chars.next().is_some() { "..." } else { "" };
                            format!("\"{preview}{suffix}\"")
                        })
                        .collect();

                    let message = format!(
                        "Inconsistent translation ({} variants): {}{}",
                        unique_translations.len(),
                        variants_preview.join(", "),
                        if unique_translations.len() > 3 {
                            ", ..."
                        } else {
                            ""
                        }
                    );

                    // Mark all segments in this group with the issue
                    // Presence audit: the same gate as the variant set above, so a
                    // segment is only ever accused of an inconsistency it is part of.
                    for segment in &group {
                        if segment.target_present && !segment.target.trim().is_empty() {
                            issues.insert(
                                segment.id,
                                QaIssue {
                                    rule_id: rule.id.clone(),
                                    rule_name: rule.name.clone(),
                                    category: rule.category,
                                    severity: rule.severity,
                                    message: message.clone(),
                                    source_span: None,
                                    target_span: None,
                                    suggestion: Some(
                                        "Review and align translations for consistency".to_string(),
                                    ),
                                    auto_fixable: false,
                                },
                            );
                        }
                    }
                }
            }
        }

        issues
    }

    /// Split one same-source group into voices.
    ///
    /// Two segments stay together unless [`VoiceScope::compare`] calls them
    /// out of scope in either direction. Bucketing is greedy over the group's
    /// existing order, which is the batch's segment order, so the result is
    /// deterministic. A segment whose scope is unknown compares as
    /// [`VoiceScope::none`], which `compare` reads as "no voice to violate",
    /// so it never splits anything.
    fn partition_by_voice<'a>(&self, group: Vec<&'a Segment>) -> Vec<Vec<&'a Segment>> {
        let Some(scopes) = self.voice_scopes.as_ref() else {
            return vec![group];
        };

        let scope_of = |segment: &Segment| -> VoiceScope {
            scopes
                .get(&segment.id)
                .cloned()
                .unwrap_or_else(VoiceScope::none)
        };

        let mut buckets: Vec<Vec<&'a Segment>> = Vec::new();
        for segment in group {
            let scope = scope_of(segment);
            let existing = buckets.iter_mut().find(|bucket| {
                bucket.first().is_some_and(|first| {
                    let other = scope_of(first);
                    !VoiceScope::compare(&scope, &other).demotes_exact()
                        && !VoiceScope::compare(&other, &scope).demotes_exact()
                })
            });
            match existing {
                Some(bucket) => bucket.push(segment),
                None => buckets.push(vec![segment]),
            }
        }
        buckets
    }

    /// Check a single rule
    fn check_rule(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        match rule.id.as_str() {
            "empty_target" => self.check_empty_target(rule, segment),
            "untranslated" => self.check_untranslated(rule, segment),
            "leading_trailing_spaces" => self.check_leading_trailing_spaces(rule, segment),
            "double_spaces" => self.check_double_spaces(rule, segment),
            "ending_punctuation" => self.check_ending_punctuation(rule, segment),
            "bracket_balance" => self.check_bracket_balance(rule, segment),
            "missing_tags" => self.check_missing_tags(rule, segment),
            "extra_tags" => self.check_extra_tags(rule, segment),
            "tag_order" => self.check_tag_order(rule, segment),
            "placeholder_mismatch" => self.check_placeholder_mismatch(rule, segment),
            "printf_placeholders" => self.check_printf_placeholders(rule, segment),
            "messageformat_placeholders" => self.check_messageformat_placeholders(rule, segment),
            "number_mismatch" => self.check_number_mismatch(rule, segment),
            "date_format" => self.check_date_format(rule, segment),
            "currency" => self.check_currency(rule, segment),
            "measurement" => self.check_measurement(rule, segment),
            "max_length" => self.check_max_length(rule, segment),
            "capitalization" => self.check_capitalization(rule, segment),
            "url_preservation" => self.check_url_preservation(rule, segment),
            "email_preservation" => self.check_email_preservation(rule, segment),
            "double_word" => self.check_double_word(rule, segment),
            "repeated_punctuation" => self.check_repeated_punctuation(rule, segment),
            "suspicious_characters" => self.check_suspicious_characters(rule, segment),
            "inconsistent_translation" => None, // Requires batch context
            "missing_terminology" => None,      // Requires glossary context
            "forbidden_terminology" => None,    // Requires glossary context
            _ => None,
        }
    }

    // =========================================================
    // Individual checks
    // =========================================================

    /// Presence audit: **decided on the pair**.
    ///
    /// `("", 0)` is an absent target — nobody has translated this segment — and
    /// remains the blocking Error it always was. `("", 1)` is a present target
    /// that is deliberately empty, and is never this Error: it is a decision,
    /// not an omission. A present target that is non-empty but whitespace-only
    /// is also not this rule's business; presence is the whole test, so the
    /// verdict can never be re-derived from the text.
    fn check_empty_target(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        if !segment.target_present && !segment.source.trim().is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Translation is empty".to_string(),
                source_span: None,
                target_span: None,
                suggestion: None,
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    /// Presence audit: **presence-gated, then text-compared**.
    ///
    /// The rule is about two texts being the same, so it needs text on both
    /// sides; the `!target.is_empty()` guard is that requirement, not a presence
    /// test. The presence conjunct is stated explicitly so the rule never reads
    /// emptiness as absence: an absent target is empty, so the added conjunct
    /// changes no outcome, and a present-empty target never reaches here.
    fn check_untranslated(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        if segment.target_present
            && !segment.target.is_empty()
            && segment.source.trim() == segment.target.trim()
        {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Target is identical to source (untranslated)".to_string(),
                source_span: None,
                target_span: None,
                suggestion: None,
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    /// Counts whitespace **scalars**, not bytes.
    ///
    /// The byte version reported "Leading/trailing space mismatch" for one
    /// ideographic space U+3000 against one ASCII space, because one is three
    /// bytes and the other is one — a false positive for essentially every
    /// Japanese target, telling a translator their spacing is wrong when it is
    /// the spacing their language uses.
    ///
    /// Of the two outcomes the packet allows, this rule takes **no finding**
    /// rather than a finding about which space character was used. Which space
    /// character a target uses is a typographic property of the target
    /// language, not an error the translator made; a rule named "leading and
    /// trailing spaces" is a count rule, and flagging character identity here
    /// would reintroduce the same false positive under a different message.
    fn check_leading_trailing_spaces(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let leading = |text: &str| text.chars().take_while(|c| c.is_whitespace()).count();
        let trailing = |text: &str| text.chars().rev().take_while(|c| c.is_whitespace()).count();

        let source_leading = leading(&segment.source);
        let source_trailing = trailing(&segment.source);
        let target_leading = leading(&segment.target);
        let target_trailing = trailing(&segment.target);

        if source_leading != target_leading || source_trailing != target_trailing {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Leading/trailing space mismatch".to_string(),
                source_span: None,
                target_span: None,
                suggestion: Some("Match source spacing".to_string()),
                auto_fixable: true,
            })
        } else {
            None
        }
    }

    fn check_double_spaces(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        if segment.target.contains("  ") && !segment.source.contains("  ") {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: "Double space found in translation".to_string(),
                source_span: None,
                target_span: segment.target.find("  ").map(|i| TextSpan {
                    start: i,
                    end: i + 2,
                }),
                suggestion: Some("Replace with single space".to_string()),
                auto_fixable: true,
            })
        } else {
            None
        }
    }

    fn check_ending_punctuation(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_end = segment.source.trim().chars().last();
        let target_end = segment.target.trim().chars().last();

        let is_sentence_end = |c: char| matches!(c, '.' | '!' | '?' | '。' | '！' | '？');
        let is_colon = |c: char| matches!(c, ':' | '：');

        match (source_end, target_end) {
            (Some(s), Some(t)) => {
                // Check if punctuation type matches
                let source_is_end = is_sentence_end(s);
                let target_is_end = is_sentence_end(t);
                let source_is_colon = is_colon(s);
                let target_is_colon = is_colon(t);

                if (source_is_end && !target_is_end)
                    || (!source_is_end && target_is_end)
                    || (source_is_colon && !target_is_colon)
                    || (!source_is_colon && target_is_colon)
                {
                    Some(QaIssue {
                        rule_id: rule.id.clone(),
                        rule_name: rule.name.clone(),
                        category: rule.category,
                        severity: rule.severity,
                        message: format!("Ending punctuation mismatch: source '{s}', target '{t}'"),
                        source_span: None,
                        target_span: None,
                        suggestion: Some(format!("Consider ending with '{s}'")),
                        auto_fixable: false,
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn check_bracket_balance(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let default_pairs = vec![('(', ')'), ('[', ']'), ('{', '}')];
        let pairs = rule
            .settings
            .punctuation_pairs
            .as_ref()
            .unwrap_or(&default_pairs);

        for (open, close) in group_bracket_pairs(pairs) {
            let count = |text: &str, variants: &[char]| {
                text.chars().filter(|c| variants.contains(c)).count()
            };
            let source_open = count(&segment.source, &open);
            let source_close = count(&segment.source, &close);
            let target_open = count(&segment.target, &open);
            let target_close = count(&segment.target, &close);
            let open = open[0];
            let close = close[0];

            // Check if brackets are balanced in source but not in target
            if source_open == source_close && target_open != target_close {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!("Unbalanced brackets '{open}{close}': {target_open} open, {target_close} close"),
                    source_span: None,
                    target_span: None,
                    suggestion: Some("Check bracket pairing".to_string()),
                    auto_fixable: false,
                });
            }

            // Check if bracket count matches source
            if source_open != target_open || source_close != target_close {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: QaSeverity::Warning, // Less severe than unbalanced
                    message: format!("Bracket count mismatch for '{open}{close}'"),
                    source_span: None,
                    target_span: None,
                    suggestion: None,
                    auto_fixable: false,
                });
            }
        }

        None
    }

    fn check_missing_tags(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let tag_pattern_re = TAG_PATTERN.as_ref()?;
        let source_tags: Vec<&str> = tag_pattern_re
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        let target_tags: Vec<&str> = tag_pattern_re
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        let missing: Vec<&str> = source_tags
            .iter()
            .filter(|t| !target_tags.contains(t))
            .copied()
            .collect();

        if !missing.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Missing tags: {}", missing.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Add missing tags to translation".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_extra_tags(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let tag_pattern_re = TAG_PATTERN.as_ref()?;
        let source_tags: Vec<&str> = tag_pattern_re
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        let target_tags: Vec<&str> = tag_pattern_re
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        let extra: Vec<&str> = target_tags
            .iter()
            .filter(|t| !source_tags.contains(t))
            .copied()
            .collect();

        if !extra.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Extra tags: {}", extra.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Remove extra tags from translation".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_tag_order(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let tag_pattern_re = TAG_PATTERN.as_ref()?;
        let source_tags: Vec<&str> = tag_pattern_re
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        let target_tags: Vec<&str> = tag_pattern_re
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        // Skip if tag counts don't match (handled by missing/extra tag checks)
        if source_tags.len() != target_tags.len() {
            return None;
        }

        // Skip if no tags
        if source_tags.is_empty() {
            return None;
        }

        // Check if order is different (tags are same but in different positions)
        if source_tags != target_tags {
            // Verify it's not a missing/extra tag issue (same tags, different order)
            let mut source_sorted = source_tags.clone();
            let mut target_sorted = target_tags.clone();
            source_sorted.sort();
            target_sorted.sort();

            if source_sorted == target_sorted {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: "Tag order changed from source".to_string(),
                    source_span: None,
                    target_span: None,
                    suggestion: Some("Check if tag reordering is intentional".to_string()),
                    auto_fixable: false,
                });
            }
        }

        None
    }

    fn check_printf_placeholders(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Printf-style: %s, %d, %f, %x, %c, %i, %u, %o, %e, %g, %p, %n
        // Also: %1$s, %2$d (positional)
        let printf_pattern = PRINTF_PATTERN.as_ref()?;

        let source_ph: Vec<&str> = printf_pattern
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        if source_ph.is_empty() {
            return None;
        }

        let target_ph: Vec<&str> = printf_pattern
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        // Sort for comparison
        let mut source_sorted = source_ph.clone();
        let mut target_sorted = target_ph.clone();
        source_sorted.sort();
        target_sorted.sort();

        if source_sorted != target_sorted {
            let missing: Vec<&str> = source_ph
                .iter()
                .filter(|p| !target_ph.contains(p))
                .copied()
                .collect();
            let extra: Vec<&str> = target_ph
                .iter()
                .filter(|p| !source_ph.contains(p))
                .copied()
                .collect();

            let mut parts = Vec::new();
            if !missing.is_empty() {
                parts.push(format!("missing: {}", missing.join(", ")));
            }
            if !extra.is_empty() {
                parts.push(format!("extra: {}", extra.join(", ")));
            }

            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Printf placeholder mismatch ({})", parts.join("; ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Ensure all printf placeholders are preserved".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_messageformat_placeholders(
        &self,
        rule: &QaRule,
        segment: &Segment,
    ) -> Option<QaIssue> {
        // ICU MessageFormat: validate the whole branch structure, not just
        // placeholders. A malformed block must not fall through to the Java
        // check below, which would read its numeric argument as a `{0}`.
        if super::icu::mentions_icu(&segment.source) || super::icu::mentions_icu(&segment.target) {
            let plural_rule = self
                .target_locale
                .as_deref()
                .and_then(crate::services::plurals::rule_for);
            let findings = super::icu::validate_icu(&segment.source, &segment.target, plural_rule);
            if !findings.is_empty() {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!("ICU MessageFormat: {}", findings.join(" ")),
                    source_span: None,
                    target_span: None,
                    suggestion: Some(
                        "Edit the branches in the plural pane so the target has the target \
                         language's required forms, matching select options and the count"
                            .to_string(),
                    ),
                    auto_fixable: false,
                });
            }
            if super::icu::has_icu_block(&segment.source)
                || super::icu::has_icu_block(&segment.target)
            {
                return None;
            }
        }

        // Java MessageFormat: {0}, {1}, {0,number}, {1,date}, etc.
        let mf_pattern = MESSAGEFORMAT_PATTERN.as_ref()?;

        let source_ph: Vec<&str> = mf_pattern
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        if source_ph.is_empty() {
            return None;
        }

        let target_ph: Vec<&str> = mf_pattern
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        // Sort for comparison
        let mut source_sorted = source_ph.clone();
        let mut target_sorted = target_ph.clone();
        source_sorted.sort();
        target_sorted.sort();

        if source_sorted != target_sorted {
            let missing: Vec<&str> = source_ph
                .iter()
                .filter(|p| !target_ph.contains(p))
                .copied()
                .collect();
            let extra: Vec<&str> = target_ph
                .iter()
                .filter(|p| !source_ph.contains(p))
                .copied()
                .collect();

            let mut parts = Vec::new();
            if !missing.is_empty() {
                parts.push(format!("missing: {}", missing.join(", ")));
            }
            if !extra.is_empty() {
                parts.push(format!("extra: {}", extra.join(", ")));
            }

            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("MessageFormat placeholder mismatch ({})", parts.join("; ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Ensure all {n} placeholders are preserved".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_placeholder_mismatch(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let source_ph = placeholder_projection(&segment.source);
        let target_ph = placeholder_projection(&segment.target);

        // Sort for comparison
        let mut source_sorted = source_ph.clone();
        let mut target_sorted = target_ph.clone();
        source_sorted.sort();
        target_sorted.sort();

        if source_sorted != target_sorted {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!(
                    "Placeholder mismatch. Source: {source_ph:?}, Target: {target_ph:?}"
                ),
                source_span: None,
                target_span: None,
                suggestion: Some("Ensure all placeholders are preserved".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_number_mismatch(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let number_pattern_re = NUMBER_PATTERN.as_ref()?;
        let source_nums: Vec<&str> = number_pattern_re
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        let target_nums: Vec<&str> = number_pattern_re
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        // `,` and `.` swap roles between locales, so which one is the decimal
        // point is not a property of the string. Resolve it from each side's
        // own locale, and if either side's locale does not settle the question,
        // both sides fall back to digits only — the rule then cannot tell 1.5
        // from 15, which is exactly what "refuse to guess" costs, and is still
        // better than asserting a mismatch it cannot prove.
        let source_convention = NumberConvention::for_locale(self.source_locale.as_deref());
        let target_convention = NumberConvention::for_locale(self.target_locale.as_deref());
        let (source_convention, target_convention) = match (source_convention, target_convention) {
            (Some(source), Some(target)) => (source, target),
            _ => (NumberConvention::DigitsOnly, NumberConvention::DigitsOnly),
        };

        let source_normalized: Vec<String> = source_nums
            .iter()
            .map(|n| source_convention.canonical(n))
            .collect();
        let target_normalized: Vec<String> = target_nums
            .iter()
            .map(|n| target_convention.canonical(n))
            .collect();

        let missing: Vec<&str> = source_nums
            .iter()
            .enumerate()
            .filter(|(i, _)| !target_normalized.contains(&source_normalized[*i]))
            .map(|(_, n)| *n)
            .collect();

        if !missing.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Number mismatch. Missing: {}", missing.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Check that all numbers are preserved".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_max_length(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Check against explicit max_length in metadata
        if let Some(max_len) = segment.metadata.max_length {
            let target_len = segment.target.chars().count() as u32;
            if target_len > max_len {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!("Translation exceeds maximum length ({target_len}/{max_len})"),
                    source_span: None,
                    target_span: None,
                    suggestion: Some(format!("Shorten by {} characters", target_len - max_len)),
                    auto_fixable: false,
                });
            }
        }

        // Check against ratio
        if let Some(max_ratio) = rule.settings.max_length_ratio {
            let source_len = segment.source.chars().count() as f32;
            let target_len = segment.target.chars().count() as f32;

            if source_len > 0.0 && target_len / source_len > max_ratio {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: QaSeverity::Warning,
                    message: format!(
                        "Translation is {:.1}x longer than source (max {:.1}x)",
                        target_len / source_len,
                        max_ratio
                    ),
                    source_span: None,
                    target_span: None,
                    suggestion: None,
                    auto_fixable: false,
                });
            }
        }

        None
    }

    fn check_capitalization(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let tag_pattern_re = TAG_PATTERN.as_ref()?;
        let source_first = first_content_grapheme(&segment.source, tag_pattern_re).map(|it| it.0);
        let target_first = first_content_grapheme(&segment.target, tag_pattern_re);

        match (source_first, target_first) {
            (Some(s), Some((t, target_span))) => {
                let source_upper = s.is_uppercase();
                let target_upper = t.is_uppercase();

                // Only flag if source starts with uppercase and the target starts
                // with a cased character that is lowercase; caseless scripts such
                // as Japanese cannot mismatch.
                if source_upper && !target_upper && t.is_lowercase() {
                    Some(QaIssue {
                        rule_id: rule.id.clone(),
                        rule_name: rule.name.clone(),
                        category: rule.category,
                        severity: rule.severity,
                        message: format!(
                            "Capitalization mismatch: source starts with '{s}', target with '{t}'"
                        ),
                        source_span: None,
                        target_span: Some(target_span),
                        suggestion: Some(format!("Consider capitalizing '{}'", t.to_uppercase())),
                        auto_fixable: true,
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn check_url_preservation(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let url_pattern_re = URL_PATTERN.as_ref()?;
        let source_urls: Vec<&str> = url_pattern_re
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        if source_urls.is_empty() {
            return None;
        }

        let target_urls: Vec<&str> = url_pattern_re
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        let missing: Vec<&str> = source_urls
            .iter()
            .filter(|u| !target_urls.contains(u))
            .copied()
            .collect();

        if !missing.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Missing URL(s): {}", missing.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Ensure all URLs from source are preserved".to_string()),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_email_preservation(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        let email_pattern_re = EMAIL_PATTERN.as_ref()?;
        let source_emails: Vec<&str> = email_pattern_re
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        if source_emails.is_empty() {
            return None;
        }

        let target_emails: Vec<&str> = email_pattern_re
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        let missing: Vec<&str> = source_emails
            .iter()
            .filter(|e| !target_emails.contains(e))
            .copied()
            .collect();

        if !missing.is_empty() {
            Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Missing email(s): {}", missing.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some(
                    "Ensure all email addresses from source are preserved".to_string(),
                ),
                auto_fixable: false,
            })
        } else {
            None
        }
    }

    fn check_double_word(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Check for repeated consecutive words in target
        let words: Vec<&str> = segment.target.split_whitespace().collect();

        if words.len() < 2 {
            return None;
        }

        for i in 0..words.len() - 1 {
            let word = words[i].to_lowercase();
            let next_word = words[i + 1].to_lowercase();

            // Skip very short words (a, I, etc.) and numbers
            if word.len() < 2 {
                continue;
            }

            // Skip if word is a number
            if word.chars().all(|c| c.is_numeric()) {
                continue;
            }

            if word == next_word {
                return Some(QaIssue {
                    rule_id: rule.id.clone(),
                    rule_name: rule.name.clone(),
                    category: rule.category,
                    severity: rule.severity,
                    message: format!("Repeated word: \"{}\"", words[i]),
                    source_span: None,
                    target_span: None,
                    suggestion: Some(format!("Remove duplicate \"{}\"", words[i])),
                    auto_fixable: true,
                });
            }
        }

        None
    }

    fn check_date_format(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Common date patterns to check for preservation
        // ISO: 2024-01-15, YYYY-MM-DD
        // US: 01/15/2024, MM/DD/YYYY
        // EU: 15/01/2024, DD/MM/YYYY, 15.01.2024
        // Written: January 15, 2024
        let date_pattern = DATE_PATTERN.as_ref()?;

        let source_dates: Vec<&str> = date_pattern
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        if source_dates.is_empty() {
            return None;
        }

        let target_dates: Vec<&str> = date_pattern
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        // Check if same number of dates exist
        if source_dates.len() != target_dates.len() {
            return Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!(
                    "Date count mismatch: source has {}, target has {}",
                    source_dates.len(),
                    target_dates.len()
                ),
                source_span: None,
                target_span: None,
                suggestion: Some("Check that all dates are preserved".to_string()),
                auto_fixable: false,
            });
        }

        None
    }

    fn check_currency(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Common currency patterns: $100, €50, £30, ¥1000, 100 USD, 50 EUR, etc.
        let currency_pattern = CURRENCY_PATTERN.as_ref()?;

        let source_currencies: Vec<&str> = currency_pattern
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        if source_currencies.is_empty() {
            return None;
        }

        let target_currencies: Vec<&str> = currency_pattern
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        if source_currencies.len() != target_currencies.len() {
            return Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!(
                    "Currency count mismatch: source has {}, target has {}",
                    source_currencies.len(),
                    target_currencies.len()
                ),
                source_span: None,
                target_span: None,
                suggestion: Some("Check that all currency values are preserved".to_string()),
                auto_fixable: false,
            });
        }

        None
    }

    fn check_measurement(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Common measurement patterns: 10 km, 5.5 kg, 100 m², 20°C, etc.
        let measurement_pattern = MEASUREMENT_PATTERN.as_ref()?;

        let source_measurements: Vec<&str> = measurement_pattern
            .find_iter(&segment.source)
            .map(|m| m.as_str())
            .collect();

        if source_measurements.is_empty() {
            return None;
        }

        let target_measurements: Vec<&str> = measurement_pattern
            .find_iter(&segment.target)
            .map(|m| m.as_str())
            .collect();

        if source_measurements.len() != target_measurements.len() {
            return Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!(
                    "Measurement count mismatch: source has {}, target has {}",
                    source_measurements.len(),
                    target_measurements.len()
                ),
                source_span: None,
                target_span: None,
                suggestion: Some("Check that all measurements are preserved".to_string()),
                auto_fixable: false,
            });
        }

        None
    }

    fn check_repeated_punctuation(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Check for repeated punctuation like "..", "!!", "??", ",," etc.
        // These are common typos
        let repeated_punct_pattern = REPEATED_PUNCTUATION_PATTERN.as_ref()?;

        // Check if source has repeated punctuation (intentional, like "...")
        let source_has_repeated = repeated_punct_pattern.is_match(&segment.source);

        if let Some(m) = repeated_punct_pattern.find(&segment.target) {
            let repeated = m.as_str();

            // Allow "..." (ellipsis) and "!?" or "?!" (interrobang) if source has similar
            let is_ellipsis = repeated == "..." || repeated == "。。。";
            let is_interrobang =
                repeated == "!?" || repeated == "?!" || repeated == "！？" || repeated == "？！";

            if is_ellipsis || is_interrobang {
                // These are often intentional
                if source_has_repeated {
                    return None;
                }
            }

            // Skip if source also has the same repeated punctuation
            if segment.source.contains(repeated) {
                return None;
            }

            return Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Repeated punctuation: \"{repeated}\""),
                source_span: None,
                target_span: Some(TextSpan {
                    start: m.start(),
                    end: m.end(),
                }),
                suggestion: Some("Check for typo or intentional repetition".to_string()),
                auto_fixable: false,
            });
        }

        None
    }

    fn check_suspicious_characters(&self, rule: &QaRule, segment: &Segment) -> Option<QaIssue> {
        // Check for suspicious characters that might indicate encoding issues or typos
        let suspicious_chars: Vec<(char, &str)> = vec![
            ('\u{FFFD}', "replacement character (encoding error)"),
            ('\u{0000}', "null character"),
            ('\u{00A0}', "non-breaking space (might be intentional)"),
            ('\u{2028}', "line separator"),
            ('\u{2029}', "paragraph separator"),
            ('\u{FEFF}', "byte order mark"),
            ('\u{200B}', "zero-width space"),
            ('\u{200C}', "zero-width non-joiner"),
            ('\u{200D}', "zero-width joiner"),
            ('\u{202A}', "left-to-right embedding"),
            ('\u{202B}', "right-to-left embedding"),
            ('\u{202C}', "pop directional formatting"),
            ('\u{202D}', "left-to-right override"),
            ('\u{202E}', "right-to-left override"),
        ];

        let mut found: Vec<&str> = Vec::new();

        for (char, desc) in &suspicious_chars {
            if segment.target.contains(*char) && !segment.source.contains(*char) {
                found.push(*desc);
            }
        }

        if !found.is_empty() {
            return Some(QaIssue {
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                category: rule.category,
                severity: rule.severity,
                message: format!("Suspicious character(s): {}", found.join(", ")),
                source_span: None,
                target_span: None,
                suggestion: Some("Check for encoding issues or unintended characters".to_string()),
                auto_fixable: false,
            });
        }

        None
    }
}

/// Which of `.` and `,` a locale uses as its decimal separator.
///
/// The old normalization deleted both, so `1.5` and `15` normalized to the same
/// string and a translator could drop a decimal point without QA noticing. The
/// separators are locale-dependent, so the rule needs the locale; where it does
/// not have one, [`NumberConvention::DigitsOnly`] preserves the old, lenient
/// behaviour rather than picking a convention at random.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NumberConvention {
    /// `1,234.5` — `.` decimal, `,` grouping.
    DotDecimal,
    /// `1.234,5` — `,` decimal, `.` grouping.
    CommaDecimal,
    /// The locale did not settle the question: compare digits only.
    DigitsOnly,
}

/// Primary language subtags that write the decimal separator as `,`. Anything
/// not listed and not in [`DOT_DECIMAL_LANGUAGES`] is a refusal, not a default.
const COMMA_DECIMAL_LANGUAGES: &[&str] = &[
    "af", "az", "be", "bg", "bs", "ca", "cs", "da", "de", "el", "es", "et", "eu", "fi", "fr", "gl",
    "hr", "hu", "hy", "id", "is", "it", "ka", "kk", "lt", "lv", "mk", "mn", "nb", "nl", "nn", "no",
    "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "tr", "uk", "vi",
];

/// Primary language subtags that write the decimal separator as `.`.
const DOT_DECIMAL_LANGUAGES: &[&str] = &[
    "bn", "en", "ga", "he", "hi", "iw", "ja", "km", "ko", "ms", "my", "si", "sw", "ta", "te", "th",
    "ur", "zh",
];

impl NumberConvention {
    /// `None` when the locale is absent or not one this table can answer for —
    /// the caller must then refuse to decide rather than assume.
    fn for_locale(locale: Option<&str>) -> Option<Self> {
        let locale = locale?.trim();
        let primary = locale
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if primary.is_empty() {
            return None;
        }
        if DOT_DECIMAL_LANGUAGES.contains(&primary.as_str()) {
            Some(Self::DotDecimal)
        } else if COMMA_DECIMAL_LANGUAGES.contains(&primary.as_str()) {
            Some(Self::CommaDecimal)
        } else {
            None
        }
    }

    /// A locale-independent spelling of one number as the number pattern found
    /// it: at most one `.` or `,` group, so the separator's role is the only
    /// question. Grouping separators vanish; a decimal separator becomes `.`
    /// with insignificant trailing zeros removed, so `1.50` and `1.5` agree.
    fn canonical(self, raw: &str) -> String {
        let decimal = match self {
            Self::DotDecimal => '.',
            Self::CommaDecimal => ',',
            Self::DigitsOnly => return raw.replace([',', '.'], ""),
        };

        match raw.split_once(decimal) {
            None => raw.replace([',', '.'], ""),
            Some((integer, fraction)) => {
                let integer = integer.replace([',', '.'], "");
                let fraction = fraction.replace([',', '.'], "");
                let fraction = fraction.trim_end_matches('0');
                if fraction.is_empty() {
                    integer
                } else {
                    format!("{integer}.{fraction}")
                }
            }
        }
    }
}

/// The first character that is neither whitespace nor inside a tag, together
/// with the byte span of the **grapheme cluster** it opens, in the original
/// string.
///
/// `capitalization` used to emit `TextSpan { start: 0, end: 1 }` unconditionally.
/// That is wrong three ways at once: it ignores leading whitespace and tags, it
/// cuts one byte out of a multi-byte scalar (so any Cyrillic, Greek or accented
/// Latin initial produced a span that panics when sliced), and it stops short of
/// the combining marks that belong to the same visible letter. Returning the
/// real cluster fixes all three.
fn first_content_grapheme(text: &str, tag_pattern: &Regex) -> Option<(char, TextSpan)> {
    let tags: Vec<(usize, usize)> = tag_pattern
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect();

    let start = text.char_indices().find_map(|(index, ch)| {
        let inside_tag = tags.iter().any(|(from, to)| index >= *from && index < *to);
        (!inside_tag && !ch.is_whitespace()).then_some(index)
    })?;

    let rest = text.get(start..)?;
    let cluster = UnicodeSegmentation::graphemes(rest, true).next()?;
    let ch = cluster.chars().next()?;
    Some((
        ch,
        TextSpan {
            start,
            end: start + cluster.len(),
        },
    ))
}

/// Preferred target term by entry id, over the snapshot the recognizer was run
/// against.
///
/// [`GlossarySnapshot::new`] filters to approved entries and refuses duplicate
/// ids, and every hit's `entry_id` is copied from an entry of that same
/// snapshot, so this map answers for every hit the recognition can contain —
/// which is why the projection needs no `expect`, and why the `status ==
/// Approved` filter this replaces was checking something already guaranteed.
fn preferred_terms(snapshot: &GlossarySnapshot) -> std::collections::HashMap<Uuid, &str> {
    snapshot
        .entries()
        .iter()
        .map(|entry| (entry.id, entry.target_term.as_str()))
        .collect()
}

/// A target that is present and empty — the pair `("", 1)`.
///
/// This is a finished decision: the correct rendering of this source is nothing.
/// Every QA rule is a statement about target *content* measured against source
/// content, and there is no target content here, so every one of them would be
/// asserting something false — that a tag is missing from a translation that
/// deliberately has no text, that a number was dropped, that a URL was lost.
/// The pair is the only thing that can tell this apart from an untranslated
/// segment, which is why presence may never be re-derived from emptiness.
///
/// An **absent** target `("", 0)` is not this, and is checked exactly as before.
fn target_is_decided_empty(segment: &Segment) -> bool {
    segment.target_present && segment.target.is_empty()
}

/// Bracket variants that are considered interchangeable between languages, so a
/// Japanese target using `（）` still matches an English source using `()`.
const BRACKET_CLASSES: &[(&[char], &[char])] = &[
    (&['(', '（', '﹙', '｟'], &[')', '）', '﹚', '｠']),
    (
        &['[', '［', '【', '〔', '〖'],
        &[']', '］', '】', '〕', '〗'],
    ),
    (&['{', '｛'], &['}', '｝']),
    (&['<', '＜', '〈', '《'], &['>', '＞', '〉', '》']),
    (&['「', '『'], &['」', '』']),
];

/// Collapse configured bracket pairs into equivalence classes, so each class is
/// counted once with all of its interchangeable variants.
fn group_bracket_pairs(pairs: &[(char, char)]) -> Vec<(Vec<char>, Vec<char>)> {
    let mut groups: Vec<(Vec<char>, Vec<char>)> = Vec::new();
    let mut class_of_group: Vec<Option<usize>> = Vec::new();

    for (open, close) in pairs {
        let class = BRACKET_CLASSES
            .iter()
            .position(|(opens, _)| opens.contains(open));

        let existing = class.and_then(|class| {
            class_of_group
                .iter()
                .position(|group_class| *group_class == Some(class))
        });

        match existing {
            Some(idx) => {
                let (opens, closes) = &mut groups[idx];
                if !opens.contains(open) {
                    opens.push(*open);
                }
                if !closes.contains(close) {
                    closes.push(*close);
                }
            }
            None => {
                let mut opens = vec![*open];
                let mut closes = vec![*close];
                if let Some(class) = class {
                    let (class_opens, class_closes) = BRACKET_CLASSES[class];
                    opens.extend(class_opens.iter().copied().filter(|c| c != open));
                    closes.extend(class_closes.iter().copied().filter(|c| c != close));
                }
                groups.push((opens, closes));
                class_of_group.push(class);
            }
        }
    }

    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::QaCategory;

    fn make_segment(source: &str) -> Segment {
        Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, source.to_string())
    }

    /// A **present** target carrying `target`. Presence is stated, never
    /// derived: `make_segment_with_target(src, "")` is the present-empty pair
    /// `("", 1)`, which the old helper could not express at all.
    fn make_segment_with_target(source: &str, target: &str) -> Segment {
        make_segment_with_pair(source, target, true)
    }

    /// The explicit pair. `present = false` requires an empty target, which is
    /// the only absent state the model allows.
    fn make_segment_with_pair(source: &str, target: &str, present: bool) -> Segment {
        assert!(
            present || target.is_empty(),
            "an absent target must be empty"
        );
        let mut seg = Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, source.to_string());
        seg.target = target.to_string();
        seg.target_present = present;
        seg
    }

    fn inconsistency_profile(enabled: bool) -> QaProfile {
        QaProfile {
            name: "Inconsistency test profile".to_string(),
            rules: vec![QaRule {
                id: "inconsistent_translation".to_string(),
                name: "Inconsistent Translation".to_string(),
                category: QaCategory::Consistency,
                severity: QaSeverity::Warning,
                enabled,
                settings: Default::default(),
            }],
            auto_check: true,
            block_on_error: true,
            block_on_warning: false,
        }
    }

    fn inconsistency_issue(result: &QaResult) -> &QaIssue {
        result
            .issues
            .iter()
            .find(|issue| issue.rule_id == "inconsistent_translation")
            .expect("inconsistency issue")
    }

    /// The refusal path exists so a rule can disable itself instead of an
    /// `unwrap` taking down a QA run; this proves no rule actually takes it.
    #[test]
    fn protected_spans_are_the_tags_and_placeholders_in_order() {
        let text = "Press <b>{key}</b> to pay %1$d of %s (100% sure, 50%%).";
        let found: Vec<(&str, ProtectedKind)> = protected_spans(text)
            .iter()
            .map(|span| (&text[span.start..span.end], span.kind))
            .collect();
        assert_eq!(
            found,
            [
                ("<b>", ProtectedKind::Tag),
                ("{key}", ProtectedKind::Placeholder),
                ("</b>", ProtectedKind::Tag),
                ("%1$d", ProtectedKind::Placeholder),
                ("%s", ProtectedKind::Placeholder),
            ],
            "prose percent signs are not placeholders"
        );
        for span in protected_spans(text) {
            assert_eq!(span.text, &text[span.start..span.end]);
        }
        // Offsets are bytes, also after multi-byte text.
        let japanese = "提灯を{count}個見つけた";
        let spans = protected_spans(japanese);
        assert_eq!(spans.len(), 1);
        assert_eq!(&japanese[spans[0].start..spans[0].end], "{count}");
        assert!(protected_spans("No markup here.").is_empty());
        // A placeholder inside a tag belongs to the tag.
        let nested = "<a href=\"{url}\">link</a>";
        let texts: Vec<String> = protected_spans(nested)
            .into_iter()
            .map(|span| span.text)
            .collect();
        assert_eq!(texts, ["<a href=\"{url}\">", "</a>"]);
    }

    #[test]
    fn missing_protected_counts_repeats_and_keeps_source_order() {
        let source = "<b>{key}</b> and <b>{other}</b>";
        let missing = |target: &str| -> Vec<String> {
            missing_protected(source, target)
                .into_iter()
                .map(|span| span.text)
                .collect()
        };
        assert_eq!(
            missing(""),
            ["<b>", "{key}", "</b>", "<b>", "{other}", "</b>"]
        );
        assert_eq!(missing("<b>{key}</b>"), ["<b>", "{other}", "</b>"]);
        assert_eq!(missing("{other}<b></b>{key}<b></b>"), Vec::<String>::new());
        // What QA's missing-tag rule reports is a subset of this.
        assert_eq!(missing("{key} {other} <b></b>"), ["<b>", "</b>"]);
    }

    #[test]
    fn every_rule_pattern_compiles() {
        for (name, pattern) in ALL_RULE_PATTERNS {
            assert!(pattern.is_some(), "{name} failed to compile");
        }
    }

    #[test]
    fn test_empty_target() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment("Hello");
        let result = engine.check_segment(&segment);
        assert!(result.has_errors());
    }

    #[test]
    fn absent_target_is_a_missing_translation_and_present_empty_is_not() {
        let engine = QaEngine::new(QaProfile::default());

        let absent = make_segment_with_pair("Hello", "", false);
        let absent_result = engine.check_segment(&absent);
        assert!(
            absent_result
                .issues
                .iter()
                .any(|i| i.rule_id == "empty_target" && i.severity == QaSeverity::Error),
            "{:?}",
            absent_result.issues
        );

        let present_empty = make_segment_with_pair("Hello", "", true);
        let present_result = engine.check_segment(&present_empty);
        assert!(
            present_result.issues.is_empty(),
            "a deliberately empty target is a decision, not a defect: {:?}",
            present_result.issues
        );
        assert!(present_result.passed);
    }

    #[test]
    fn present_empty_target_silences_every_content_rule() {
        let engine = QaEngine::new(QaProfile::default());
        // A source rich enough to trip tags, placeholders, numbers, URLs,
        // emails, dates, currency, measurement and spacing all at once.
        let source = " <b>Visit</b> https://example.com or mail a@b.com about \
                      {count} items on 2024-01-15 for $12.00 over 10 km. ";

        let present_empty = engine.check_segment(&make_segment_with_pair(source, "", true));
        assert!(
            present_empty.issues.is_empty(),
            "{:?}",
            present_empty.issues
        );

        // The same source with an absent target still reports, so the silence
        // above is presence, not a disabled rule set.
        let absent = engine.check_segment(&make_segment_with_pair(source, "", false));
        assert!(!absent.issues.is_empty());
    }

    #[test]
    fn present_empty_target_is_not_an_inconsistency_variant() {
        let engine = QaEngine::new(inconsistency_profile(true));
        let segments = vec![
            make_segment_with_target("Same source", "rendered"),
            make_segment_with_pair("Same source", "", true),
            make_segment_with_pair("Same source", "", false),
        ];

        let batch = engine.check_batch(&segments);
        assert!(
            batch.results.iter().all(|result| result.issues.is_empty()),
            "{:?}",
            batch.results
        );
    }

    #[test]
    fn test_untranslated() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello", "Hello");
        let result = engine.check_segment(&segment);
        assert!(result.has_warnings());
    }

    #[test]
    fn test_bracket_balance() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello (world)", "こんにちは（世界");
        let result = engine.check_segment(&segment);
        assert!(result.has_errors());
    }

    #[test]
    fn test_fullwidth_brackets_match_ascii_source() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello (world)", "こんにちは（世界）");
        let result = engine.check_segment(&segment);
        assert!(!result.has_errors(), "{:?}", result.issues);
        assert!(!result.has_warnings(), "{:?}", result.issues);
    }

    #[test]
    fn test_caseless_target_is_not_a_capitalization_mismatch() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello world", "こんにちは世界");
        let result = engine.check_segment(&segment);
        assert!(
            !result.issues.iter().any(|i| i.rule_id == "capitalization"),
            "{:?}",
            result.issues
        );
    }

    fn capitalization_issue(segment: &Segment) -> Option<QaIssue> {
        let engine = QaEngine::new(QaProfile::default());
        engine
            .check_segment(segment)
            .issues
            .into_iter()
            .find(|issue| issue.rule_id == "capitalization")
    }

    #[test]
    fn capitalization_span_covers_the_real_initial_grapheme() {
        // (target, expected slice) — Cyrillic, Greek, accented Latin, a
        // combining sequence, an astral initial, and the tag/whitespace offset
        // the fixed `0..1` span also got wrong.
        let cases = [
            ("привет мир", "п"),
            ("γειά σου", "γ"),
            ("école ouverte", "é"),
            ("e\u{301}cole ouverte", "e\u{301}"),
            ("  <b>привет</b> мир", "п"),
        ];

        for (target, expected) in cases {
            let segment = make_segment_with_target("Hello world", target);
            let issue = capitalization_issue(&segment)
                .unwrap_or_else(|| panic!("expected a capitalization finding for {target:?}"));
            let span = issue
                .target_span
                .unwrap_or_else(|| panic!("expected a target span for {target:?}"));
            // Slicing is the assertion: a mid-scalar span panics here.
            assert_eq!(
                &segment.target[span.start..span.end],
                expected,
                "{target:?}"
            );
        }
    }

    fn has_rule(result: &QaResult, rule_id: &str) -> bool {
        result.issues.iter().any(|issue| issue.rule_id == rule_id)
    }

    fn spacing_profile() -> QaProfile {
        QaProfile {
            name: "Spacing".to_string(),
            rules: vec![QaRule {
                id: "leading_trailing_spaces".to_string(),
                name: "Leading/Trailing Spaces".to_string(),
                category: QaCategory::Consistency,
                severity: QaSeverity::Warning,
                enabled: true,
                settings: Default::default(),
            }],
            auto_check: true,
            block_on_error: true,
            block_on_warning: false,
        }
    }

    #[test]
    fn leading_trailing_spaces_counts_scalars_not_bytes() {
        let engine = QaEngine::new(spacing_profile());

        // One ideographic space against one ASCII space: three bytes against
        // one, and the same amount of space. No finding.
        let japanese = make_segment_with_target(" Hello ", "\u{3000}こんにちは\u{3000}");
        assert!(
            !has_rule(&engine.check_segment(&japanese), "leading_trailing_spaces"),
            "{:?}",
            engine.check_segment(&japanese).issues
        );

        // A genuinely different count is still a finding.
        let dropped = make_segment_with_target(" Hello ", "こんにちは");
        assert!(has_rule(
            &engine.check_segment(&dropped),
            "leading_trailing_spaces"
        ));
        let doubled = make_segment_with_target(" Hello ", "\u{3000}\u{3000}こんにちは\u{3000}");
        assert!(has_rule(
            &engine.check_segment(&doubled),
            "leading_trailing_spaces"
        ));
    }

    fn number_profile() -> QaProfile {
        QaProfile {
            name: "Numbers".to_string(),
            rules: vec![QaRule {
                id: "number_mismatch".to_string(),
                name: "Number Mismatch".to_string(),
                category: QaCategory::Formatting,
                severity: QaSeverity::Warning,
                enabled: true,
                settings: Default::default(),
            }],
            auto_check: true,
            block_on_error: true,
            block_on_warning: false,
        }
    }

    fn number_finding(
        source_locale: &str,
        target_locale: &str,
        source: &str,
        target: &str,
    ) -> bool {
        let engine = QaEngine::new(number_profile()).with_locales(source_locale, target_locale);
        has_rule(
            &engine.check_segment(&make_segment_with_target(source, target)),
            "number_mismatch",
        )
    }

    #[test]
    fn number_mismatch_reads_the_separator_roles_from_the_locale() {
        // English target: `.` is the decimal point, `,` groups.
        assert!(
            number_finding("en", "en", "It costs 1.5 units", "It costs 15 units"),
            "1.5 rendered as 15 is a dropped decimal point, not a formatting variant"
        );
        assert!(!number_finding(
            "en",
            "en",
            "It costs 1,000 units",
            "It costs 1000 units"
        ));

        // German target: the roles invert, and the same pair is correct.
        assert!(!number_finding(
            "en",
            "de",
            "It costs 1.5 units",
            "Es kostet 1,5 Einheiten"
        ));
        assert!(!number_finding(
            "en",
            "de",
            "It costs 1,000 units",
            "Es kostet 1.000 Einheiten"
        ));
        assert!(number_finding(
            "en",
            "de",
            "It costs 1.5 units",
            "Es kostet 15 Einheiten"
        ));

        // Full locale tags and case resolve the same way as bare subtags.
        assert!(number_finding(
            "en-US",
            "EN_GB",
            "It costs 1.5 units",
            "It costs 15 units"
        ));
    }

    #[test]
    fn number_mismatch_refuses_to_guess_without_a_usable_locale() {
        // No locales at all, and a locale outside the table: both refuse, and a
        // refusal means the lenient digits-only comparison, never a claimed
        // mismatch the rule cannot prove.
        let no_locale = QaEngine::new(number_profile());
        assert!(!has_rule(
            &no_locale.check_segment(&make_segment_with_target("1.5", "15")),
            "number_mismatch"
        ));
        assert!(!number_finding("en", "und", "1.5", "15"));

        // Refusal is not blindness: a number that is simply absent still counts.
        assert!(!has_rule(
            &no_locale.check_segment(&make_segment_with_target("5 items", "5つ")),
            "number_mismatch"
        ));
        assert!(has_rule(
            &no_locale.check_segment(&make_segment_with_target("5 items", "アイテム")),
            "number_mismatch"
        ));
    }

    #[test]
    fn test_number_mismatch() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("There are 5 items", "5つのアイテムがあります");
        let result = engine.check_segment(&segment);
        assert!(!result.has_warnings()); // Should pass - number is present

        let segment2 = make_segment_with_target("There are 5 items", "アイテムがあります");
        let result2 = engine.check_segment(&segment2);
        assert!(result2.has_warnings()); // Should fail - number missing
    }

    #[test]
    fn test_placeholder_mismatch() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target("Hello {name}", "こんにちは");
        let result = engine.check_segment(&segment);
        assert!(result.has_errors());
    }

    #[test]
    fn translated_icu_branches_are_not_brace_placeholders() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target(
            "{count, plural, one {# lantern} other {# lanterns}}",
            "{count, plural, one {# lanterne} other {# lanternes}}",
        );
        let result = engine.check_segment(&segment);
        assert!(!result.has_errors(), "{:?}", result.issues);

        let with_name = make_segment_with_target(
            "{name} has {count, plural, one {# lantern} other {# lanterns}}",
            "{name} a {count, plural, one {# lanterne} other {# lanternes}}",
        );
        let result = engine.check_segment(&with_name);
        assert!(!result.has_errors(), "{:?}", result.issues);
    }

    #[test]
    fn placeholders_inside_icu_branches_are_still_checked() {
        let engine = QaEngine::new(QaProfile::default());
        let segment = make_segment_with_target(
            "{count, plural, one {{name} lantern} other {{name} lanterns}}",
            "{count, plural, one {{name} lanterne} other {lanternes}}",
        );
        let result = engine.check_segment(&segment);
        assert!(result.has_errors(), "{:?}", result.issues);
        assert!(
            result
                .issues
                .iter()
                .any(|issue| issue.rule_id == "placeholder_mismatch"),
            "{:?}",
            result.issues
        );
    }

    fn voiced(source: &str, target: &str, scope: VoiceScope) -> (Segment, VoiceScope) {
        (make_segment_with_target(source, target), scope)
    }

    fn batch_with_voice(cast: Vec<(Segment, VoiceScope)>) -> BatchQaResult {
        let scopes = cast
            .iter()
            .map(|(segment, scope)| (segment.id, scope.clone()))
            .collect();
        let segments: Vec<Segment> = cast.into_iter().map(|(segment, _)| segment).collect();
        QaEngine::new(inconsistency_profile(true))
            .with_voice_scopes(scopes)
            .check_batch(&segments)
    }

    #[test]
    fn two_voices_saying_the_same_line_differently_are_not_inconsistent() {
        let batch = batch_with_voice(vec![
            voiced("I hate it.", "嫌い。", VoiceScope::new("miyako", "p3")),
            voiced("I hate it.", "きらいです……", VoiceScope::new("kaoru", "p1")),
        ]);
        assert!(
            batch.results.iter().all(|result| result.issues.is_empty()),
            "{:?}",
            batch.results
        );

        // Two named phases of the same character are two voices too.
        let phases = batch_with_voice(vec![
            voiced("I hate it.", "嫌い。", VoiceScope::new("miyako", "p1-shy")),
            voiced(
                "I hate it.",
                "だいっきらい！",
                VoiceScope::new("miyako", "p3-yandere"),
            ),
        ]);
        assert!(phases.results.iter().all(|result| result.issues.is_empty()));
    }

    #[test]
    fn one_voice_saying_the_same_line_two_ways_is_still_inconsistent() {
        let batch = batch_with_voice(vec![
            voiced("I hate it.", "嫌い。", VoiceScope::new("miyako", "p3")),
            voiced(
                "I hate it.",
                "だいっきらい！",
                VoiceScope::new("miyako", "p3"),
            ),
        ]);
        assert!(
            batch.results.iter().all(|result| {
                result
                    .issues
                    .iter()
                    .any(|issue| issue.rule_id == "inconsistent_translation")
            }),
            "{:?}",
            batch.results
        );

        // An unattributed segment has no voice to violate, so it never splits a
        // group — the backward-compatibility guarantee `VoiceScope::compare`
        // makes for every legacy row.
        let unattributed = batch_with_voice(vec![
            voiced("I hate it.", "嫌い。", VoiceScope::none()),
            voiced(
                "I hate it.",
                "だいっきらい！",
                VoiceScope::new("miyako", "p3"),
            ),
        ]);
        assert!(unattributed.results.iter().all(|result| {
            result
                .issues
                .iter()
                .any(|issue| issue.rule_id == "inconsistent_translation")
        }));
    }

    /// The `tm_engine.rs:557` guarantee, for QA: with voice off, the same input
    /// produces the same issues it produced before the voice model existed.
    #[test]
    fn voice_disabled_groups_exactly_as_before() {
        let engine = QaEngine::new(inconsistency_profile(true));
        let segments = vec![
            make_segment_with_target("I hate it.", "嫌い。"),
            make_segment_with_target("I hate it.", "だいっきらい！"),
        ];

        let batch = engine.check_batch(&segments);
        assert!(batch.results.iter().all(|result| {
            result
                .issues
                .iter()
                .any(|issue| issue.rule_id == "inconsistent_translation")
        }));

        // And the message is unchanged, not merely present.
        assert_eq!(
            inconsistency_issue(&batch.results[0]).message,
            "Inconsistent translation (2 variants): \"だいっきらい！\", \"嫌い。\""
        );
    }

    #[test]
    fn check_batch_inconsistency_preview_handles_multibyte_text_without_ellipsis() {
        let engine = QaEngine::new(inconsistency_profile(true));
        let first_target = format!("a{}", "あ".repeat(20));
        let segments = vec![
            make_segment_with_target("Same source", &first_target),
            make_segment_with_target("Same source", "別の訳"),
        ];

        let batch = engine.check_batch(&segments);
        let issue = inconsistency_issue(&batch.results[0]);

        assert!(issue
            .message
            .contains("Inconsistent translation (2 variants):"));
        assert!(issue.message.contains(&format!("\"{first_target}\"")));
        assert!(!issue.message.contains("..."));
        assert_eq!(batch.results.len(), 2);
        assert!(batch.results.iter().all(|result| {
            result
                .issues
                .iter()
                .any(|issue| issue.rule_id == "inconsistent_translation")
        }));
    }

    #[test]
    fn check_batch_inconsistency_preview_uses_scalar_count_and_keeps_short_multibyte_text() {
        let engine = QaEngine::new(inconsistency_profile(true));
        let short = "あいうえお";
        let segments = vec![
            make_segment_with_target("Same source", short),
            make_segment_with_target("Same source", "別の訳"),
        ];

        let batch = engine.check_batch(&segments);
        let issue = inconsistency_issue(&batch.results[0]);

        assert!(issue.message.contains(&format!("\"{short}\"")));
        assert!(!issue.message.contains("..."));
    }

    #[test]
    fn check_batch_inconsistency_preview_limits_ascii_and_supplementary_scalars() {
        let engine = QaEngine::new(inconsistency_profile(true));
        let ascii = "a".repeat(31);
        let exact = "あ".repeat(30);
        let supplementary = "😀".repeat(31);

        let ascii_batch = engine.check_batch(&[
            make_segment_with_target("ASCII source", &ascii),
            make_segment_with_target("ASCII source", "other"),
        ]);
        let ascii_message = inconsistency_issue(&ascii_batch.results[0])
            .message
            .as_str();
        assert!(ascii_message.contains(&format!("\"{}...\"", "a".repeat(30))));
        assert!(!ascii_message.contains(&format!("\"{}\"", ascii)));

        let exact_batch = engine.check_batch(&[
            make_segment_with_target("Exact source", &exact),
            make_segment_with_target("Exact source", "other"),
        ]);
        let exact_message = inconsistency_issue(&exact_batch.results[0])
            .message
            .as_str();
        assert!(exact_message.contains(&format!("\"{exact}\"")));
        assert!(!exact_message.contains("..."));

        let supplementary_batch = engine.check_batch(&[
            make_segment_with_target("Emoji source", &supplementary),
            make_segment_with_target("Emoji source", "other"),
        ]);
        let supplementary_message = inconsistency_issue(&supplementary_batch.results[0])
            .message
            .as_str();
        assert!(supplementary_message.contains(&format!("\"{}...\"", "😀".repeat(30))));
        assert!(!supplementary_message.contains(&format!("\"{}\"", supplementary)));
    }

    #[test]
    fn check_batch_inconsistency_preserves_sorting_assignment_limit_and_rule_gate() {
        let engine = QaEngine::new(inconsistency_profile(true));
        let segments = vec![
            make_segment_with_target("Same source", "zeta"),
            make_segment_with_target("Same source", "alpha"),
            make_segment_with_target("Same source", "middle"),
            make_segment_with_target("Same source", "delta"),
        ];

        let batch = engine.check_batch(&segments);
        let first_message = inconsistency_issue(&batch.results[0]).message.clone();
        assert_eq!(
            first_message,
            "Inconsistent translation (4 variants): \"alpha\", \"delta\", \"middle\", ..."
        );
        assert!(batch.results.iter().all(|result| {
            inconsistency_issue(result).message == first_message
                && inconsistency_issue(result).severity == QaSeverity::Warning
        }));

        let disabled_engine = QaEngine::new(inconsistency_profile(false));
        let disabled_batch = disabled_engine.check_batch(&segments[..2]);
        assert_eq!(disabled_batch.results.len(), 2);
        assert!(disabled_batch
            .results
            .iter()
            .all(|result| result.issues.is_empty()));
    }
}

#[cfg(test)]
#[path = "qa_engine/terminology_tests.rs"]
mod terminology_tests;

#[cfg(test)]
#[path = "qa_engine/rule_coverage_tests.rs"]
mod rule_coverage_tests;
