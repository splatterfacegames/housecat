// Voice model types — characters, narrative phases, aliases and phase boundaries.
//
// These mirror the Rust structs in `housecat_core::models::character`,
// `::sillytavern` and the result types of `housecat_core::services::voice`.
// None of those carry `rename_all`, so every field below is snake_case and is
// used verbatim across the IPC boundary. Do not introduce camelCase here.
//
// The one rule this model exists to enforce: **a phase boundary is never
// inferred.** Nothing in the frontend may derive a boundary from segment text,
// and `decided_by` records who did decide, so an agent-marked boundary can be
// rendered distinctly and confirmed by a human.

// =============================================================================
// Enums
// =============================================================================

/** Who decided a phase boundary. Agent-marked boundaries are reviewable. */
export type DecidedBy = 'human' | 'agent';

/** Format of the raw card JSON stored verbatim on a phase. */
export type CardFormat = 'sillytavern_v2' | 'sillytavern_v3' | 'housecat';

// =============================================================================
// Voice spec (distilled card)
// =============================================================================

/** One example dialogue line in a character's voice. */
export interface ExampleLine {
  speaker: string;
  text: string;
}

/**
 * The distilled description of a phase's voice — a strict superset of the
 * legacy file-card voice profile.
 */
export interface VoiceSpec {
  formality: string;
  speech_patterns: string;
  pronouns: string;
  sentence_endings: string;
  notes: string;
  vocabulary_notes: string;
  summary: string;
  personality: string;
  scenario: string;
  tags: string[];
  example_lines: ExampleLine[];
  extra: Record<string, string>;
}

/** An empty voice spec, for editors that need a starting value. */
export const EMPTY_VOICE_SPEC: VoiceSpec = {
  formality: '',
  speech_patterns: '',
  pronouns: '',
  sentence_endings: '',
  notes: '',
  vocabulary_notes: '',
  summary: '',
  personality: '',
  scenario: '',
  tags: [],
  example_lines: [],
  extra: {},
};

// =============================================================================
// Records
// =============================================================================

/**
 * A character in the library. Characters are library-global and linked into
 * projects, so a voice stays reusable in a sequel.
 */
export interface Character {
  id: string;
  /** Portable slug written into `translation_units.voice_character_key`. */
  key: string;
  name: string;
  series: string | null;
  description: string | null;
  /** True for stand-ins such as `???`, rebindable in bulk after the reveal. */
  is_placeholder: boolean;
  /** Phase applied when no boundary covers a segment. */
  default_phase_id: string | null;
  notes: string | null;
  created_at: string;
  updated_at: string;
}

/**
 * A narrative phase of a character — the unit that actually carries voice.
 * "Miyako, act 1" and "Miyako, act 3" are deliberately not interchangeable.
 */
export interface CharacterPhase {
  id: string;
  character_id: string;
  /** Portable slug written into `translation_units.voice_phase_key`. */
  key: string;
  /** Narrative order, 0-based. Advisory: sort by (phase_index, name). */
  phase_index: number;
  name: string;
  description: string | null;
  card_format: CardFormat | null;
  /** The imported card, verbatim. Never rewritten. */
  card_json: string | null;
  voice_spec: VoiceSpec | null;
  example_segment_ids: string[];
  legacy_file_id: string | null;
  created_at: string;
  updated_at: string;
}

/** A speaker tag that resolves to a character. Null project = global. */
export interface CharacterAlias {
  id: string;
  character_id: string;
  project_id: string | null;
  /** The tag exactly as authored — the evidence, never rewritten. */
  alias: string;
  alias_normalized: string;
  created_at: string;
}

/**
 * The one authoritative record of where a narrative phase begins.
 *
 * Applies from `from_idx` onward until the next boundary for the same
 * character in the same file. Never inferred.
 */
export interface PhaseBoundary {
  id: string;
  project_id: string;
  file_id: string;
  character_id: string;
  phase_id: string;
  /** Segment ordinal within the file where the phase starts. */
  from_idx: number;
  /** Anchor at authoring time; may dangle after a reimport. */
  from_segment_id: string | null;
  /** Why this boundary exists — the audit trail. */
  note: string | null;
  decided_by: DecidedBy;
  created_at: string;
}

/** A character linked into a project. */
export interface ProjectCharacter {
  project_id: string;
  character_id: string;
  default_phase_id: string | null;
}

/** An unresolved speaker tag and how often it occurs — the work queue. */
export interface UnattributedSpeaker {
  speaker_raw: string;
  count: number;
}

// =============================================================================
// Anchor health
// =============================================================================

/**
 * Whether a boundary's anchor segment can still be found, and therefore
 * whether the boundary can be materialized at all. Computed on every read, so
 * it can never go stale.
 */
export type AnchorStatus =
  | {
      status: 'anchored';
      /** The ordinal actually used — the anchor's *current* index. */
      effective_idx: number;
      /** True when the anchor has moved since the boundary was marked. */
      drifted: boolean;
    }
  | {
      status: 'unanchored';
      /** The recorded ordinal, used as-is because there is nothing to verify. */
      effective_idx: number;
    }
  | {
      /**
       * An anchor was recorded and the segment is gone. The boundary is
       * excluded from materialization until a human re-marks it.
       */
      status: 'needs_reanchor';
    };

/** The ordinal the boundary takes effect at, or null when it must be skipped. */
export function effectiveIdx(anchor: AnchorStatus): number | null {
  return anchor.status === 'needs_reanchor' ? null : anchor.effective_idx;
}

/** A boundary together with the health of its anchor. */
export interface BoundaryStatus {
  boundary: PhaseBoundary;
  anchor: AnchorStatus;
}

// =============================================================================
// Service results
// =============================================================================

/**
 * The outcome of marking a boundary — the blast radius, reported in full.
 * The UI shows this verbatim; it never computes a range of its own.
 */
export interface BoundaryResult {
  boundary_id: string;
  /** First segment ordinal this boundary governs (inclusive). */
  from_idx: number;
  /** Last segment ordinal this boundary governs (inclusive). */
  to_idx: number;
  /** Segments whose stored phase this call actually changed. */
  segments_restamped: number;
  /** Segments of this character governed by this boundary, changed or not. */
  segments_in_range: number;
  /** Segments changed anywhere in the file by the re-materialization. */
  segments_changed_in_file: number;
  anchor: AnchorStatus;
}

/** The outcome of clearing a boundary. */
export interface ClearBoundaryResult {
  boundary_id: string;
  /** False when there was no such boundary; nothing was changed. */
  existed: boolean;
  segments_restamped: number;
}

/** The outcome of a re-materialization pass. */
export interface MaterializeResult {
  files: number;
  segments_examined: number;
  segments_restamped: number;
  /** Segments left alone because a human had set their phase by hand. */
  manual_preserved: number;
  /** Boundaries skipped because their anchor could not be found. */
  boundaries_needing_reanchor: string[];
}

/** The outcome of an alias-resolution pass. */
export interface ResolveSpeakersResult {
  segments_resolved: number;
  tags_resolved: number;
  /** Tags still unresolved, with counts. Never becomes a new character. */
  unresolved: UnattributedSpeaker[];
}

/** What a SillyTavern card import produced. */
export interface ImportedCardResult {
  character: Character;
  phase: CharacterPhase;
  /** Whether the character was created rather than reused. */
  created_character: boolean;
}

// =============================================================================
// Display helpers
// =============================================================================

/** Sort phases into narrative order. Ordering is advisory, so name breaks ties. */
export function sortPhases(phases: CharacterPhase[]): CharacterPhase[] {
  return [...phases].sort(
    (a, b) => a.phase_index - b.phase_index || a.name.localeCompare(b.name)
  );
}

/**
 * The label used wherever a boundary is announced, e.g.
 * `Miyako → Phase 3 "Yandere" (segment 412)`.
 *
 * `oneBasedSegment` is the ordinal as the translator sees it in the grid.
 */
export function boundaryLabel(
  characterName: string,
  phase: Pick<CharacterPhase, 'phase_index' | 'name'> | null,
  oneBasedSegment: number | null
): string {
  const phasePart = phase
    ? `Phase ${phase.phase_index + 1} "${phase.name}"`
    : 'unknown phase';
  const segmentPart = oneBasedSegment === null ? '' : ` (segment ${oneBasedSegment})`;
  return `${characterName} → ${phasePart}${segmentPart}`;
}
