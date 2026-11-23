//! Segmentation as a product feature: a project's own rules, a preview of
//! what they do, and the one import path that applies them.
//!
//! # Why this module exists
//!
//! `core::segmentation` is a competent sentence engine with a bilingual oracle
//! corpus behind it, and until this module existed **nothing called it**.
//! `Segmenter::new` appeared in its own unit tests and nowhere else. Two things
//! a translator could not do followed from that:
//!
//! * add an abbreviation exception — `default_abbreviations()` is a hard-coded
//!   list that no model, setting or adapter could reach;
//! * see what a segmentation rule would do before it rewrote a file.
//!
//! [`crate::models::SegmentationSettings`] fixes the first (it is JSON inside
//! `projects.settings`, so no DDL), [`preview`] fixes the second, and
//! [`parse_and_segment`] is the single import entry that all three adapters
//! call.
//!
//! # What this module refuses to do
//!
//! **It does not guess which formats to segment.** That decision is
//! [`crate::parser::segmentation_policy`], an exhaustive dispatch with a
//! written reason per format, and today exactly one format is eligible:
//! `Txt`. Every other format either names its units (a PO msgid, an XLIFF
//! trans-unit id, an Android resource name) or reconstructs its file from
//! them (an SRT timecode, a Markdown addressed replacement), and re-splitting
//! destroys that.
//!
//! **It does not lose bytes.** Splitting goes through
//! [`crate::core::segmentation::Segmenter::segment_spans`], so the whitespace
//! *between* two sentences is carried into the parts' write-back properties
//! rather than trimmed away, and [`conserved`] re-checks the whole file
//! afterwards. A file that cannot be split losslessly is not split.
//!
//! # The reconciliation interaction
//!
//! `services::reconcile` matches an updated source against stored segments by
//! identity, and it re-parses through [`crate::parser::parse_file_by_format`]
//! — the *unsegmented* dispatch. Turning segmentation on therefore changes how
//! many units an eligible file yields at import but **not** at reconciliation,
//! and for a format whose external id is not stable (which `Txt` is not,
//! deliberately: `reconcile::external_id_is_stable(Txt) == false`) that
//! mismatch would reconcile sentences against lines.
//!
//! That is why [`crate::models::SegmentationSettings::enabled`] defaults to
//! `false` and why import records [`SEGMENTED_PROFILE_KEY`] on a file it
//! segmented: a project that has never asked for segmentation is byte-for-byte
//! what it was, and a project that has asked carries an explicit marker for
//! the slice that teaches reconciliation the same policy. See the packet
//! report for L09-02.
//!
//! # SRX: refused, not half-implemented
//!
//! There is no `parser/srx.rs` and this module does not read
//! `tests/acceptance/competitive/segmentation/external/loomchild-simple.srx`.
//! That is a decision, recorded here so nobody has to rediscover it.
//!
//! A partial SRX is **worse than none**: a translator who imports their
//! client's `.srx` believes their client's rules were applied, and an
//! implementation that silently ignores the rules it cannot express has told
//! them so falsely. The fixture makes that trap concrete — its documented
//! oracle is `Mr. Smith arrived.` / `He left.`, and this engine already
//! produces exactly that, because `Mr` happens to be in
//! [`default_abbreviations`]. Agreement by coincidence would read as a working
//! SRX importer.
//!
//! SRX's model is an **ordered list of `(beforebreak, afterbreak, break
//! yes/no)` regex rules evaluated at every position, first match wins**,
//! cascaded across the language rules a `<maprules>` pattern selects. This
//! engine is a character scanner with a fixed terminal set, a closer set and a
//! whole-word abbreviation list. Three constructs in the fixture's own
//! `Default` language rule defeat it, and each needs a different engine, not a
//! different configuration:
//!
//! 1. **`<rule break="yes"><beforebreak>[\.\?!]+</beforebreak>
//!    <afterbreak>\s+\p{Lu}</afterbreak></rule>` — an `afterbreak` predicate on
//!    a *breaking* rule.** The engine's break condition is "terminal, then
//!    whitespace or end of text"; it has no way to require an uppercase letter
//!    after the space. `He left. and then he returned.` must stay one segment
//!    under this rule and becomes two here.
//! 2. **`<rule break="yes"><afterbreak>\n</afterbreak></rule>` — a break with
//!    no `beforebreak` at all.** SRX breaks at every newline; the engine
//!    breaks only on a *blank* line (`paragraph_separator`). `line one\nline
//!    two` is two segments under this rule and one here.
//! 3. **`<rule break="no"><beforebreak>\bp\.</beforebreak></rule>` — a
//!    no-break rule as an arbitrary anchored regex.** The abbreviation list is
//!    one special case of this shape (`\b<word>\.`) and cannot express the
//!    general one.
//!
//! `<header segmentsubflows="yes">` is a fourth: there is no subflow or
//! inline-code model anywhere in the parser layer to apply rules inside.
//!
//! Expressing any of these means replacing the boundary algorithm, which this
//! packet's own scope forbids ("do not change existing boundary behaviour")
//! and which would put the bilingual oracle corpus at risk. So item 4 stops
//! here. `srx_rule_constructs_this_engine_cannot_express` in the tests reads
//! the fixture and pins both the constructs and the divergence, so the day
//! someone builds the rule engine they inherit the evidence rather than the
//! conclusion.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::segmentation::{default_abbreviations, SegmentSpan, SegmentationConfig, Segmenter};
use crate::db::{Database, DbError, ProjectRepository};
use crate::models::{FileFormat, SegmentationSettings};
use crate::parser::{
    parse_file_by_format, segmentation_policy, ParsedFile, ParsedSegment, ParserError,
};

/// File-level property recording that this file's units were produced by the
/// sentence engine rather than by its parser alone.
///
/// Written only when a split actually happened. Read by nothing yet — it
/// exists so the reconciliation slice can tell a segmented file from a
/// parser-unit one without re-deriving the decision.
pub const SEGMENTED_PROFILE_KEY: &str = "housecat:segmentation-profile";
/// The only profile this module writes.
pub const SENTENCE_PROFILE_V1: &str = "sentence_v1";

/// Segment-level property: this unit's position among the parts one parser
/// unit was split into.
pub const SEGMENT_ORDINAL_KEY: &str = "housecat:segment-ordinal";
/// Segment-level property: how many parts that parser unit became.
pub const SEGMENT_COUNT_KEY: &str = "housecat:segment-count";

// ============================================================
// Errors
// ============================================================

/// Why a segmentation could not be produced. Every arm is a refusal, never a
/// degraded result: a preview that silently differs from the import, or an
/// import that silently drops text, is the failure this module exists to
/// prevent.
#[derive(Debug, thiserror::Error)]
pub enum SegmentationError {
    #[error(transparent)]
    Database(#[from] DbError),

    #[error("parsing the file failed: {0}")]
    Parse(#[from] ParserError),

    #[error("Project {0} not found")]
    ProjectNotFound(Uuid),

    /// The engine's output could not be located back inside its input, so a
    /// split would not be reversible. Nothing is segmented.
    #[error(
        "segmentation was refused: the boundaries could not be mapped back onto the source \
         without losing text"
    )]
    NotConserved,
}

impl SegmentationError {
    /// A stable machine code, so the three adapters report the same thing.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Database(_) => "database",
            Self::Parse(_) => "parse_failed",
            Self::ProjectNotFound(_) => "project_not_found",
            Self::NotConserved => "not_conserved",
        }
    }
}

// ============================================================
// Settings -> engine config
// ============================================================

/// Turn a project's persisted settings into an engine configuration.
///
/// **The single place this conversion happens.** `SegmentationSettings` is the
/// persisted subset; this is what makes it an engine.
///
/// Two resolutions worth stating:
///
/// * an unset `language` means the *project's* source language, which is what
///   a translator means by "my source"; an empty project language falls back
///   to the engine's own default so the result is never a blank locale;
/// * abbreviations amend the built-in list by default. Removing a built-in is
///   matched on the exact string, and adding one that is already there is a
///   no-op, so a settings file cannot produce a duplicated alternation.
///
/// `config_for(&SegmentationSettings::default(), "")` is exactly
/// `SegmentationConfig::default()`; that equality is a test.
pub fn config_for(settings: &SegmentationSettings, project_source_lang: &str) -> SegmentationConfig {
    let fallback = SegmentationConfig::default();
    let language = settings
        .language
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let project = project_source_lang.trim();
            (!project.is_empty()).then(|| project.to_string())
        })
        .unwrap_or(fallback.language);

    let mut abbreviations = if settings.replace_default_abbreviations {
        Vec::new()
    } else {
        default_abbreviations()
    };
    abbreviations.retain(|existing| !settings.removed_abbreviations.contains(existing));
    for extra in &settings.extra_abbreviations {
        let extra = extra.trim();
        if !extra.is_empty() && !abbreviations.iter().any(|existing| existing == extra) {
            abbreviations.push(extra.to_string());
        }
    }

    SegmentationConfig {
        language,
        segment_at_sentences: settings.segment_at_sentences,
        abbreviations,
        min_segment_length: settings.min_segment_length,
        max_segment_length: settings.max_segment_length,
    }
}

/// The settings of one project, or the defaults if it has none.
pub fn settings_for_project(
    db: &Database,
    project_id: Uuid,
) -> Result<(SegmentationSettings, String), SegmentationError> {
    let project = ProjectRepository::new(db)
        .get_project(&project_id)?
        .ok_or(SegmentationError::ProjectNotFound(project_id))?;
    Ok((
        project.settings.segmentation.clone(),
        project.source_lang.to_string(),
    ))
}

// ============================================================
// Preview (item 3)
// ============================================================

/// One boundary the rules would produce.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentationBoundary {
    /// Position among the units, from zero.
    pub index: usize,
    /// Inclusive byte offset into the previewed text.
    pub start: usize,
    /// Exclusive byte offset into the previewed text.
    pub end: usize,
    /// The unit's text — exactly `text[start..end]`.
    pub text: String,
}

/// What a project's rules would do to a piece of text, computed without
/// touching the database or any file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentationPreview {
    /// The language the rules resolved to.
    pub language: String,
    /// Whether sentence breaking is on at all.
    pub segment_at_sentences: bool,
    /// How many abbreviation exceptions are in force.
    pub abbreviation_count: usize,
    /// The abbreviations this project added on top of the built-in list.
    pub extra_abbreviations: Vec<String>,
    /// The boundaries, in source order.
    pub boundaries: Vec<SegmentationBoundary>,
}

/// The boundaries a configuration produces for a text. No database, no file,
/// no mutation.
///
/// **This is the same call the import path makes.** `preview` and
/// [`split_unit`] both go through [`Segmenter::segment_spans`] on the same
/// config, so "what the preview showed" and "what the import did" are the same
/// computation rather than two that resemble each other. There is a test that
/// asserts equality, not similarity.
pub fn preview(
    config: &SegmentationConfig,
    text: &str,
) -> Result<SegmentationPreview, SegmentationError> {
    let extra: Vec<String> = {
        let built_in = default_abbreviations();
        config
            .abbreviations
            .iter()
            .filter(|value| !built_in.contains(value))
            .cloned()
            .collect()
    };
    let segmenter = Segmenter::new(config.clone());
    let spans = segmenter
        .segment_spans(text)
        .ok_or(SegmentationError::NotConserved)?;
    Ok(SegmentationPreview {
        language: config.language.clone(),
        segment_at_sentences: config.segment_at_sentences,
        abbreviation_count: config.abbreviations.len(),
        extra_abbreviations: extra,
        boundaries: spans
            .iter()
            .enumerate()
            .map(|(index, span)| SegmentationBoundary {
                index,
                start: span.start,
                end: span.end,
                text: span.slice(text).to_string(),
            })
            .collect(),
    })
}

/// [`preview`] under a project's own rules. Reads the project row; writes
/// nothing.
pub fn preview_for_project(
    db: &Database,
    project_id: Uuid,
    text: &str,
) -> Result<SegmentationPreview, SegmentationError> {
    let (settings, source_lang) = settings_for_project(db, project_id)?;
    preview(&config_for(&settings, &source_lang), text)
}

// ============================================================
// Import (item 2)
// ============================================================

/// What segmentation did — or did not do — to one imported file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentationOutcome {
    /// Whether the engine ran at all.
    pub applied: bool,
    /// Why, in the words of the dispatch table when the answer is the format.
    pub reason: String,
    /// Units the parser produced.
    pub units_before: usize,
    /// Units after segmentation. Equal to `units_before` when nothing ran.
    pub units_after: usize,
}

impl SegmentationOutcome {
    fn skipped(reason: impl Into<String>, units: usize) -> Self {
        Self {
            applied: false,
            reason: reason.into(),
            units_before: units,
            units_after: units,
        }
    }
}

/// Parse a file for import and apply the project's segmentation rules to it.
///
/// **The import entry point for the desktop shell, the CLI and the MCP
/// server.** All three called [`parse_file_by_format`] directly before this
/// existed, which is how the engine ended up with no callers.
///
/// With `settings.enabled == false` — the default, and every project that
/// predates the setting — this is `parse_file_by_format` and nothing else.
pub fn parse_and_segment(
    path: &Path,
    format: FileFormat,
    settings: &SegmentationSettings,
    project_source_lang: &str,
) -> Result<ParsedFile, SegmentationError> {
    let mut parsed = parse_file_by_format(path, format)?;
    segment_parsed_file(&mut parsed, settings, project_source_lang)?;
    Ok(parsed)
}

/// Apply a project's rules to an already-parsed file, in place.
///
/// Returns what it did, so an adapter can report it. Refuses rather than
/// degrades: a file whose split would not conserve its source text is left
/// exactly as the parser produced it and the call is an error.
pub fn segment_parsed_file(
    file: &mut ParsedFile,
    settings: &SegmentationSettings,
    project_source_lang: &str,
) -> Result<SegmentationOutcome, SegmentationError> {
    let before = file.segments.len();
    if !settings.enabled {
        return Ok(SegmentationOutcome::skipped(
            "the project's segmentation settings are disabled",
            before,
        ));
    }
    let policy = segmentation_policy(file.format);
    if !policy.is_engine_eligible() {
        return Ok(SegmentationOutcome::skipped(policy.reason(), before));
    }

    let segmenter = Segmenter::new(config_for(settings, project_source_lang));
    let original = std::mem::take(&mut file.segments);
    let mut produced: Vec<ParsedSegment> = Vec::with_capacity(original.len());
    for unit in &original {
        split_unit(&segmenter, unit, &mut produced)?;
    }
    // The scalar-conservation property, restated for the whole file rather
    // than one string. The engine proves it per unit; this proves it survived
    // the redistribution of write-back properties as well.
    if !conserved(&original, &produced) {
        file.segments = original;
        return Err(SegmentationError::NotConserved);
    }

    let after = produced.len();
    file.segments = produced;
    if after != before {
        file.metadata.properties.insert(
            SEGMENTED_PROFILE_KEY.to_string(),
            SENTENCE_PROFILE_V1.to_string(),
        );
    }
    Ok(SegmentationOutcome {
        applied: true,
        reason: policy.reason().to_string(),
        units_before: before,
        units_after: after,
    })
}

/// Split one parser unit into its sentences, appending the parts.
///
/// Three refusals, in order, each of which appends the unit unchanged:
///
/// 1. **A unit that already carries a target is never split.** It is a
///    bilingual pair, and splitting the source would require splitting a human
///    being's translation, which nothing may do automatically. (No eligible
///    format is bilingual today; the guard is here so that stays true if one
///    becomes eligible.)
/// 2. **A unit the engine returns whole, or drops entirely, is kept whole.**
///    Zero spans means whitespace-only source, and dropping it would lose a
///    unit the file has.
/// 3. **A unit whose spans cannot be derived is an error**, not a lossy split.
fn split_unit(
    segmenter: &Segmenter,
    unit: &ParsedSegment,
    out: &mut Vec<ParsedSegment>,
) -> Result<(), SegmentationError> {
    if unit.target_present || !unit.target.is_empty() {
        out.push(unit.clone());
        return Ok(());
    }
    let spans = segmenter
        .segment_spans(&unit.source)
        .ok_or(SegmentationError::NotConserved)?;
    if spans.len() < 2 {
        out.push(unit.clone());
        return Ok(());
    }

    let count = spans.len();
    for (ordinal, span) in spans.iter().enumerate() {
        out.push(part(unit, &spans, ordinal, span, count));
    }
    Ok(())
}

/// Build one part of a split unit, preserving byte-exact write-back.
///
/// `ScriptParser::render` emits `lead + prefix + text + suffix + eol` per
/// segment and rebuilds the file from that alone. Splitting a line into `n`
/// parts must therefore hand the *same* concatenation back, or a `Txt` export
/// would gain `n` copies of the speaker marker and `n` line terminators. So
/// the line's decorations are distributed rather than copied:
///
/// | Part | `script_lead` | `script_prefix` | `script_suffix` | `script_eol` |
/// |---|---|---|---|---|
/// | first | the line's own | the line's own, plus any leading space the engine trimmed | empty | empty |
/// | middle | none | the whitespace between this sentence and the last | empty | empty |
/// | last | none | that whitespace | the line's own, plus any trailing space trimmed | the line's own |
///
/// A single part is never built this way (`split_unit` returns early), so the
/// unsplit case is untouched.
fn part(
    unit: &ParsedSegment,
    spans: &[SegmentSpan],
    ordinal: usize,
    span: &SegmentSpan,
    count: usize,
) -> ParsedSegment {
    use crate::parser::script::{PROP_EOL, PROP_LEAD, PROP_PREFIX, PROP_SUFFIX};

    let source = &unit.source;
    let first = ordinal == 0;
    let last = ordinal + 1 == count;
    let mut properties: HashMap<String, String> = unit.properties.clone();

    // What sits immediately before this part inside the parser's own text:
    // the line's leading whitespace for the first part, the inter-sentence
    // whitespace for the rest. Both were trimmed by the engine.
    let gap = if first {
        &source[..span.start]
    } else {
        &source[spans[ordinal - 1].end..span.start]
    };

    if first {
        let prefix = properties.get(PROP_PREFIX).cloned().unwrap_or_default();
        properties.insert(PROP_PREFIX.to_string(), format!("{prefix}{gap}"));
    } else {
        properties.remove(PROP_LEAD);
        properties.insert(PROP_PREFIX.to_string(), gap.to_string());
    }

    if last {
        let suffix = properties.get(PROP_SUFFIX).cloned().unwrap_or_default();
        let trailing = &source[span.end..];
        properties.insert(PROP_SUFFIX.to_string(), format!("{trailing}{suffix}"));
    } else {
        // Present and empty, not absent: `render` substitutes the file's
        // default terminator for an absent `script_eol`.
        properties.insert(PROP_SUFFIX.to_string(), String::new());
        properties.insert(PROP_EOL.to_string(), String::new());
    }

    properties.insert(SEGMENT_ORDINAL_KEY.to_string(), ordinal.to_string());
    properties.insert(SEGMENT_COUNT_KEY.to_string(), count.to_string());

    ParsedSegment {
        // No part *is* the named unit, so none inherits its name. An id
        // repeated across parts would name nothing anyway — `reconcile`
        // discards ids that are not unique — and a silently duplicated id is
        // worse than an honest absence.
        id: None,
        source: span.slice(source).to_string(),
        target: String::new(),
        target_present: false,
        state: unit.state.clone(),
        // A note was written about the line. It belongs to the line's first
        // part, not to a copy on every sentence.
        notes: if first { unit.notes.clone() } else { Vec::new() },
        context: unit.context.clone(),
        // A length cap described the whole unit and cannot be apportioned.
        max_length: None,
        // Every sentence of a line is spoken by whoever spoke the line.
        speaker: unit.speaker.clone(),
        properties,
    }
}

/// Did the split keep every non-whitespace scalar, in order?
///
/// The engine's own property, asserted across the whole file after the parts
/// have had their write-back properties redistributed — which is where a
/// plausible-looking implementation would lose a space or duplicate a marker.
fn conserved(before: &[ParsedSegment], after: &[ParsedSegment]) -> bool {
    fn material(units: &[ParsedSegment]) -> String {
        units
            .iter()
            .flat_map(|unit| unit.source.chars())
            .filter(|character| !character.is_whitespace())
            .collect()
    }
    material(before) == material(after)
}

#[cfg(test)]
#[path = "segmentation_tests.rs"]
mod tests;
