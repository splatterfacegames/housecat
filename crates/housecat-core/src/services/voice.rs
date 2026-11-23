//! Phase boundaries, phase materialization and speaker resolution.
//!
//! # The non-negotiable constraint
//!
//! **A phase boundary is never inferred.** [`mark_phase_boundary`] is the only
//! function in the entire codebase that writes `character_phase_boundaries`, it
//! requires an explicit `phase_id` *and* an explicit anchor segment, and nothing
//! anywhere derives a boundary from segment text. There is no heuristic, no
//! keyword list, no "looks like a scene break" detector, and none may be added:
//! the test `no_heuristic_phase_detection` runs a script saturated with loud
//! phase-shift cues through every entry point in this module and asserts that
//! zero boundary rows result.
//!
//! Voice drift is the failure this whole feature exists to prevent, and a
//! wrongly-guessed boundary would silently reintroduce it — with the added
//! insult of looking authoritative. The cost of being wrong here is paid by the
//! translator, in prose, months later. So the machine does not get a vote.
//!
//! # What this module does
//!
//! - [`mark_phase_boundary`] / [`clear_phase_boundary`] / [`list_phase_boundaries`]
//!   — the audited CRUD over the one authoritative record.
//! - [`rematerialize_phases`] / [`rematerialize_file`] — project a file's
//!   boundaries onto `segments.phase_id`.
//! - [`decide_phases`] — the pure decision function the materializer is built
//!   on. It takes boundaries and segments and returns assignments; it touches no
//!   database, so the rule can be read and tested in isolation.
//! - [`resolve_speakers`] — stamp `speaker_id` from `speaker_raw` through the
//!   alias table. Never creates a character.
//! - [`scope_for_segment`] — the bridge from a segment's speaker/phase ids to
//!   the [`VoiceScope`] that [`VoiceScope::compare`] consumes.
//! - [`few_shot_examples`] — voice-scoped example retrieval that never falls
//!   back to unscoped translation units.
//!
//! # Re-anchoring (risk 8 of the milestone plan)
//!
//! `from_idx` is an ordinal, so a line inserted upstream would silently move a
//! phase transition to the wrong place. Every boundary therefore also stores
//! `from_segment_id`, and the materializer *prefers the anchor*: the effective
//! index is the anchor segment's current ordinal, not the recorded one. When the
//! anchor can no longer be found the boundary is reported as
//! [`AnchorStatus::NeedsReanchor`] and is **excluded from materialization**
//! until a human re-marks it. A boundary is never silently shifted and never
//! silently applied at a stale ordinal.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::fuzzy::{FuzzyConfig, FuzzyMatcher};
use crate::db::{
    CharacterRepository, Database, DbError, ProjectRepository, SegmentRepository, TmRepository,
    VoiceRepository,
};
use crate::models::{
    AttributionSource, DecidedBy, PhaseBoundary, PhaseSource, Project, Segment, TranslationUnit,
    UnattributedSpeaker, VoiceScope,
};

/// How many translation units a single few-shot retrieval will scan.
///
/// Mirrors the ceiling the fuzzy path already uses; few-shot retrieval is not a
/// hot path, and scanning fewer would silently drop legitimate examples.
const FEW_SHOT_SCAN_LIMIT: usize = 100_000;

// ============================================================
// Errors
// ============================================================

/// Errors from the voice service.
#[derive(Debug, thiserror::Error)]
pub enum VoiceError {
    /// A repository call failed.
    #[error(transparent)]
    Database(#[from] DbError),

    /// The anchor segment does not exist.
    #[error("Anchor segment {0} not found")]
    AnchorSegmentNotFound(Uuid),

    /// The anchor segment exists but belongs to a different file or project.
    ///
    /// Marking a boundary in file A anchored to a segment of file B would place
    /// the transition at an ordinal that means nothing in A, so it is rejected
    /// rather than reinterpreted.
    #[error("Anchor segment {segment_id} is not in file {file_id} of project {project_id}")]
    AnchorOutsideFile {
        /// The anchor that was supplied.
        segment_id: Uuid,
        /// The file the boundary was to be marked in.
        file_id: Uuid,
        /// The project the boundary was to be marked in.
        project_id: Uuid,
    },

    /// No such character.
    #[error("Character {0} not found")]
    CharacterNotFound(Uuid),

    /// No such phase.
    #[error("Phase {0} not found")]
    PhaseNotFound(Uuid),

    /// The phase exists but belongs to another character.
    #[error("Phase {phase_id} belongs to character {phase_character_id}, not {character_id}")]
    PhaseCharacterMismatch {
        /// The phase that was supplied.
        phase_id: Uuid,
        /// The character that actually owns it.
        phase_character_id: Uuid,
        /// The character the boundary was to be marked for.
        character_id: Uuid,
    },

    /// No such boundary.
    #[error("Phase boundary {0} not found")]
    BoundaryNotFound(Uuid),
}

// ============================================================
// Request / result types
// ============================================================

/// A request to mark a phase boundary.
///
/// Every field that makes the boundary meaningful is mandatory. There is no
/// constructor, no builder and no default that would let a caller ask for "a
/// boundary somewhere around here" — the phase and the anchor segment are always
/// supplied by whoever is accountable for the decision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkPhaseBoundary {
    /// Project the boundary belongs to.
    pub project_id: Uuid,
    /// Character whose phase changes.
    pub character_id: Uuid,
    /// Phase that takes effect. Explicit, always.
    pub phase_id: Uuid,
    /// File the boundary applies within.
    pub file_id: Uuid,
    /// The segment the transition starts at. Explicit, always.
    pub from_segment_id: Uuid,
    /// Why — the audit trail. Agents are expected to fill this in.
    #[serde(default)]
    pub note: Option<String>,
    /// Whether a human or an agent decided this.
    #[serde(default)]
    pub decided_by: DecidedBy,
}

/// Whether a boundary's anchor segment can still be found, and therefore
/// whether the boundary can be materialized at all.
///
/// This is computed, not stored: the schema carries no "needs re-anchoring"
/// column, and adding one would mean the flag could go stale. Deriving it from
/// the anchor on every read cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum AnchorStatus {
    /// The anchor segment was found. `effective_idx` is its *current* ordinal,
    /// which is what the materializer uses.
    Anchored {
        /// The ordinal actually used.
        effective_idx: u32,
        /// True when the anchor has moved since the boundary was marked. The
        /// boundary follows the anchor; the recorded `from_idx` is stale.
        drifted: bool,
    },
    /// No anchor was ever recorded (a boundary written by an older build, or
    /// directly through the repository). There is nothing to re-anchor from, so
    /// the recorded ordinal is taken at face value — but it cannot be verified.
    Unanchored {
        /// The recorded ordinal, used as-is.
        effective_idx: u32,
    },
    /// An anchor *was* recorded and the segment is gone. The boundary is
    /// **excluded from materialization** until a human re-marks it: applying it
    /// at a stale ordinal would silently move a phase transition, which is worse
    /// than not applying it at all.
    NeedsReanchor,
}

impl AnchorStatus {
    /// The ordinal the materializer should use, or `None` when the boundary must
    /// be skipped.
    pub fn effective_idx(&self) -> Option<u32> {
        match self {
            Self::Anchored { effective_idx, .. } | Self::Unanchored { effective_idx } => {
                Some(*effective_idx)
            }
            Self::NeedsReanchor => None,
        }
    }

    /// True when a human must confirm before this boundary takes effect again.
    pub fn needs_reanchor(&self) -> bool {
        matches!(self, Self::NeedsReanchor)
    }
}

/// A boundary together with the health of its anchor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundaryStatus {
    /// The stored boundary.
    pub boundary: PhaseBoundary,
    /// Whether it can currently be materialized, and at which ordinal.
    pub anchor: AnchorStatus,
}

/// The outcome of marking a boundary — the blast radius, reported in full.
///
/// An agent that marks a boundary must be able to say exactly what it changed,
/// and a human must be able to undo it. Hence the explicit range and both
/// counts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundaryResult {
    /// The boundary row's id. Stable across re-marking the same point.
    pub boundary_id: Uuid,
    /// First segment ordinal this boundary governs (inclusive).
    pub from_idx: u32,
    /// Last segment ordinal this boundary governs (inclusive): one before the
    /// next boundary for the same character in this file, or the file's last
    /// ordinal.
    pub to_idx: u32,
    /// Segments whose stored phase this call actually changed, within
    /// `[from_idx, to_idx]`. Zero when the boundary was already in force —
    /// which is what makes re-marking observably idempotent.
    pub segments_restamped: usize,
    /// Segments of this character governed by this boundary, changed or not.
    pub segments_in_range: usize,
    /// Segments changed anywhere in the file by the re-materialization this call
    /// triggered. Never smaller than `segments_restamped`: adding a boundary can
    /// also shorten the reach of the boundary before it.
    pub segments_changed_in_file: usize,
    /// The health of the boundary's anchor, immediately after marking. Always
    /// `Anchored` here, since the anchor was just resolved; carried so callers
    /// have one shape to render.
    pub anchor: AnchorStatus,
}

/// The outcome of clearing a boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearBoundaryResult {
    /// The boundary that was targeted.
    pub boundary_id: Uuid,
    /// False when there was no such boundary; nothing was changed.
    pub existed: bool,
    /// Segments whose phase changed as a result of the re-materialization.
    pub segments_restamped: usize,
}

/// The outcome of a re-materialization pass.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaterializeResult {
    /// Files visited.
    pub files: usize,
    /// Segments examined.
    pub segments_examined: usize,
    /// Segments whose `(phase_id, phase_source)` changed.
    pub segments_restamped: usize,
    /// Segments left alone because a human had set their phase by hand.
    pub manual_preserved: usize,
    /// Boundaries skipped because their anchor could not be found. These need a
    /// human to re-mark them; until then they have no effect.
    pub boundaries_needing_reanchor: Vec<Uuid>,
}

impl MaterializeResult {
    fn absorb(&mut self, other: MaterializeResult) {
        self.files += other.files;
        self.segments_examined += other.segments_examined;
        self.segments_restamped += other.segments_restamped;
        self.manual_preserved += other.manual_preserved;
        self.boundaries_needing_reanchor
            .extend(other.boundaries_needing_reanchor);
    }
}

/// The outcome of an alias-resolution pass.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResolveSpeakersResult {
    /// Segments that carried a raw tag and now carry a `speaker_id`.
    pub segments_resolved: usize,
    /// Distinct raw tags that resolved.
    pub tags_resolved: usize,
    /// Tags still unresolved, with occurrence counts — the work queue. A tag
    /// nothing matches becomes an item here, never a new character.
    pub unresolved: Vec<UnattributedSpeaker>,
}

// ============================================================
// The pure materializer
// ============================================================

/// A boundary reduced to what the decision needs. Constructed by the
/// materializer from a stored [`PhaseBoundary`] whose anchor resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializerBoundary {
    /// Boundary this came from, so a decision can be traced back.
    pub boundary_id: Uuid,
    /// Character the boundary applies to.
    pub character_id: Uuid,
    /// Phase that takes effect.
    pub phase_id: Uuid,
    /// Effective ordinal — the anchor's *current* index where one resolved.
    pub from_idx: u32,
}

/// A segment reduced to what the decision needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializerSegment {
    /// Segment id.
    pub segment_id: Uuid,
    /// Ordinal within the file.
    pub idx: u32,
    /// Attributed character, if any.
    pub speaker_id: Option<Uuid>,
    /// Phase currently stored on the segment.
    pub current_phase_id: Option<Uuid>,
    /// Provenance currently stored on the segment.
    pub current_source: Option<PhaseSource>,
}

impl MaterializerSegment {
    /// Project a stored [`Segment`] onto the decision's input shape.
    pub fn from_segment(segment: &Segment) -> Self {
        Self {
            segment_id: segment.id,
            idx: segment.index,
            speaker_id: segment.speaker_id,
            current_phase_id: segment.phase_id,
            current_source: segment.phase_source,
        }
    }
}

/// What a segment's phase should be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseDecision {
    /// Segment the decision is about.
    pub segment_id: Uuid,
    /// Its ordinal, carried so a caller can report ranges without a second pass.
    pub idx: u32,
    /// The character the segment is attributed to, if any.
    pub character_id: Option<Uuid>,
    /// The phase it should carry.
    pub phase_id: Option<Uuid>,
    /// How that phase was arrived at, so the UI can tell an explicitly-marked
    /// phase from a configured default.
    pub source: Option<PhaseSource>,
    /// The boundary responsible, when [`PhaseDecision::source`] is
    /// [`PhaseSource::Boundary`].
    pub boundary_id: Option<Uuid>,
    /// Whether this differs from what the segment currently stores.
    pub changed: bool,
}

/// Decide the phase of every segment. **Pure**: no database, no clock, no I/O.
///
/// For each segment attributed to character *C*, the phase is:
///
/// 1. the phase of the highest-`from_idx` boundary for *C* with
///    `from_idx <= segment.idx` — [`PhaseSource::Boundary`];
/// 2. else the resolved default phase for *C* in `default_phases` (the caller
///    resolves `project_characters.default_phase_id` before
///    `characters.default_phase_id`) — [`PhaseSource::Default`];
/// 3. else no phase at all.
///
/// Two deliberate refusals:
///
/// - A segment with no speaker gets no phase. A phase without a character is
///   meaningless, and inventing one would make an unattributed line eligible for
///   voice-scoped matching.
/// - A segment whose stored `phase_source` is [`PhaseSource::Manual`] is left
///   exactly as it is and reported as unchanged. A human set that by hand; a
///   bulk restamp must not quietly overrule them.
///
/// Boundaries need not be sorted. Where two boundaries for one character share
/// an effective index — possible once anchors have drifted — the one with the
/// greater `boundary_id` wins, so the result is deterministic rather than
/// dependent on row order.
pub fn decide_phases(
    boundaries: &[MaterializerBoundary],
    segments: &[MaterializerSegment],
    default_phases: &HashMap<Uuid, Uuid>,
) -> Vec<PhaseDecision> {
    let mut by_character: HashMap<Uuid, Vec<&MaterializerBoundary>> = HashMap::new();
    for boundary in boundaries {
        by_character
            .entry(boundary.character_id)
            .or_default()
            .push(boundary);
    }
    for list in by_character.values_mut() {
        list.sort_by(|a, b| {
            a.from_idx
                .cmp(&b.from_idx)
                .then_with(|| a.boundary_id.cmp(&b.boundary_id))
        });
    }

    segments
        .iter()
        .map(|segment| {
            // A hand-set phase is a human decision and outranks everything here.
            if segment.current_source == Some(PhaseSource::Manual) {
                return PhaseDecision {
                    segment_id: segment.segment_id,
                    idx: segment.idx,
                    character_id: segment.speaker_id,
                    phase_id: segment.current_phase_id,
                    source: segment.current_source,
                    boundary_id: None,
                    changed: false,
                };
            }

            let (phase_id, source, boundary_id) = match segment.speaker_id {
                // No speaker, no voice, no phase.
                None => (None, None, None),
                Some(character_id) => {
                    let covering = by_character
                        .get(&character_id)
                        .and_then(|list| list.iter().rev().find(|b| b.from_idx <= segment.idx));

                    match covering {
                        Some(boundary) => (
                            Some(boundary.phase_id),
                            Some(PhaseSource::Boundary),
                            Some(boundary.boundary_id),
                        ),
                        None => match default_phases.get(&character_id) {
                            Some(phase_id) => (Some(*phase_id), Some(PhaseSource::Default), None),
                            None => (None, None, None),
                        },
                    }
                }
            };

            let changed =
                phase_id != segment.current_phase_id || source != segment.current_source;

            PhaseDecision {
                segment_id: segment.segment_id,
                idx: segment.idx,
                character_id: segment.speaker_id,
                phase_id,
                source,
                boundary_id,
                changed,
            }
        })
        .collect()
}

// ============================================================
// Boundary marking
// ============================================================

/// Mark a phase boundary and re-materialize the affected file.
///
/// **This is the only function in the codebase that writes
/// `character_phase_boundaries.`** It requires an explicit phase and an explicit
/// anchor segment; there is no overload, no inference and no text inspection
/// anywhere on this path.
///
/// The anchor is resolved to its current ordinal, the boundary is upserted on
/// `(file_id, character_id, from_idx)`, and the file's phases are re-projected
/// from scratch. Re-marking the same point with the same phase is a no-op that
/// keeps the original row id, its `created_at`, and every segment exactly as it
/// was — [`BoundaryResult::segments_restamped`] comes back `0`.
///
/// The returned [`BoundaryResult`] states the exact ordinal range affected, so
/// the caller — human or agent — can report and reverse it.
pub fn mark_phase_boundary(
    db: &Database,
    request: &MarkPhaseBoundary,
) -> Result<BoundaryResult, VoiceError> {
    let segment_repo = SegmentRepository::new(db);
    let character_repo = CharacterRepository::new(db);
    let voice_repo = VoiceRepository::new(db);

    // --- Validate the anchor. The ordinal is derived from it, never supplied.
    let anchor = segment_repo
        .get_segment(&request.from_segment_id)?
        .ok_or(VoiceError::AnchorSegmentNotFound(request.from_segment_id))?;

    if anchor.file_id != request.file_id || anchor.project_id != request.project_id {
        return Err(VoiceError::AnchorOutsideFile {
            segment_id: request.from_segment_id,
            file_id: request.file_id,
            project_id: request.project_id,
        });
    }

    // --- Validate the character and the phase, and that they belong together.
    if character_repo.get_character(&request.character_id)?.is_none() {
        return Err(VoiceError::CharacterNotFound(request.character_id));
    }
    let phase = character_repo
        .get_phase(&request.phase_id)?
        .ok_or(VoiceError::PhaseNotFound(request.phase_id))?;
    if phase.character_id != request.character_id {
        return Err(VoiceError::PhaseCharacterMismatch {
            phase_id: request.phase_id,
            phase_character_id: phase.character_id,
            character_id: request.character_id,
        });
    }

    let from_idx = anchor.index;

    // Re-marking a point is a correction, not a new decision: keep the existing
    // row's identity and creation time so an audit trail stays intact and the
    // operation is observably idempotent.
    let existing = voice_repo
        .list_boundaries_for_character(&request.file_id, &request.character_id)?
        .into_iter()
        .find(|b| b.from_idx == from_idx);

    let mut boundary = PhaseBoundary::new(
        request.project_id,
        request.file_id,
        request.character_id,
        request.phase_id,
        from_idx,
        request.decided_by,
    );
    boundary.from_segment_id = Some(request.from_segment_id);
    boundary.note = request.note.clone();
    if let Some(existing) = &existing {
        boundary.id = existing.id;
        boundary.created_at = existing.created_at;
    }

    voice_repo.upsert_boundary(&boundary)?;

    // --- Re-project the file and report the exact affected range.
    let pass = materialize_file(db, &request.project_id, &request.file_id)?;

    let to_idx = pass
        .boundary_ranges
        .get(&boundary.id)
        .copied()
        .unwrap_or(from_idx);

    let segments_in_range = pass
        .decisions
        .iter()
        .filter(|d| {
            d.character_id == Some(request.character_id) && d.idx >= from_idx && d.idx <= to_idx
        })
        .count();
    let segments_restamped = pass
        .decisions
        .iter()
        .filter(|d| {
            d.changed
                && d.character_id == Some(request.character_id)
                && d.idx >= from_idx
                && d.idx <= to_idx
        })
        .count();

    Ok(BoundaryResult {
        boundary_id: boundary.id,
        from_idx,
        to_idx,
        segments_restamped,
        segments_in_range,
        segments_changed_in_file: pass.result.segments_restamped,
        anchor: AnchorStatus::Anchored {
            effective_idx: from_idx,
            drifted: false,
        },
    })
}

/// Remove a phase boundary and re-materialize the file it was in.
///
/// Removal is as explicit as marking: segments do not keep a phase they only had
/// because of the deleted boundary — they fall back to the previous boundary, or
/// to the configured default, or to nothing.
pub fn clear_phase_boundary(
    db: &Database,
    boundary_id: &Uuid,
) -> Result<ClearBoundaryResult, VoiceError> {
    let voice_repo = VoiceRepository::new(db);

    let Some(boundary) = voice_repo.get_boundary(boundary_id)? else {
        return Ok(ClearBoundaryResult {
            boundary_id: *boundary_id,
            existed: false,
            segments_restamped: 0,
        });
    };

    voice_repo.delete_boundary(boundary_id)?;
    let pass = materialize_file(db, &boundary.project_id, &boundary.file_id)?;

    Ok(ClearBoundaryResult {
        boundary_id: *boundary_id,
        existed: true,
        segments_restamped: pass.result.segments_restamped,
    })
}

/// List a project's boundaries, each with the health of its anchor.
///
/// The anchor status is what tells a UI which boundaries are currently inert and
/// need a human to re-mark them.
pub fn list_phase_boundaries(
    db: &Database,
    project_id: &Uuid,
) -> Result<Vec<BoundaryStatus>, VoiceError> {
    let boundaries = VoiceRepository::new(db).list_boundaries_for_project(project_id)?;
    annotate_anchors(db, boundaries)
}

/// The same list, narrowed to one file.
pub fn list_phase_boundaries_for_file(
    db: &Database,
    file_id: &Uuid,
) -> Result<Vec<BoundaryStatus>, VoiceError> {
    let boundaries = VoiceRepository::new(db).list_boundaries_for_file(file_id)?;
    annotate_anchors(db, boundaries)
}

/// Resolve each boundary's anchor with a point lookup.
///
/// Boundaries are rare — a handful per file — so N point lookups cost less than
/// loading every segment of the project.
fn annotate_anchors(
    db: &Database,
    boundaries: Vec<PhaseBoundary>,
) -> Result<Vec<BoundaryStatus>, VoiceError> {
    let segment_repo = SegmentRepository::new(db);
    let mut out = Vec::with_capacity(boundaries.len());

    for boundary in boundaries {
        let anchor = match boundary.from_segment_id {
            None => AnchorStatus::Unanchored {
                effective_idx: boundary.from_idx,
            },
            Some(anchor_id) => match segment_repo.get_segment(&anchor_id)? {
                Some(segment) if segment.file_id == boundary.file_id => AnchorStatus::Anchored {
                    effective_idx: segment.index,
                    drifted: segment.index != boundary.from_idx,
                },
                // Gone, or moved to another file: unusable either way.
                _ => AnchorStatus::NeedsReanchor,
            },
        };
        out.push(BoundaryStatus { boundary, anchor });
    }

    Ok(out)
}

// ============================================================
// Materialization
// ============================================================

/// Everything one file's materialization pass produced.
struct MaterializePass {
    result: MaterializeResult,
    decisions: Vec<PhaseDecision>,
    /// Inclusive last ordinal each usable boundary governs.
    boundary_ranges: HashMap<Uuid, u32>,
}

/// Re-project every boundary in a project onto `segments.phase_id`.
///
/// Safe to run at any time and as often as you like: it is a pure function of
/// the boundaries, the segments and the configured defaults, so running it twice
/// changes nothing the second time.
pub fn rematerialize_phases(
    db: &Database,
    project_id: &Uuid,
) -> Result<MaterializeResult, VoiceError> {
    let files = ProjectRepository::new(db).list_files(project_id)?;

    let mut total = MaterializeResult::default();
    for file in files {
        total.absorb(materialize_file(db, project_id, &file.id)?.result);
    }
    Ok(total)
}

/// Re-project one file's boundaries onto its segments.
pub fn rematerialize_file(
    db: &Database,
    project_id: &Uuid,
    file_id: &Uuid,
) -> Result<MaterializeResult, VoiceError> {
    Ok(materialize_file(db, project_id, file_id)?.result)
}

fn materialize_file(
    db: &Database,
    project_id: &Uuid,
    file_id: &Uuid,
) -> Result<MaterializePass, VoiceError> {
    let segment_repo = SegmentRepository::new(db);
    let voice_repo = VoiceRepository::new(db);

    let segments = segment_repo.list_segments_by_file(file_id)?;
    let stored_boundaries = voice_repo.list_boundaries_for_file(file_id)?;

    // --- Re-anchor. The anchor's *current* ordinal wins over the recorded one;
    //     a dangling anchor takes the boundary out of play entirely.
    let idx_by_segment: HashMap<Uuid, u32> =
        segments.iter().map(|s| (s.id, s.index)).collect();

    let mut usable = Vec::new();
    let mut needs_reanchor = Vec::new();
    for boundary in &stored_boundaries {
        let anchor = match boundary.from_segment_id {
            None => AnchorStatus::Unanchored {
                effective_idx: boundary.from_idx,
            },
            Some(anchor_id) => match idx_by_segment.get(&anchor_id) {
                Some(idx) => AnchorStatus::Anchored {
                    effective_idx: *idx,
                    drifted: *idx != boundary.from_idx,
                },
                None => AnchorStatus::NeedsReanchor,
            },
        };

        match anchor.effective_idx() {
            Some(effective_idx) => usable.push(MaterializerBoundary {
                boundary_id: boundary.id,
                character_id: boundary.character_id,
                phase_id: boundary.phase_id,
                from_idx: effective_idx,
            }),
            None => needs_reanchor.push(boundary.id),
        }
    }

    // --- Resolve each speaking character's default phase: the project-specific
    //     one first, then the character's own.
    let speakers: HashSet<Uuid> = segments.iter().filter_map(|s| s.speaker_id).collect();
    let default_phases = resolve_default_phases(db, project_id, &speakers)?;

    // --- The decision itself is pure.
    let inputs: Vec<MaterializerSegment> =
        segments.iter().map(MaterializerSegment::from_segment).collect();
    let decisions = decide_phases(&usable, &inputs, &default_phases);

    // --- Write only what actually differs, so a no-op pass writes nothing.
    let mut writes: HashMap<(Option<Uuid>, Option<PhaseSource>), Vec<Uuid>> = HashMap::new();
    for decision in decisions.iter().filter(|d| d.changed) {
        writes
            .entry((decision.phase_id, decision.source))
            .or_default()
            .push(decision.segment_id);
    }

    let mut segments_restamped = 0;
    for ((phase_id, source), ids) in &writes {
        segments_restamped += segment_repo.bulk_set_phase(ids, phase_id.as_ref(), *source)?;
    }

    let manual_preserved = inputs
        .iter()
        .filter(|s| s.current_source == Some(PhaseSource::Manual))
        .count();

    Ok(MaterializePass {
        result: MaterializeResult {
            files: 1,
            segments_examined: inputs.len(),
            segments_restamped,
            manual_preserved,
            boundaries_needing_reanchor: needs_reanchor,
        },
        boundary_ranges: boundary_ranges(&usable, &segments),
        decisions,
    })
}

/// The inclusive last ordinal each boundary governs: one before the next
/// boundary for the same character, or the file's last ordinal.
fn boundary_ranges(
    boundaries: &[MaterializerBoundary],
    segments: &[Segment],
) -> HashMap<Uuid, u32> {
    let last_idx = segments.iter().map(|s| s.index).max();

    let mut by_character: HashMap<Uuid, Vec<&MaterializerBoundary>> = HashMap::new();
    for boundary in boundaries {
        by_character
            .entry(boundary.character_id)
            .or_default()
            .push(boundary);
    }

    let mut ranges = HashMap::new();
    for list in by_character.values_mut() {
        list.sort_by(|a, b| {
            a.from_idx
                .cmp(&b.from_idx)
                .then_with(|| a.boundary_id.cmp(&b.boundary_id))
        });

        for (position, boundary) in list.iter().enumerate() {
            let to_idx = match list.get(position + 1) {
                Some(next) => next.from_idx.saturating_sub(1).max(boundary.from_idx),
                None => last_idx.unwrap_or(boundary.from_idx).max(boundary.from_idx),
            };
            ranges.insert(boundary.boundary_id, to_idx);
        }
    }

    ranges
}

/// Resolve the default phase for each character: `project_characters` first,
/// then the character's own. A character with neither simply has no default, and
/// its uncovered segments get no phase.
fn resolve_default_phases(
    db: &Database,
    project_id: &Uuid,
    characters: &HashSet<Uuid>,
) -> Result<HashMap<Uuid, Uuid>, VoiceError> {
    if characters.is_empty() {
        return Ok(HashMap::new());
    }

    let character_repo = CharacterRepository::new(db);

    let project_defaults: HashMap<Uuid, Option<Uuid>> = character_repo
        .list_project_characters(project_id)?
        .into_iter()
        .map(|link| (link.character_id, link.default_phase_id))
        .collect();

    let mut defaults = HashMap::new();
    for character_id in characters {
        let project_default = project_defaults.get(character_id).copied().flatten();
        let resolved = match project_default {
            Some(phase_id) => Some(phase_id),
            None => character_repo
                .get_character(character_id)?
                .and_then(|c| c.default_phase_id),
        };
        if let Some(phase_id) = resolved {
            defaults.insert(*character_id, phase_id);
        }
    }

    Ok(defaults)
}

// ============================================================
// Speaker resolution
// ============================================================

/// Stamp `speaker_id` onto every segment that carries a raw speaker tag no alias
/// has resolved yet.
///
/// Resolution goes through [`CharacterRepository::resolve_speaker`], which is
/// exact-match-on-normalized-tag and nothing else. **A tag that matches no alias
/// is left alone and reported in [`ResolveSpeakersResult::unresolved`]; a
/// character is never created.** Guessing a new character from a tag is the same
/// class of mistake as guessing a phase boundary: it manufactures identity from
/// text.
///
/// `speaker_raw` is never touched — it is the evidence, and it must survive
/// every resolution, correction and un-resolution.
pub fn resolve_speakers(
    db: &Database,
    project_id: &Uuid,
) -> Result<ResolveSpeakersResult, VoiceError> {
    let segment_repo = SegmentRepository::new(db);
    let character_repo = CharacterRepository::new(db);

    let pending: Vec<Segment> = segment_repo
        .list_segments_by_project(project_id)?
        .into_iter()
        .filter(|s| s.speaker_id.is_none() && s.speaker_raw.is_some())
        .collect();

    // One lookup per distinct tag, not per segment.
    let mut resolutions: HashMap<String, Option<Uuid>> = HashMap::new();
    let mut segments_resolved = 0;

    for segment in &pending {
        let Some(raw) = segment.speaker_raw.as_deref() else {
            continue;
        };

        let resolved = match resolutions.get(raw) {
            Some(cached) => *cached,
            None => {
                let looked_up = character_repo
                    .resolve_speaker(project_id, raw)?
                    .map(|c| c.id);
                resolutions.insert(raw.to_string(), looked_up);
                looked_up
            }
        };

        if let Some(character_id) = resolved {
            segment_repo.set_speaker(
                &segment.id,
                Some(&character_id),
                Some(AttributionSource::Alias),
            )?;
            segments_resolved += 1;
        }
    }

    let tags_resolved = resolutions.values().filter(|r| r.is_some()).count();
    let unresolved = VoiceRepository::new(db).list_unattributed_speakers(project_id)?;

    Ok(ResolveSpeakersResult {
        segments_resolved,
        tags_resolved,
        unresolved,
    })
}

// ============================================================
// Scope bridge
// ============================================================

/// The voice scope of a segment, in the portable text keys translation units
/// carry.
///
/// This is the bridge the match engine crosses: a segment holds foreign keys, a
/// TU holds text keys, and [`VoiceScope::compare`] compares text keys. Deliberately
/// literal — no speaker means no scope, and no phase means a character-only
/// scope, which [`VoiceScope::compare`] already treats as `PhaseUnconfirmed`
/// rather than a conflict.
pub fn scope_for_segment(db: &Database, segment: &Segment) -> Result<VoiceScope, VoiceError> {
    let Some(speaker_id) = segment.speaker_id else {
        return Ok(VoiceScope::none());
    };

    let character_repo = CharacterRepository::new(db);
    let Some(character) = character_repo.get_character(&speaker_id)? else {
        // The row is gone but the id lingers; claiming a scope we cannot name
        // would be worse than claiming none.
        return Ok(VoiceScope::none());
    };

    let phase_key = match segment.phase_id {
        Some(phase_id) => character_repo.get_phase(&phase_id)?.map(|p| p.key),
        None => None,
    };

    Ok(VoiceScope {
        character_key: Some(character.key),
        phase_key,
    })
}

// ============================================================
// Few-shot retrieval
// ============================================================

/// Retrieve translation units to use as few-shot examples for one voice.
///
/// Returns TUs whose stored `(voice_character_key, voice_phase_key)` is exactly
/// `scope`, ranked by similarity to `source_text`, capped by
/// `voice.few_shot_count` (and by `n`, when given).
///
/// **It never falls back to unscoped translation units.** A voice-neutral
/// example teaches neutral voice, which is the precise failure this whole
/// feature exists to prevent — so an empty result is a correct result, and
/// returning fewer than `n` is correct behaviour rather than a bug. The only
/// fallback available is to other phases of the *same character*, and only when
/// `voice.allow_cross_phase_examples` is set.
///
/// A scope with no character key returns nothing at all: there is no voice to
/// exemplify.
pub fn few_shot_examples(
    db: &Database,
    project: &Project,
    scope: &VoiceScope,
    source_text: &str,
    n: Option<usize>,
) -> Result<Vec<TranslationUnit>, VoiceError> {
    let settings = &project.settings.voice;
    let cap = settings.few_shot_count as usize;
    let wanted = n.map_or(cap, |requested| requested.min(cap));

    if wanted == 0 || scope.character_key.is_none() {
        return Ok(Vec::new());
    }

    let tm_ids = project_tm_ids(db, project)?;
    if tm_ids.is_empty() {
        return Ok(Vec::new());
    }

    let candidates = TmRepository::new(db).get_tus_for_fuzzy(
        &tm_ids,
        project.source_lang.as_str(),
        project.target_lang.as_str(),
        0,
        FEW_SHOT_SCAN_LIMIT,
    )?;

    // Exact scope: same character, same phase.
    let exact: Vec<&TranslationUnit> = candidates
        .iter()
        .filter(|tu| tu.voice_scope() == *scope)
        .collect();
    let mut chosen = rank_by_similarity(source_text, &exact, wanted);

    // The one permitted fallback, and only on request: other phases of the same
    // character. Never an unscoped TU — note the `is_some()` guard.
    if chosen.len() < wanted && settings.allow_cross_phase_examples {
        let already: HashSet<Uuid> = chosen.iter().map(|tu| tu.id).collect();
        let cross: Vec<&TranslationUnit> = candidates
            .iter()
            .filter(|tu| {
                tu.voice_character_key.is_some()
                    && tu.voice_character_key == scope.character_key
                    && tu.voice_phase_key != scope.phase_key
                    && !already.contains(&tu.id)
            })
            .collect();
        chosen.extend(rank_by_similarity(
            source_text,
            &cross,
            wanted - chosen.len(),
        ));
    }

    Ok(chosen)
}

/// Rank candidates by similarity of their source to `query` and keep the best
/// `limit`. Threshold zero: these are examples of a voice, not matches, so a
/// low-similarity in-voice example still beats an out-of-voice one.
fn rank_by_similarity(
    query: &str,
    candidates: &[&TranslationUnit],
    limit: usize,
) -> Vec<TranslationUnit> {
    if candidates.is_empty() || limit == 0 {
        return Vec::new();
    }

    let sources: Vec<String> = candidates.iter().map(|tu| tu.source.clone()).collect();
    let matcher = FuzzyMatcher::new(FuzzyConfig {
        threshold: 0,
        max_results: limit,
        compute_diff: false,
        ..Default::default()
    });

    let ranked = matcher.find_matches(query, &sources);
    if ranked.is_empty() {
        // An empty query (or all-empty candidates) scores nothing; fall back to
        // stored order so a caller still gets in-voice examples.
        return candidates.iter().take(limit).map(|tu| (*tu).clone()).collect();
    }

    ranked
        .into_iter()
        .filter_map(|m| candidates.get(m.index).map(|tu| (*tu).clone()))
        .collect()
}

/// The TMs a project searches, in link priority order.
///
/// This used to union `settings.tm_ids` with the join table, because neither
/// was authoritative and each could hold memories the other did not. L04-06
/// settled that: `project_tm_links` is the authority, `settings.tm_ids` is a
/// mirror it maintains, and pre-existing projects have their settings adopted
/// into links on open. Reading both would now mean reading the same answer
/// twice — and worse, a memory the translator has deliberately unlinked would
/// come back through the stale half of the union.
fn project_tm_ids(db: &Database, project: &Project) -> Result<Vec<Uuid>, VoiceError> {
    let conn = db.get()?;
    Ok(crate::services::project_resources::project_tm_ids(&conn, &project.id)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::{insert_test_file, insert_test_project};
    use crate::db::TmRepository;
    use crate::models::{
        Character, CharacterAlias, CharacterPhase, LanguageCode, TranslationMemory,
    };
    use std::path::PathBuf;

    // ---------------------------------------------------------
    // Fixtures
    // ---------------------------------------------------------

    struct Fixture {
        project_id: Uuid,
        file_id: Uuid,
        miyako: Character,
        kaoru: Character,
        p1: CharacterPhase,
        p2: CharacterPhase,
        p3: CharacterPhase,
        segments: Vec<Segment>,
    }

    impl Fixture {
        /// Segment ids by ordinal, for anchoring boundaries.
        fn segment_at(&self, idx: u32) -> &Segment {
            self.segments.iter().find(|s| s.index == idx).unwrap()
        }
    }

    /// A file of `count` segments. Every segment is Miyako's except those whose
    /// ordinal is in `kaoru_at`, which belong to a second character and must
    /// never be touched by a boundary marked for Miyako.
    fn fixture(db: &Database, count: u32, kaoru_at: &[u32]) -> Fixture {
        let project_id = insert_test_project(db);
        let file_id = insert_test_file(db, &project_id);

        let char_repo = CharacterRepository::new(db);
        let miyako = Character::new("miyako".into(), "Miyako".into());
        let kaoru = Character::new("kaoru".into(), "Kaoru".into());
        char_repo.create_character(&miyako).unwrap();
        char_repo.create_character(&kaoru).unwrap();

        let p1 = CharacterPhase::new(miyako.id, "p1-shy".into(), "Act 1".into(), 0);
        let p2 = CharacterPhase::new(miyako.id, "p2-warm".into(), "Act 2".into(), 1);
        let p3 = CharacterPhase::new(miyako.id, "p3-yandere".into(), "Act 3".into(), 2);
        char_repo.create_phase(&p1).unwrap();
        char_repo.create_phase(&p2).unwrap();
        char_repo.create_phase(&p3).unwrap();

        let segments: Vec<Segment> = (0..count)
            .map(|i| {
                let mut s = Segment::new(file_id, project_id, i, format!("line {}", i));
                if kaoru_at.contains(&i) {
                    s.speaker_raw = Some("Kaoru".into());
                    s.speaker_id = Some(kaoru.id);
                } else {
                    s.speaker_raw = Some("Miyako".into());
                    s.speaker_id = Some(miyako.id);
                }
                s
            })
            .collect();
        SegmentRepository::new(db)
            .bulk_insert_segments(&segments)
            .unwrap();

        Fixture {
            project_id,
            file_id,
            miyako,
            kaoru,
            p1,
            p2,
            p3,
            segments,
        }
    }

    fn mark(fx: &Fixture, phase: &CharacterPhase, idx: u32) -> MarkPhaseBoundary {
        MarkPhaseBoundary {
            project_id: fx.project_id,
            character_id: fx.miyako.id,
            phase_id: phase.id,
            file_id: fx.file_id,
            from_segment_id: fx.segment_at(idx).id,
            note: Some(format!("marked at {}", idx)),
            decided_by: DecidedBy::Human,
        }
    }

    fn phases_by_idx(db: &Database, file_id: &Uuid) -> HashMap<u32, (Option<Uuid>, Option<PhaseSource>)> {
        SegmentRepository::new(db)
            .list_segments_by_file(file_id)
            .unwrap()
            .into_iter()
            .map(|s| (s.index, (s.phase_id, s.phase_source)))
            .collect()
    }

    fn boundary_row_count(db: &Database) -> i64 {
        db.get()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM character_phase_boundaries",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    // ---------------------------------------------------------
    // The gate: exact ranges
    // ---------------------------------------------------------

    /// Boundaries at 100 and 400 stamp exactly [100, 399] to phase 2 and
    /// [400, end] to phase 3, leave [0, 99] alone, and never touch another
    /// character's lines.
    #[test]
    fn boundaries_at_100_and_400_stamp_exactly_their_ranges() {
        let db = Database::in_memory().unwrap();
        let kaoru_at = [50, 150, 250, 450];
        let fx = fixture(&db, 500, &kaoru_at);

        let first = mark_phase_boundary(&db, &mark(&fx, &fx.p2, 100)).unwrap();
        assert_eq!(first.from_idx, 100);
        // With no later boundary yet, the first one runs to the end of the file.
        assert_eq!(first.to_idx, 499);

        let second = mark_phase_boundary(&db, &mark(&fx, &fx.p3, 400)).unwrap();
        assert_eq!((second.from_idx, second.to_idx), (400, 499));

        let phases = phases_by_idx(&db, &fx.file_id);
        for idx in 0..500u32 {
            let (phase_id, source) = phases[&idx];
            if kaoru_at.contains(&idx) {
                assert_eq!(phase_id, None, "Kaoru's line {} must be untouched", idx);
                assert_eq!(source, None);
            } else if idx < 100 {
                assert_eq!(phase_id, None, "line {} precedes every boundary", idx);
                assert_eq!(source, None);
            } else if idx < 400 {
                assert_eq!(phase_id, Some(fx.p2.id), "line {} is act 2", idx);
                assert_eq!(source, Some(PhaseSource::Boundary));
            } else {
                assert_eq!(phase_id, Some(fx.p3.id), "line {} is act 3", idx);
                assert_eq!(source, Some(PhaseSource::Boundary));
            }
        }

        // The reported range is the reportable blast radius: Miyako's lines in
        // [400, 499], minus the one that is Kaoru's.
        assert_eq!(second.segments_in_range, 99);
        assert_eq!(second.segments_restamped, 99);

        // Re-listing shows both boundaries healthy.
        let listed = list_phase_boundaries(&db, &fx.project_id).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|b| !b.anchor.needs_reanchor()));
    }

    /// Marking the same boundary twice changes nothing: same row id, same
    /// creation time, one row, and zero segments restamped the second time.
    #[test]
    fn marking_the_same_boundary_twice_changes_nothing() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 20, &[]);

        let first = mark_phase_boundary(&db, &mark(&fx, &fx.p3, 8)).unwrap();
        let before = phases_by_idx(&db, &fx.file_id);
        let created_at = VoiceRepository::new(&db)
            .get_boundary(&first.boundary_id)
            .unwrap()
            .unwrap()
            .created_at;

        let second = mark_phase_boundary(&db, &mark(&fx, &fx.p3, 8)).unwrap();

        assert_eq!(second.boundary_id, first.boundary_id);
        assert_eq!(second.from_idx, first.from_idx);
        assert_eq!(second.to_idx, first.to_idx);
        assert_eq!(second.segments_restamped, 0, "already in force");
        assert_eq!(second.segments_changed_in_file, 0);
        assert_eq!(boundary_row_count(&db), 1);
        assert_eq!(
            VoiceRepository::new(&db)
                .get_boundary(&first.boundary_id)
                .unwrap()
                .unwrap()
                .created_at,
            created_at
        );
        assert_eq!(phases_by_idx(&db, &fx.file_id), before);

        // And re-materializing on top of that is still a no-op.
        let pass = rematerialize_phases(&db, &fx.project_id).unwrap();
        assert_eq!(pass.segments_restamped, 0);
        assert_eq!(phases_by_idx(&db, &fx.file_id), before);
    }

    // ---------------------------------------------------------
    // The constraint
    // ---------------------------------------------------------

    /// **The load-bearing test.** A script saturated with the loudest possible
    /// phase-shift cues — explicit act headings, time skips, stage directions
    /// about her voice changing, a literal "PHASE 2" — is run through every
    /// entry point this service has. Not one boundary may result.
    ///
    /// If this ever fails, something in the codebase has started inferring
    /// boundaries from text, and voice drift is back.
    #[test]
    fn no_heuristic_phase_detection() {
        let db = Database::in_memory().unwrap();

        let project_id = insert_test_project(&db);
        let file_id = insert_test_file(&db, &project_id);

        let char_repo = CharacterRepository::new(&db);
        let miyako = Character::new("miyako".into(), "Miyako".into());
        char_repo.create_character(&miyako).unwrap();
        let p1 = CharacterPhase::new(miyako.id, "p1-shy".into(), "Act 1".into(), 0);
        let p3 = CharacterPhase::new(miyako.id, "p3-yandere".into(), "Act 3".into(), 2);
        char_repo.create_phase(&p1).unwrap();
        char_repo.create_phase(&p3).unwrap();
        char_repo
            .add_alias(&CharacterAlias::new(miyako.id, Some(project_id), "Miyako".into()))
            .unwrap();

        // Every cue a heuristic would love.
        let script = [
            "――― ACT II ―――",
            "*** CHAPTER 3: THE TURN ***",
            "[ PHASE 2 BEGINS ]",
            "— TIME SKIP: THREE MONTHS LATER —",
            "*her voice drops to a whisper, and something in it has changed*",
            "That's it. I'm done being nice.",
            "君のことなんて、もうどうでもいい。",
            "<< SCENE BREAK >>",
            "She is not the girl you met in act one.",
            "(from here on, Miyako speaks in the yandere register)",
            "// TRANSLATOR NOTE: her personality shifts here",
            "第三章 ―― 豹変",
            "everything after this line is a different person.",
            "PHASE SHIFT DETECTED",
            "Her tone hardens. The shy girl is gone.",
        ];

        let segments: Vec<Segment> = script
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let mut s = Segment::new(file_id, project_id, i as u32, (*line).to_string());
                s.speaker_raw = Some("Miyako".into());
                s
            })
            .collect();
        SegmentRepository::new(&db)
            .bulk_insert_segments(&segments)
            .unwrap();

        // Run everything this service exposes over that script.
        let resolved = resolve_speakers(&db, &project_id).unwrap();
        assert_eq!(resolved.segments_resolved, script.len());

        let pass = rematerialize_phases(&db, &project_id).unwrap();
        assert_eq!(pass.segments_examined, script.len());

        let listed = list_phase_boundaries(&db, &project_id).unwrap();
        let listed_in_file = list_phase_boundaries_for_file(&db, &file_id).unwrap();

        for segment in SegmentRepository::new(&db)
            .list_segments_by_file(&file_id)
            .unwrap()
        {
            let scope = scope_for_segment(&db, &segment).unwrap();
            // Attributed, yes. Phased, no — nothing told us where a phase begins.
            assert_eq!(scope.character_key.as_deref(), Some("miyako"));
            assert_eq!(scope.phase_key, None, "line {} invented a phase", segment.index);
            assert_eq!(segment.phase_id, None);
            assert_eq!(segment.phase_source, None);
        }

        // The whole point.
        assert_eq!(boundary_row_count(&db), 0, "a boundary was inferred from text");
        assert!(listed.is_empty());
        assert!(listed_in_file.is_empty());

        // And the phases we *did* create are still just sitting there unused.
        assert_eq!(char_repo.list_phases(&miyako.id).unwrap().len(), 2);
        assert!(p1.id != p3.id);
    }

    // ---------------------------------------------------------
    // Validation: a boundary cannot be marked loosely
    // ---------------------------------------------------------

    #[test]
    fn marking_requires_a_real_anchor_in_the_right_file() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 10, &[]);
        let other_file = insert_test_file(&db, &fx.project_id);

        let missing = MarkPhaseBoundary {
            from_segment_id: Uuid::new_v4(),
            ..mark(&fx, &fx.p3, 4)
        };
        assert!(matches!(
            mark_phase_boundary(&db, &missing),
            Err(VoiceError::AnchorSegmentNotFound(_))
        ));

        let wrong_file = MarkPhaseBoundary {
            file_id: other_file,
            ..mark(&fx, &fx.p3, 4)
        };
        assert!(matches!(
            mark_phase_boundary(&db, &wrong_file),
            Err(VoiceError::AnchorOutsideFile { .. })
        ));

        assert_eq!(boundary_row_count(&db), 0);
    }

    #[test]
    fn marking_requires_a_phase_belonging_to_the_character() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 10, &[]);

        // A phase of a different character.
        let foreign = CharacterPhase::new(fx.kaoru.id, "k1".into(), "Kaoru act 1".into(), 0);
        CharacterRepository::new(&db).create_phase(&foreign).unwrap();

        let mismatched = MarkPhaseBoundary {
            phase_id: foreign.id,
            ..mark(&fx, &fx.p3, 4)
        };
        assert!(matches!(
            mark_phase_boundary(&db, &mismatched),
            Err(VoiceError::PhaseCharacterMismatch { .. })
        ));

        let nonexistent = MarkPhaseBoundary {
            phase_id: Uuid::new_v4(),
            ..mark(&fx, &fx.p3, 4)
        };
        assert!(matches!(
            mark_phase_boundary(&db, &nonexistent),
            Err(VoiceError::PhaseNotFound(_))
        ));

        let unknown_character = MarkPhaseBoundary {
            character_id: Uuid::new_v4(),
            ..mark(&fx, &fx.p3, 4)
        };
        assert!(matches!(
            mark_phase_boundary(&db, &unknown_character),
            Err(VoiceError::CharacterNotFound(_))
        ));

        assert_eq!(boundary_row_count(&db), 0);
    }

    // ---------------------------------------------------------
    // Clearing
    // ---------------------------------------------------------

    #[test]
    fn clearing_a_boundary_falls_back_to_the_previous_one() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 20, &[]);

        mark_phase_boundary(&db, &mark(&fx, &fx.p1, 0)).unwrap();
        let later = mark_phase_boundary(&db, &mark(&fx, &fx.p3, 10)).unwrap();

        let cleared = clear_phase_boundary(&db, &later.boundary_id).unwrap();
        assert!(cleared.existed);
        assert_eq!(cleared.segments_restamped, 10);

        let phases = phases_by_idx(&db, &fx.file_id);
        assert!(phases.values().all(|(id, src)| {
            *id == Some(fx.p1.id) && *src == Some(PhaseSource::Boundary)
        }));

        // Clearing something that is not there changes nothing.
        let again = clear_phase_boundary(&db, &later.boundary_id).unwrap();
        assert!(!again.existed);
        assert_eq!(again.segments_restamped, 0);
    }

    // ---------------------------------------------------------
    // Defaults and provenance
    // ---------------------------------------------------------

    #[test]
    fn uncovered_segments_take_the_default_phase_and_are_marked_as_such() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 10, &[]);
        let char_repo = CharacterRepository::new(&db);

        // The character's own default.
        let mut miyako = fx.miyako.clone();
        miyako.default_phase_id = Some(fx.p1.id);
        char_repo.update_character(&miyako).unwrap();

        rematerialize_phases(&db, &fx.project_id).unwrap();
        let phases = phases_by_idx(&db, &fx.file_id);
        assert!(phases
            .values()
            .all(|(id, src)| *id == Some(fx.p1.id) && *src == Some(PhaseSource::Default)));

        // A project-specific default outranks it.
        char_repo
            .link_character_to_project(&fx.project_id, &fx.miyako.id, Some(&fx.p2.id))
            .unwrap();
        rematerialize_phases(&db, &fx.project_id).unwrap();
        let phases = phases_by_idx(&db, &fx.file_id);
        assert!(phases
            .values()
            .all(|(id, src)| *id == Some(fx.p2.id) && *src == Some(PhaseSource::Default)));

        // And an explicit boundary outranks both — with different provenance, so
        // the UI can tell a marked phase from a configured one.
        mark_phase_boundary(&db, &mark(&fx, &fx.p3, 5)).unwrap();
        let phases = phases_by_idx(&db, &fx.file_id);
        assert_eq!(phases[&4], (Some(fx.p2.id), Some(PhaseSource::Default)));
        assert_eq!(phases[&5], (Some(fx.p3.id), Some(PhaseSource::Boundary)));
    }

    #[test]
    fn a_hand_set_phase_survives_rematerialization() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 10, &[]);

        SegmentRepository::new(&db)
            .set_phase(&fx.segment_at(3).id, Some(&fx.p1.id), Some(PhaseSource::Manual))
            .unwrap();

        mark_phase_boundary(&db, &mark(&fx, &fx.p3, 0)).unwrap();

        let phases = phases_by_idx(&db, &fx.file_id);
        assert_eq!(
            phases[&3],
            (Some(fx.p1.id), Some(PhaseSource::Manual)),
            "a bulk restamp must not overrule a human"
        );
        assert_eq!(phases[&4], (Some(fx.p3.id), Some(PhaseSource::Boundary)));

        let pass = rematerialize_file(&db, &fx.project_id, &fx.file_id).unwrap();
        assert_eq!(pass.manual_preserved, 1);
    }

    // ---------------------------------------------------------
    // Re-anchoring (risk 8)
    // ---------------------------------------------------------

    /// The anchor is authoritative: when the anchor segment moves, the boundary
    /// moves with it rather than staying at a stale ordinal.
    #[test]
    fn a_boundary_follows_its_anchor_when_the_ordinal_shifts() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 20, &[]);

        let marked = mark_phase_boundary(&db, &mark(&fx, &fx.p3, 10)).unwrap();
        assert_eq!(marked.from_idx, 10);

        // Simulate a reimport that pushed the anchored line two lines later.
        db.get()
            .unwrap()
            .execute(
                "UPDATE segments SET idx = 12 WHERE id = ?",
                [fx.segment_at(10).id.to_string()],
            )
            .unwrap();

        let status = &list_phase_boundaries(&db, &fx.project_id).unwrap()[0];
        assert_eq!(
            status.anchor,
            AnchorStatus::Anchored {
                effective_idx: 12,
                drifted: true
            }
        );

        rematerialize_phases(&db, &fx.project_id).unwrap();
        let phases = phases_by_idx(&db, &fx.file_id);
        assert_eq!(phases[&11], (None, None), "11 is now before the boundary");
        assert_eq!(phases[&12], (Some(fx.p3.id), Some(PhaseSource::Boundary)));
    }

    /// When the anchor is gone the boundary is excluded from materialization
    /// entirely and reported as needing a human. It is never applied at its
    /// stale ordinal, and it is never deleted behind the user's back either.
    #[test]
    fn a_boundary_with_a_dangling_anchor_is_excluded_until_a_human_confirms() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 20, &[]);

        let stale = mark_phase_boundary(&db, &mark(&fx, &fx.p1, 0)).unwrap();
        let doomed = mark_phase_boundary(&db, &mark(&fx, &fx.p3, 10)).unwrap();

        SegmentRepository::new(&db)
            .delete_segment(&fx.segment_at(10).id)
            .unwrap();

        let statuses = list_phase_boundaries(&db, &fx.project_id).unwrap();
        let doomed_status = statuses
            .iter()
            .find(|s| s.boundary.id == doomed.boundary_id)
            .unwrap();
        assert_eq!(doomed_status.anchor, AnchorStatus::NeedsReanchor);
        assert!(doomed_status.anchor.effective_idx().is_none());

        let pass = rematerialize_phases(&db, &fx.project_id).unwrap();
        assert_eq!(pass.boundaries_needing_reanchor, vec![doomed.boundary_id]);

        // The excluded boundary has no effect: everything falls back to the
        // boundary that still has an anchor.
        let phases = phases_by_idx(&db, &fx.file_id);
        assert!(phases
            .values()
            .all(|(id, _)| *id == Some(fx.p1.id)), "the dangling boundary still applied");

        // But the row survives, so a human can re-mark it.
        assert_eq!(boundary_row_count(&db), 2);
        assert!(statuses.iter().any(|s| s.boundary.id == stale.boundary_id));
    }

    /// A boundary written without an anchor (an older build, or a direct
    /// repository call) is used at face value rather than silently dropped —
    /// there is nothing to re-anchor from, and dropping it would be as
    /// destructive as shifting it.
    #[test]
    fn an_anchorless_boundary_is_used_at_face_value() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 10, &[]);

        let legacy = PhaseBoundary::new(
            fx.project_id,
            fx.file_id,
            fx.miyako.id,
            fx.p3.id,
            5,
            DecidedBy::Human,
        );
        VoiceRepository::new(&db).create_boundary(&legacy).unwrap();

        let status = &list_phase_boundaries(&db, &fx.project_id).unwrap()[0];
        assert_eq!(status.anchor, AnchorStatus::Unanchored { effective_idx: 5 });

        let pass = rematerialize_phases(&db, &fx.project_id).unwrap();
        assert!(pass.boundaries_needing_reanchor.is_empty());
        let phases = phases_by_idx(&db, &fx.file_id);
        assert_eq!(phases[&4], (None, None));
        assert_eq!(phases[&5], (Some(fx.p3.id), Some(PhaseSource::Boundary)));
    }

    // ---------------------------------------------------------
    // The pure decision function, with no database at all
    // ---------------------------------------------------------

    fn seg(idx: u32, speaker: Option<Uuid>) -> MaterializerSegment {
        MaterializerSegment {
            segment_id: Uuid::new_v4(),
            idx,
            speaker_id: speaker,
            current_phase_id: None,
            current_source: None,
        }
    }

    #[test]
    fn decide_phases_picks_the_highest_boundary_at_or_below_the_index() {
        let character = Uuid::new_v4();
        let (p2, p3) = (Uuid::new_v4(), Uuid::new_v4());
        let boundaries = vec![
            MaterializerBoundary {
                boundary_id: Uuid::new_v4(),
                character_id: character,
                phase_id: p3,
                from_idx: 400,
            },
            MaterializerBoundary {
                boundary_id: Uuid::new_v4(),
                character_id: character,
                phase_id: p2,
                from_idx: 100,
            },
        ];
        let segments: Vec<MaterializerSegment> = [0, 99, 100, 399, 400, 401]
            .iter()
            .map(|i| seg(*i, Some(character)))
            .collect();

        let decisions = decide_phases(&boundaries, &segments, &HashMap::new());
        let phase_at = |idx: u32| {
            decisions
                .iter()
                .find(|d| d.idx == idx)
                .map(|d| (d.phase_id, d.source))
                .unwrap()
        };

        assert_eq!(phase_at(0), (None, None));
        assert_eq!(phase_at(99), (None, None));
        assert_eq!(phase_at(100), (Some(p2), Some(PhaseSource::Boundary)));
        assert_eq!(phase_at(399), (Some(p2), Some(PhaseSource::Boundary)));
        assert_eq!(phase_at(400), (Some(p3), Some(PhaseSource::Boundary)));
        assert_eq!(phase_at(401), (Some(p3), Some(PhaseSource::Boundary)));
    }

    #[test]
    fn decide_phases_ignores_other_characters_and_speakerless_segments() {
        let (miyako, kaoru) = (Uuid::new_v4(), Uuid::new_v4());
        let phase = Uuid::new_v4();
        let boundaries = vec![MaterializerBoundary {
            boundary_id: Uuid::new_v4(),
            character_id: miyako,
            phase_id: phase,
            from_idx: 0,
        }];
        let segments = vec![seg(0, Some(miyako)), seg(1, Some(kaoru)), seg(2, None)];

        let decisions = decide_phases(&boundaries, &segments, &HashMap::new());
        assert_eq!(decisions[0].phase_id, Some(phase));
        assert_eq!(decisions[1].phase_id, None);
        assert_eq!(decisions[2].phase_id, None);
        assert_eq!(decisions[2].source, None);
    }

    #[test]
    fn decide_phases_falls_back_to_the_default_then_to_nothing() {
        let (miyako, kaoru) = (Uuid::new_v4(), Uuid::new_v4());
        let default_phase = Uuid::new_v4();
        let defaults = HashMap::from([(miyako, default_phase)]);
        let segments = vec![seg(0, Some(miyako)), seg(1, Some(kaoru))];

        let decisions = decide_phases(&[], &segments, &defaults);
        assert_eq!(
            (decisions[0].phase_id, decisions[0].source),
            (Some(default_phase), Some(PhaseSource::Default))
        );
        assert_eq!((decisions[1].phase_id, decisions[1].source), (None, None));
    }

    #[test]
    fn decide_phases_reports_changed_only_where_the_stored_value_differs() {
        let character = Uuid::new_v4();
        let phase = Uuid::new_v4();
        let boundaries = vec![MaterializerBoundary {
            boundary_id: Uuid::new_v4(),
            character_id: character,
            phase_id: phase,
            from_idx: 0,
        }];

        let mut already = seg(0, Some(character));
        already.current_phase_id = Some(phase);
        already.current_source = Some(PhaseSource::Boundary);
        let fresh = seg(1, Some(character));

        let decisions = decide_phases(&boundaries, &[already, fresh], &HashMap::new());
        assert!(!decisions[0].changed);
        assert!(decisions[1].changed);
    }

    #[test]
    fn decide_phases_never_overrules_a_manual_assignment() {
        let character = Uuid::new_v4();
        let (marked, by_hand) = (Uuid::new_v4(), Uuid::new_v4());
        let boundaries = vec![MaterializerBoundary {
            boundary_id: Uuid::new_v4(),
            character_id: character,
            phase_id: marked,
            from_idx: 0,
        }];

        let mut manual = seg(0, Some(character));
        manual.current_phase_id = Some(by_hand);
        manual.current_source = Some(PhaseSource::Manual);

        let decisions = decide_phases(&boundaries, &[manual], &HashMap::new());
        assert_eq!(decisions[0].phase_id, Some(by_hand));
        assert_eq!(decisions[0].source, Some(PhaseSource::Manual));
        assert!(!decisions[0].changed);
    }

    #[test]
    fn decide_phases_is_deterministic_when_two_boundaries_collide() {
        let character = Uuid::new_v4();
        let (low, high) = {
            let a = Uuid::from_u128(1);
            let b = Uuid::from_u128(2);
            (a, b)
        };
        let (phase_a, phase_b) = (Uuid::new_v4(), Uuid::new_v4());
        let boundaries = vec![
            MaterializerBoundary {
                boundary_id: low,
                character_id: character,
                phase_id: phase_a,
                from_idx: 5,
            },
            MaterializerBoundary {
                boundary_id: high,
                character_id: character,
                phase_id: phase_b,
                from_idx: 5,
            },
        ];

        let decisions = decide_phases(&boundaries, &[seg(5, Some(character))], &HashMap::new());
        assert_eq!(decisions[0].phase_id, Some(phase_b));
        assert_eq!(decisions[0].boundary_id, Some(high));
    }

    // ---------------------------------------------------------
    // Speaker resolution
    // ---------------------------------------------------------

    #[test]
    fn resolve_speakers_stamps_aliases_and_never_invents_characters() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let file_id = insert_test_file(&db, &project_id);

        let char_repo = CharacterRepository::new(&db);
        let miyako = Character::new("miyako".into(), "Miyako".into());
        char_repo.create_character(&miyako).unwrap();
        char_repo
            .add_alias(&CharacterAlias::new(miyako.id, None, "みやこ".into()))
            .unwrap();

        let tags = [Some("みやこ"), Some("みやこ"), Some("???"), None];
        let segments: Vec<Segment> = tags
            .iter()
            .enumerate()
            .map(|(i, tag)| {
                let mut s = Segment::new(file_id, project_id, i as u32, format!("line {}", i));
                s.speaker_raw = tag.map(|t| t.to_string());
                s
            })
            .collect();
        SegmentRepository::new(&db)
            .bulk_insert_segments(&segments)
            .unwrap();

        let result = resolve_speakers(&db, &project_id).unwrap();
        assert_eq!(result.segments_resolved, 2);
        assert_eq!(result.tags_resolved, 1);
        assert_eq!(result.unresolved.len(), 1);
        assert_eq!(result.unresolved[0].speaker_raw, "???");

        let stored = SegmentRepository::new(&db)
            .list_segments_by_file(&file_id)
            .unwrap();
        assert_eq!(stored[0].speaker_id, Some(miyako.id));
        assert_eq!(stored[0].speaker_source, Some(AttributionSource::Alias));
        // The evidence is untouched.
        assert_eq!(stored[0].speaker_raw.as_deref(), Some("みやこ"));
        // An unmatched tag stays unresolved; no character was created for it.
        assert_eq!(stored[2].speaker_id, None);
        assert_eq!(char_repo.list_characters().unwrap().len(), 1);

        // Running it again is a no-op.
        let again = resolve_speakers(&db, &project_id).unwrap();
        assert_eq!(again.segments_resolved, 0);
    }

    // ---------------------------------------------------------
    // Scope bridge
    // ---------------------------------------------------------

    #[test]
    fn scope_for_segment_maps_ids_onto_portable_keys() {
        let db = Database::in_memory().unwrap();
        let fx = fixture(&db, 4, &[]);

        let mut segment = fx.segment_at(0).clone();
        assert_eq!(
            scope_for_segment(&db, &segment).unwrap(),
            VoiceScope::character("miyako"),
            "a speaker with no phase is a character-only scope"
        );

        segment.phase_id = Some(fx.p3.id);
        assert_eq!(
            scope_for_segment(&db, &segment).unwrap(),
            VoiceScope::new("miyako", "p3-yandere")
        );

        segment.speaker_id = None;
        assert_eq!(scope_for_segment(&db, &segment).unwrap(), VoiceScope::none());
    }

    // ---------------------------------------------------------
    // Few-shot retrieval
    // ---------------------------------------------------------

    fn tm_project(db: &Database) -> (Project, Uuid) {
        let tm = TranslationMemory::new_master(
            "master".into(),
            LanguageCode::new_unchecked("ja"),
            LanguageCode::new_unchecked("en"),
        );
        TmRepository::new(db).create_tm(&tm).unwrap();

        let mut project = Project::new(
            "voice".into(),
            LanguageCode::new_unchecked("ja"),
            LanguageCode::new_unchecked("en"),
            PathBuf::from("."),
        );
        project.settings.tm_ids = vec![tm.id];
        project.settings.voice.enabled = true;
        project.settings.voice.few_shot_count = 3;

        // The project used to exist only in memory here, because few-shot
        // retrieval read `settings.tm_ids` off the struct. It resolves from
        // `project_tm_links` now, so the fixture has to be a real project with
        // a real link — which is what a project in the wild is, since adoption
        // turns its settings into links on the first open.
        crate::db::ProjectRepository::new(db).create_project(&project).unwrap();
        crate::services::project_resources::link_tm(db, &project.id, &tm.id, None, false).unwrap();

        (project, tm.id)
    }

    fn add_tu(db: &Database, tm_id: Uuid, source: &str, scope: (Option<&str>, Option<&str>)) {
        let mut tu = TranslationUnit::new(
            tm_id,
            LanguageCode::new_unchecked("ja"),
            LanguageCode::new_unchecked("en"),
            source.to_string(),
            format!("[{}]", source),
        );
        tu.voice_character_key = scope.0.map(str::to_string);
        tu.voice_phase_key = scope.1.map(str::to_string);
        TmRepository::new(db).add_tu(&tu).unwrap();
    }

    /// The rule the whole feature turns on: a neutral example teaches neutral
    /// voice, so an unscoped TU is never a few-shot example — not even when the
    /// alternative is returning nothing.
    #[test]
    fn few_shot_never_falls_back_to_unscoped_examples() {
        let db = Database::in_memory().unwrap();
        let (project, tm_id) = tm_project(&db);

        // A rich unscoped corpus and a rival character, all textually perfect.
        for i in 0..10 {
            add_tu(&db, tm_id, &format!("好きです {}", i), (None, None));
            add_tu(&db, tm_id, &format!("好きです {}", i), (Some("kaoru"), Some("k1")));
        }

        let scope = VoiceScope::new("miyako", "p3-yandere");
        let examples = few_shot_examples(&db, &project, &scope, "好きです 0", None).unwrap();
        assert!(
            examples.is_empty(),
            "an unscoped or foreign TU was offered as an in-voice example"
        );
    }

    /// Returning fewer than asked for is correct behaviour, not a bug.
    #[test]
    fn few_shot_returns_fewer_than_n_when_the_scope_is_thin() {
        let db = Database::in_memory().unwrap();
        let (project, tm_id) = tm_project(&db);

        add_tu(&db, tm_id, "だいすき", (Some("miyako"), Some("p3-yandere")));
        for i in 0..20 {
            add_tu(&db, tm_id, &format!("noise {}", i), (None, None));
        }

        let scope = VoiceScope::new("miyako", "p3-yandere");
        let examples = few_shot_examples(&db, &project, &scope, "だいすき", Some(3)).unwrap();
        assert_eq!(examples.len(), 1, "one in-voice example is the right answer");
        assert_eq!(examples[0].source, "だいすき");
    }

    #[test]
    fn few_shot_prefers_the_exact_phase_and_ranks_by_similarity() {
        let db = Database::in_memory().unwrap();
        let (project, tm_id) = tm_project(&db);

        add_tu(&db, tm_id, "the sun is bright today", (Some("miyako"), Some("p3-yandere")));
        add_tu(&db, tm_id, "the sun is bright todau", (Some("miyako"), Some("p3-yandere")));
        add_tu(&db, tm_id, "utterly unrelated prose", (Some("miyako"), Some("p3-yandere")));
        add_tu(&db, tm_id, "the sun is bright today", (Some("miyako"), Some("p1-shy")));

        let scope = VoiceScope::new("miyako", "p3-yandere");
        let examples =
            few_shot_examples(&db, &project, &scope, "the sun is bright today", Some(2)).unwrap();

        assert_eq!(examples.len(), 2);
        assert_eq!(examples[0].source, "the sun is bright today");
        assert_eq!(examples[1].source, "the sun is bright todau");
        // The other phase is not in scope and was not consulted.
        assert!(examples
            .iter()
            .all(|tu| tu.voice_phase_key.as_deref() == Some("p3-yandere")));
    }

    #[test]
    fn few_shot_crosses_phases_only_when_allowed_and_still_never_goes_neutral() {
        let db = Database::in_memory().unwrap();
        let (mut project, tm_id) = tm_project(&db);

        add_tu(&db, tm_id, "in phase three", (Some("miyako"), Some("p3-yandere")));
        add_tu(&db, tm_id, "in phase one", (Some("miyako"), Some("p1-shy")));
        add_tu(&db, tm_id, "neutral line", (None, None));

        let scope = VoiceScope::new("miyako", "p3-yandere");

        let strict = few_shot_examples(&db, &project, &scope, "in phase", Some(3)).unwrap();
        assert_eq!(strict.len(), 1);

        project.settings.voice.allow_cross_phase_examples = true;
        let relaxed = few_shot_examples(&db, &project, &scope, "in phase", Some(3)).unwrap();
        assert_eq!(relaxed.len(), 2, "the same character's other phase is allowed");
        assert!(
            relaxed.iter().all(|tu| tu.voice_character_key.is_some()),
            "cross-phase fallback must not reach unscoped TUs"
        );
    }

    #[test]
    fn few_shot_is_capped_by_the_configured_count_and_needs_a_character() {
        let db = Database::in_memory().unwrap();
        let (mut project, tm_id) = tm_project(&db);

        for i in 0..10 {
            add_tu(&db, tm_id, &format!("line {}", i), (Some("miyako"), Some("p3-yandere")));
        }
        let scope = VoiceScope::new("miyako", "p3-yandere");

        // few_shot_count is 3, so asking for 10 still yields 3.
        assert_eq!(
            few_shot_examples(&db, &project, &scope, "line 1", Some(10))
                .unwrap()
                .len(),
            3
        );
        // No explicit n means "the configured count".
        assert_eq!(
            few_shot_examples(&db, &project, &scope, "line 1", None)
                .unwrap()
                .len(),
            3
        );
        // A scope with no character has no voice to exemplify.
        assert!(
            few_shot_examples(&db, &project, &VoiceScope::none(), "line 1", None)
                .unwrap()
                .is_empty()
        );

        project.settings.voice.few_shot_count = 0;
        assert!(few_shot_examples(&db, &project, &scope, "line 1", None)
            .unwrap()
            .is_empty());
    }
}
