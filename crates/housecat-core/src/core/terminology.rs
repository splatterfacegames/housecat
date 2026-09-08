//! Pure terminology recognition over an immutable glossary snapshot.
//!
//! All spans emitted here are half-open UTF-8 byte spans into the original text.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use icu_casemap::CaseMapper;
use icu_locale_core::Locale;
use icu_normalizer::ComposingNormalizer;
use icu_properties::props::{GeneralCategory, GeneralCategoryGroup, Script};
use icu_properties::script::ScriptWithExtensions;
use icu_properties::CodePointMapData;
use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

use crate::models::{GlossaryEntry, LanguageCode, TermStatus, TextSpan};

pub const COMPARISON_PROFILE_ID: &str = "nfc-default-full-fold-v1";
pub const UNIDIC_ARCHIVE_SHA256: &str =
    "24ac75fe4e44d973b55e65847c35fa4aec2db7a41a07b49ca125146db9fc1189";

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GlossarySnapshotId(String);

impl GlossarySnapshotId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceForm {
    Canonical,
    Synonym { index: usize },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetForm {
    Preferred,
    AdmittedSynonym { index: usize },
    Forbidden { index: usize },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceTermHit {
    pub entry_id: Uuid,
    pub form: SourceForm,
    pub matched_text: String,
    pub span: TextSpan,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TargetTermHit {
    pub entry_id: Uuid,
    pub form: TargetForm,
    pub matched_text: String,
    pub span: TextSpan,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TerminologyRecognition {
    pub comparison_profile_id: String,
    pub snapshot_id: GlossarySnapshotId,
    pub source_hits: Vec<SourceTermHit>,
    pub target_hits: Vec<TargetTermHit>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TermField {
    SourceTerm,
    SourceSynonym(usize),
    TargetTerm,
    TargetSynonym(usize),
    ForbiddenTerm(usize),
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum RecognitionError {
    #[error("snapshot identity is empty")]
    EmptySnapshotIdentity,
    #[error("duplicate glossary entry id: {0}")]
    DuplicateEntry(Uuid),
    #[error("empty {field:?} in approved glossary entry {entry_id}")]
    EmptyApprovedTerm { entry_id: Uuid, field: TermField },
    #[error("invalid {side} locale: {value}")]
    InvalidLocale { side: &'static str, value: String },
    #[error("normalization projection cannot represent this input")]
    InvalidProjection,
    #[error("Japanese tokenizer could not load: {0}")]
    JapaneseTokenizerUnavailable(String),
    #[error("Japanese tokenizer failed: {0}")]
    JapaneseTokenization(String),
}

#[derive(Clone, Debug)]
pub struct GlossarySnapshot {
    id: GlossarySnapshotId,
    entries: Arc<[GlossaryEntry]>,
}

impl GlossarySnapshot {
    pub fn new(
        identity: impl Into<String>,
        entries: Vec<GlossaryEntry>,
    ) -> Result<Self, RecognitionError> {
        let identity = identity.into();
        if identity.trim().is_empty() {
            return Err(RecognitionError::EmptySnapshotIdentity);
        }
        // A recognition snapshot is the immutable, approved view. Unapproved entries remain
        // valid glossary data (and may contain incomplete drafts), but cannot share an ID with
        // an approved entry and then re-enter target matching through that entry's active ID.
        let entries: Vec<_> = entries
            .into_iter()
            .filter(|entry| entry.status == TermStatus::Approved)
            .collect();
        let mut ids = HashSet::new();
        for entry in &entries {
            if !ids.insert(entry.id) {
                return Err(RecognitionError::DuplicateEntry(entry.id));
            }
            validate_entry(entry)?;
        }
        Ok(Self {
            id: GlossarySnapshotId(identity),
            entries: entries.into(),
        })
    }
    pub fn id(&self) -> &GlossarySnapshotId {
        &self.id
    }
    pub fn entries(&self) -> &[GlossaryEntry] {
        &self.entries
    }
}

fn validate_entry(entry: &GlossaryEntry) -> Result<(), RecognitionError> {
    validate_term(entry, TermField::SourceTerm, &entry.source_term)?;
    validate_term(entry, TermField::TargetTerm, &entry.target_term)?;
    for (index, term) in entry.source_synonyms.iter().enumerate() {
        validate_term(entry, TermField::SourceSynonym(index), term)?;
    }
    for (index, term) in entry.target_synonyms.iter().enumerate() {
        validate_term(entry, TermField::TargetSynonym(index), term)?;
    }
    for (index, term) in entry.forbidden_terms.iter().enumerate() {
        validate_term(entry, TermField::ForbiddenTerm(index), term)?;
    }
    Ok(())
}

fn validate_term(
    entry: &GlossaryEntry,
    field: TermField,
    term: &str,
) -> Result<(), RecognitionError> {
    if term.is_empty() {
        Err(RecognitionError::EmptyApprovedTerm {
            entry_id: entry.id,
            field,
        })
    } else {
        Ok(())
    }
}

pub struct TerminologyRecognitionRequest<'a> {
    pub source: &'a str,
    pub target: Option<&'a str>,
    pub source_locale: &'a str,
    pub target_locale: &'a str,
    pub snapshot: &'a GlossarySnapshot,
}

pub struct TerminologyRecognizer;

impl TerminologyRecognizer {
    pub fn recognize(
        request: TerminologyRecognitionRequest<'_>,
    ) -> Result<TerminologyRecognition, RecognitionError> {
        let source_locale = parse_locale("source", request.source_locale)?;
        let target_locale = parse_locale("target", request.target_locale)?;
        let mut source_hits = Vec::new();
        let mut active = HashSet::new();
        for entry in request
            .snapshot
            .entries()
            .iter()
            .filter(|entry| entry.status == TermStatus::Approved)
        {
            let source = ComparisonText::new(request.source, entry.case_sensitive)?;
            let hits = find_source_hits(entry, &source, &source_locale)?;
            if !hits.is_empty() {
                active.insert(entry.id);
                source_hits.extend(hits);
            }
        }
        let mut target_hits = Vec::new();
        if let Some(target) = request.target {
            for entry in request
                .snapshot
                .entries()
                .iter()
                .filter(|entry| active.contains(&entry.id))
            {
                let target = ComparisonText::new(target, entry.case_sensitive)?;
                target_hits.extend(find_target_hits(entry, &target, &target_locale)?);
            }
        }
        source_hits.sort_by(source_hit_order);
        target_hits.sort_by(target_hit_order);
        Ok(TerminologyRecognition {
            comparison_profile_id: COMPARISON_PROFILE_ID.to_owned(),
            snapshot_id: request.snapshot.id.clone(),
            source_hits,
            target_hits,
        })
    }
}

pub(super) fn parse_locale(side: &'static str, value: &str) -> Result<LanguageCode, RecognitionError> {
    // ICU4X validates and canonicalizes the Unicode locale identifier grammar. This deliberately
    // does not claim universal RFC 5646 registry or grandfathered/extlang validation.
    let locale =
        Locale::try_from_str(value.trim()).map_err(|_| RecognitionError::InvalidLocale {
            side,
            value: value.to_owned(),
        })?;
    Ok(LanguageCode::new_unchecked(&locale.to_string()))
}

fn find_source_hits(
    entry: &GlossaryEntry,
    input: &ComparisonText,
    locale: &LanguageCode,
) -> Result<Vec<SourceTermHit>, RecognitionError> {
    let mut hits = find_hits(
        entry,
        input,
        locale,
        &entry.source_term,
        SourceForm::Canonical,
    )?;
    for (index, term) in entry.source_synonyms.iter().enumerate() {
        hits.extend(find_hits(
            entry,
            input,
            locale,
            term,
            SourceForm::Synonym { index },
        )?);
    }
    Ok(hits)
}

fn find_target_hits(
    entry: &GlossaryEntry,
    input: &ComparisonText,
    locale: &LanguageCode,
) -> Result<Vec<TargetTermHit>, RecognitionError> {
    let mut hits = Vec::new();
    for (term, form) in std::iter::once((&entry.target_term, TargetForm::Preferred))
        .chain(
            entry
                .target_synonyms
                .iter()
                .enumerate()
                .map(|(index, term)| (term, TargetForm::AdmittedSynonym { index })),
        )
        .chain(
            entry
                .forbidden_terms
                .iter()
                .enumerate()
                .map(|(index, term)| (term, TargetForm::Forbidden { index })),
        )
    {
        for span in find_spans(entry, input, locale, term)? {
            hits.push(TargetTermHit {
                entry_id: entry.id,
                form,
                matched_text: input.original[span.start..span.end].to_owned(),
                span,
            });
        }
    }
    Ok(hits)
}

fn find_hits(
    entry: &GlossaryEntry,
    input: &ComparisonText,
    locale: &LanguageCode,
    term: &str,
    form: SourceForm,
) -> Result<Vec<SourceTermHit>, RecognitionError> {
    Ok(find_spans(entry, input, locale, term)?
        .into_iter()
        .map(|span| SourceTermHit {
            entry_id: entry.id,
            form,
            matched_text: input.original[span.start..span.end].to_owned(),
            span,
        })
        .collect())
}

fn find_spans(
    entry: &GlossaryEntry,
    input: &ComparisonText,
    locale: &LanguageCode,
    term: &str,
) -> Result<Vec<TextSpan>, RecognitionError> {
    let needle = ComparisonText::new(term, entry.case_sensitive)?;
    if needle.comparison.is_empty() {
        return Ok(Vec::new());
    }
    let mut spans = Vec::new();
    for start in overlapping_match_starts(&input.comparison, &needle.comparison) {
        let end = start + needle.comparison.len();
        let Some(span) = input.original_span(start, end) else {
            continue;
        }; // atom-split candidates are nonmatches
        if !entry.exact_match || exact_boundary(input, locale, term, &span)? {
            spans.push(span);
        }
    }
    Ok(spans)
}

fn exact_boundary(
    input: &ComparisonText,
    locale: &LanguageCode,
    term: &str,
    span: &TextSpan,
) -> Result<bool, RecognitionError> {
    let japanese = locale.primary().eq_ignore_ascii_case("ja");
    let has_japanese = has_japanese_script(term);
    let identifier_boundary = identifier_boundary_profile(term, has_japanese);
    if japanese && has_japanese {
        if !japanese_token_boundaries(input.original, span)? {
            return Ok(false);
        }
        return Ok(
            identifier_boundary.map_or(true, |profile| profile.matches(input.original, span))
        );
    }
    if japanese {
        if let Some(profile) = identifier_boundary {
            return Ok(profile.matches(input.original, span));
        }
    }
    Ok(generic_boundary(input.original, span))
}

fn overlapping_match_starts(haystack: &str, needle: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut offset = 0;
    while offset <= haystack.len() {
        let Some(found) = haystack[offset..].find(needle) else {
            break;
        };
        let start = offset + found;
        starts.push(start);
        let next = haystack[start..]
            .chars()
            .next()
            .map_or(haystack.len() + 1, char::len_utf8);
        offset = start + next;
    }
    starts
}

fn generic_boundary(text: &str, span: &TextSpan) -> bool {
    let before = text[..span.start].chars().next_back();
    let after = text[span.end..].chars().next();
    !before.is_some_and(is_word) && !after.is_some_and(is_word)
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

struct IdentifierBoundaryProfile {
    start: Option<IdentifierEndpoint>,
    end: Option<IdentifierEndpoint>,
}
impl IdentifierBoundaryProfile {
    fn matches(&self, text: &str, span: &TextSpan) -> bool {
        self.start.map_or(true, |endpoint| {
            !text[..span.start]
                .graphemes(true)
                .next_back()
                .is_some_and(|grapheme| endpoint.continues_grapheme(grapheme))
        }) && self.end.map_or(true, |endpoint| {
            !text[span.end..]
                .graphemes(true)
                .next()
                .is_some_and(|grapheme| endpoint.continues_grapheme(grapheme))
        })
    }
}

#[derive(Clone, Copy, Default)]
struct IdentifierScripts {
    latin: bool,
    cyrillic: bool,
    greek: bool,
}
impl IdentifierScripts {
    fn all() -> Self {
        Self {
            latin: true,
            cyrillic: true,
            greek: true,
        }
    }

    fn is_empty(self) -> bool {
        !self.latin && !self.cyrillic && !self.greek
    }

    fn for_char(ch: char) -> Self {
        let swe = ScriptWithExtensions::new();
        Self {
            latin: swe.has_script(ch, Script::Latin),
            cyrillic: swe.has_script(ch, Script::Cyrillic),
            greek: swe.has_script(ch, Script::Greek),
        }
    }

    fn continues(self, ch: char) -> bool {
        let scripts = Self::for_char(ch);
        (self.latin && scripts.latin)
            || (self.cyrillic && scripts.cyrillic)
            || (self.greek && scripts.greek)
    }
}

#[derive(Clone, Copy)]
struct IdentifierEndpoint {
    scripts: IdentifierScripts,
}
impl IdentifierEndpoint {
    fn continues_grapheme(self, grapheme: &str) -> bool {
        grapheme
            .chars()
            .any(|ch| is_number_or_underscore(ch) || self.scripts.continues(ch))
    }
}

fn identifier_boundary_profile(
    text: &str,
    has_japanese: bool,
) -> Option<IdentifierBoundaryProfile> {
    if !has_japanese && !text.chars().all(is_identifier_component) {
        return None;
    }
    let text_scripts = text
        .chars()
        .fold(IdentifierScripts::default(), |mut all, ch| {
            let scripts = IdentifierScripts::for_char(ch);
            all.latin |= scripts.latin;
            all.cyrillic |= scripts.cyrillic;
            all.greek |= scripts.greek;
            all
        });
    Some(IdentifierBoundaryProfile {
        start: identifier_endpoint(text, true, text_scripts),
        end: identifier_endpoint(text, false, text_scripts),
    })
}

fn identifier_endpoint(
    text: &str,
    from_start: bool,
    text_scripts: IdentifierScripts,
) -> Option<IdentifierEndpoint> {
    let chars: Vec<_> = if from_start {
        text.chars().collect()
    } else {
        text.chars().rev().collect()
    };
    let endpoint = *chars.first()?;
    if !is_identifier_component(endpoint) {
        return None;
    }
    let scripts = if is_mark(endpoint) {
        chars
            .iter()
            .copied()
            .skip(1)
            .find_map(|ch| {
                let scripts = IdentifierScripts::for_char(ch);
                (!scripts.is_empty()).then_some(scripts)
            })
            .unwrap_or(text_scripts)
    } else {
        let endpoint_scripts = IdentifierScripts::for_char(endpoint);
        if endpoint_scripts.is_empty() {
            // A standalone numeric/underscore identifier has no script of its own. It treats all
            // supported identifier scripts as continuations, while Japanese remains a delimiter.
            if text_scripts.is_empty() {
                IdentifierScripts::all()
            } else {
                text_scripts
            }
        } else {
            endpoint_scripts
        }
    };
    Some(IdentifierEndpoint { scripts })
}

fn has_japanese_script(text: &str) -> bool {
    let swe = ScriptWithExtensions::new();
    text.chars().any(|c| {
        swe.has_script(c, Script::Han)
            || swe.has_script(c, Script::Hiragana)
            || swe.has_script(c, Script::Katakana)
    })
}
fn is_identifier_component(ch: char) -> bool {
    is_number_or_underscore(ch) || is_mark(ch) || !IdentifierScripts::for_char(ch).is_empty()
}

fn is_number_or_underscore(ch: char) -> bool {
    ch.is_numeric() || ch == '_'
}

fn is_mark(ch: char) -> bool {
    let general_category = CodePointMapData::<GeneralCategory>::new();
    GeneralCategoryGroup::Mark.contains(general_category.get(ch))
}

struct JapaneseTokenizer {
    segmenter: Segmenter,
}
static JA_TOKENIZER: OnceLock<Result<Arc<JapaneseTokenizer>, RecognitionError>> = OnceLock::new();
fn japanese_tokenizer() -> Result<Arc<JapaneseTokenizer>, RecognitionError> {
    JA_TOKENIZER
        .get_or_init(|| {
            load_dictionary("embedded://unidic")
                .map(|dictionary| {
                    Arc::new(JapaneseTokenizer {
                        segmenter: Segmenter::new(Mode::Normal, dictionary, None),
                    })
                })
                .map_err(|error| RecognitionError::JapaneseTokenizerUnavailable(error.to_string()))
        })
        .clone()
}
fn japanese_token_boundaries(text: &str, span: &TextSpan) -> Result<bool, RecognitionError> {
    let tokenizer = japanese_tokenizer()?;
    let tokens = tokenizer
        .segmenter
        .segment(Cow::Borrowed(text))
        .map_err(|error| RecognitionError::JapaneseTokenization(error.to_string()))?;
    let token_spans = validate_japanese_token_spans(
        text,
        tokens
            .iter()
            .map(|token| (token.byte_start, token.byte_end, token.surface.as_ref())),
    )?;
    Ok(token_spans.iter().any(|token| token.start == span.start)
        && token_spans.iter().any(|token| token.end == span.end))
}

pub(super) fn validate_japanese_token_spans<'a>(
    text: &str,
    tokens: impl IntoIterator<Item = (usize, usize, &'a str)>,
) -> Result<Vec<TextSpan>, RecognitionError> {
    let mut spans = Vec::new();
    let mut previous_end = 0;
    for (start, end, surface) in tokens {
        if start >= end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
            || start < previous_end
            || &text[start..end] != surface
        {
            return Err(RecognitionError::JapaneseTokenization(
                "token offsets or surface are inconsistent with the source text".to_owned(),
            ));
        }
        previous_end = end;
        spans.push(TextSpan { start, end });
    }
    Ok(spans)
}

struct Atom {
    comparison_start: usize,
    comparison_end: usize,
    original: TextSpan,
}
struct ComparisonText<'a> {
    original: &'a str,
    comparison: String,
    atoms: Vec<Atom>,
}
impl<'a> ComparisonText<'a> {
    fn new(original: &'a str, case_sensitive: bool) -> Result<Self, RecognitionError> {
        let transform = |text: &str| {
            let nfc = ComposingNormalizer::new_nfc().normalize(text).to_string();
            if case_sensitive {
                nfc
            } else {
                CaseMapper::new().fold_string(&nfc).into_owned()
            }
        };
        let whole = transform(original);
        let mut comparison = String::new();
        let mut atoms = Vec::new();
        for (start, grapheme) in original.grapheme_indices(true) {
            let comparison_start = comparison.len();
            comparison.push_str(&transform(grapheme));
            atoms.push(Atom {
                comparison_start,
                comparison_end: comparison.len(),
                original: TextSpan {
                    start,
                    end: start + grapheme.len(),
                },
            });
        }
        if comparison != whole {
            return Err(RecognitionError::InvalidProjection);
        }
        Ok(Self {
            original,
            comparison,
            atoms,
        })
    }
    fn original_span(&self, start: usize, end: usize) -> Option<TextSpan> {
        let first = self
            .atoms
            .iter()
            .find(|atom| atom.comparison_start == start)?;
        let last = self.atoms.iter().find(|atom| atom.comparison_end == end)?;
        (first.comparison_start <= last.comparison_end).then_some(TextSpan {
            start: first.original.start,
            end: last.original.end,
        })
    }
}

fn source_hit_order(a: &SourceTermHit, b: &SourceTermHit) -> Ordering {
    a.span
        .start
        .cmp(&b.span.start)
        .then_with(|| (b.span.end - b.span.start).cmp(&(a.span.end - a.span.start)))
        .then_with(|| a.entry_id.cmp(&b.entry_id))
        .then_with(|| source_form_order(a.form).cmp(&source_form_order(b.form)))
}
fn target_hit_order(a: &TargetTermHit, b: &TargetTermHit) -> Ordering {
    a.span
        .start
        .cmp(&b.span.start)
        .then_with(|| (b.span.end - b.span.start).cmp(&(a.span.end - a.span.start)))
        .then_with(|| a.entry_id.cmp(&b.entry_id))
        .then_with(|| target_form_order(a.form).cmp(&target_form_order(b.form)))
}
fn source_form_order(form: SourceForm) -> (u8, usize) {
    match form {
        SourceForm::Canonical => (0, 0),
        SourceForm::Synonym { index } => (1, index),
    }
}
fn target_form_order(form: TargetForm) -> (u8, usize) {
    match form {
        TargetForm::Preferred => (0, 0),
        TargetForm::AdmittedSynonym { index } => (1, index),
        TargetForm::Forbidden { index } => (2, index),
    }
}
