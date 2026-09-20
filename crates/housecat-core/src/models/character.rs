//! Character, phase and voice-scope models.
//!
//! These are the data-model half of Milestone B. The database schema that backs
//! them lives in `db/schema.rs`; the repositories that read and write them are
//! added in a later step.
//!
//! The single most important item in this module is [`VoiceScope::compare`]. It
//! is the *only* place in the codebase permitted to decide whether a stored
//! translation unit is in voice for a given segment. It is a pure function with
//! no database dependency so the rule can be read, reviewed and tested in one
//! place.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use ts_rs::TS;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::sillytavern::VoiceSpec;

// ============================================================
// Enums
// ============================================================

/// Who decided a phase boundary.
///
/// Recorded so that agent-marked boundaries can be rendered distinctly and
/// confirmed by a human; see risk 9 of the milestone plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecidedBy {
    /// A human explicitly marked the boundary.
    Human,
    /// An agent proposed the boundary; it is reversible and reviewable.
    Agent,
}

impl Default for DecidedBy {
    fn default() -> Self {
        Self::Human
    }
}

impl DecidedBy {
    /// Database representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
        }
    }

    /// Parse the database representation. Unknown values yield `None` rather
    /// than a guess.
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "human" => Some(Self::Human),
            "agent" => Some(Self::Agent),
            _ => None,
        }
    }
}

/// How a segment's speaker was attributed (`segments.speaker_source`).
///
/// The schema deliberately carries no `CHECK` constraint for this column
/// (an `ADD COLUMN ... CHECK` is not validated against existing rows), so the
/// enum is the enforcement point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AttributionSource {
    /// The file format carried an explicit speaker tag (e.g. VTT `<v Name>`).
    Parser,
    /// A `character_aliases` row resolved the raw tag to a character.
    Alias,
    /// A human set it in the editor.
    Manual,
}

impl AttributionSource {
    /// Database representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Parser => "parser",
            Self::Alias => "alias",
            Self::Manual => "manual",
        }
    }

    /// Parse the database representation. Unknown values yield `None`.
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "parser" => Some(Self::Parser),
            "alias" => Some(Self::Alias),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

/// How a segment's phase was determined (`segments.phase_source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PhaseSource {
    /// Materialised from an explicit `character_phase_boundaries` row.
    Boundary,
    /// The character's default phase applied because no boundary covers it.
    Default,
    /// A human set it on this individual segment.
    Manual,
}

impl PhaseSource {
    /// Database representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Boundary => "boundary",
            Self::Default => "default",
            Self::Manual => "manual",
        }
    }

    /// Parse the database representation. Unknown values yield `None`.
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "boundary" => Some(Self::Boundary),
            "default" => Some(Self::Default),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

/// Format of the raw card JSON stored verbatim on a phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardFormat {
    /// SillyTavern character card V2 (`chara_card_v2`).
    SillytavernV2,
    /// SillyTavern character card V3 (`chara_card_v3`).
    SillytavernV3,
    /// HouseCat's own `.housecat/characters/*.json` file card.
    Housecat,
}

impl CardFormat {
    /// Database representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SillytavernV2 => "sillytavern_v2",
            Self::SillytavernV3 => "sillytavern_v3",
            Self::Housecat => "housecat",
        }
    }

    /// Parse the database representation. Unknown values yield `None`.
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "sillytavern_v2" => Some(Self::SillytavernV2),
            "sillytavern_v3" => Some(Self::SillytavernV3),
            "housecat" => Some(Self::Housecat),
            _ => None,
        }
    }
}

// ============================================================
// Records
// ============================================================

/// A character in the library.
///
/// Characters are library-global and linked to projects through
/// `project_characters`, so a character's voice memory in the Master TM stays
/// reusable in a sequel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    /// Unique identifier.
    pub id: Uuid,
    /// Portable slug, stable across databases, e.g. `"tokimeki-4/miyako"`.
    ///
    /// This is what gets written into `translation_units.voice_character_key`.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Work the character belongs to, if any.
    #[serde(default)]
    pub series: Option<String>,
    /// Free-text description.
    #[serde(default)]
    pub description: Option<String>,
    /// True for stand-ins such as `???`, `Voice`, `Crowd`, which exist to be
    /// rebound in bulk once the reveal lands.
    #[serde(default)]
    pub is_placeholder: bool,
    /// Phase applied when no boundary covers a segment.
    #[serde(default)]
    pub default_phase_id: Option<Uuid>,
    /// Translator notes.
    #[serde(default)]
    pub notes: Option<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp.
    pub updated_at: DateTime<Utc>,
}

impl Character {
    /// Create a new character with the given portable key and display name.
    pub fn new(key: String, name: String) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            key,
            name,
            series: None,
            description: None,
            is_placeholder: false,
            default_phase_id: None,
            notes: None,
            created_at: now,
            updated_at: now,
        }
    }
}

/// A narrative phase of a character — the unit that actually carries voice.
///
/// "Miyako, act 1" and "Miyako, act 3" are two phases of one character and are
/// deliberately *not* interchangeable for exact matching.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterPhase {
    /// Unique identifier.
    pub id: Uuid,
    /// Owning character.
    pub character_id: Uuid,
    /// Portable slug, unique per character, e.g. `"p3-yandere"`.
    ///
    /// This is what gets written into `translation_units.voice_phase_key`.
    pub key: String,
    /// Narrative order, 0-based. Advisory only: there is no uniqueness
    /// constraint, so reordering never needs a transient collision.
    pub phase_index: i32,
    /// Display name.
    pub name: String,
    /// Free-text description.
    #[serde(default)]
    pub description: Option<String>,
    /// Format of [`Self::card_json`], if a card was imported.
    #[serde(default)]
    pub card_format: Option<CardFormat>,
    /// The imported card, verbatim. Never rewritten, so an import can always be
    /// re-distilled or exported unchanged.
    #[serde(default)]
    pub card_json: Option<String>,
    /// Distilled spec actually used for prompting.
    #[serde(default)]
    pub voice_spec: Option<VoiceSpec>,
    /// Segment ids kept as hand-picked exemplars of this voice.
    #[serde(default)]
    pub example_segment_ids: Vec<String>,
    /// Short id from `.housecat/characters`, retained so a legacy file card can
    /// be remapped instead of duplicated on re-ingest.
    #[serde(default)]
    pub legacy_file_id: Option<String>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp.
    pub updated_at: DateTime<Utc>,
}

impl CharacterPhase {
    /// Create a new phase for a character.
    pub fn new(character_id: Uuid, key: String, name: String, phase_index: i32) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            character_id,
            key,
            phase_index,
            name,
            description: None,
            card_format: None,
            card_json: None,
            voice_spec: None,
            example_segment_ids: Vec::new(),
            legacy_file_id: None,
            created_at: now,
            updated_at: now,
        }
    }
}

/// A speaker tag that resolves to a character.
///
/// `project_id` of `None` means the alias applies in every project. A unique
/// index on `(IFNULL(project_id, ''), alias_normalized)` guarantees one tag
/// resolves to at most one character.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterAlias {
    /// Unique identifier.
    pub id: Uuid,
    /// Character this alias resolves to.
    pub character_id: Uuid,
    /// Project the alias is scoped to; `None` means global.
    #[serde(default)]
    pub project_id: Option<Uuid>,
    /// The tag exactly as authored — the evidence, never rewritten.
    pub alias: String,
    /// NFC + lowercase + whitespace-collapsed form used for lookup.
    pub alias_normalized: String,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
}

impl CharacterAlias {
    /// Create an alias, deriving the normalized form from `alias`.
    pub fn new(character_id: Uuid, project_id: Option<Uuid>, alias: String) -> Self {
        let alias_normalized = normalize_alias(&alias);
        Self {
            id: Uuid::new_v4(),
            character_id,
            project_id,
            alias,
            alias_normalized,
            created_at: Utc::now(),
        }
    }
}

/// Normalize a speaker tag for alias lookup: NFC, lowercased, whitespace
/// collapsed and trimmed.
///
/// This must stay identical to whatever is written into
/// `character_aliases.alias_normalized`, because the unique index is built on
/// that column.
pub fn normalize_alias(alias: &str) -> String {
    use unicode_normalization::UnicodeNormalization;

    alias
        .nfc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The one authoritative record of where a narrative phase begins.
///
/// **Never inferred.** Nothing in the codebase derives a boundary from segment
/// text; a boundary always requires an explicit phase and an anchor chosen by
/// whoever marked it. A boundary applies from `from_idx` onward until the next
/// boundary for the same character in the same file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseBoundary {
    /// Unique identifier.
    pub id: Uuid,
    /// Project the boundary belongs to.
    pub project_id: Uuid,
    /// File the boundary applies within.
    pub file_id: Uuid,
    /// Character whose phase changes here.
    pub character_id: Uuid,
    /// Phase that takes effect from [`Self::from_idx`] onward.
    pub phase_id: Uuid,
    /// Segment ordinal within the file where the phase starts.
    pub from_idx: u32,
    /// Anchor segment at authoring time. May dangle after a reimport, which is
    /// why re-anchoring is explicit rather than silent (risk 8).
    #[serde(default)]
    pub from_segment_id: Option<Uuid>,
    /// Why this boundary exists — the audit trail.
    #[serde(default)]
    pub note: Option<String>,
    /// Whether a human or an agent marked it.
    #[serde(default)]
    pub decided_by: DecidedBy,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
}

impl PhaseBoundary {
    /// Create a boundary. Every field that makes the boundary meaningful is a
    /// required argument on purpose: there is no constructor that can produce a
    /// boundary without an explicit phase and anchor index.
    pub fn new(
        project_id: Uuid,
        file_id: Uuid,
        character_id: Uuid,
        phase_id: Uuid,
        from_idx: u32,
        decided_by: DecidedBy,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            project_id,
            file_id,
            character_id,
            phase_id,
            from_idx,
            from_segment_id: None,
            note: None,
            decided_by,
            created_at: Utc::now(),
        }
    }
}

/// A character linked into a project, optionally with a project-specific
/// default phase.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectCharacter {
    /// Project id.
    pub project_id: Uuid,
    /// Character id.
    pub character_id: Uuid,
    /// Default phase within this project, overriding the character's own.
    #[serde(default)]
    pub default_phase_id: Option<Uuid>,
}

/// An unresolved speaker tag and how often it occurs — the "12 unattributed
/// speaker tags" work queue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnattributedSpeaker {
    /// The raw tag as it appeared in the file.
    pub speaker_raw: String,
    /// Number of segments carrying it.
    pub count: u32,
}

// ============================================================
// Voice scope — the matching rule
// ============================================================

/// The voice identity of either a lookup query or a stored translation unit,
/// expressed in the same portable text keys that TUs carry.
///
/// TUs store text keys rather than foreign keys deliberately: a TU outlives any
/// project's character rows, and an `ON DELETE SET NULL` would silently convert
/// scoped TUs into unscoped ones — which would then become 100%-eligible
/// everywhere, exactly the failure this feature exists to prevent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VoiceScope {
    /// `characters.key`, or `None` when nothing is attributed.
    #[serde(default)]
    pub character_key: Option<String>,
    /// `character_phases.key`, or `None` when no phase is known.
    #[serde(default)]
    pub phase_key: Option<String>,
}

impl VoiceScope {
    /// The scope carried by legacy data: no character, no phase.
    pub fn none() -> Self {
        Self::default()
    }

    /// A scope with a character but no phase.
    pub fn character(character_key: impl Into<String>) -> Self {
        Self {
            character_key: Some(character_key.into()),
            phase_key: None,
        }
    }

    /// A fully specified scope.
    pub fn new(character_key: impl Into<String>, phase_key: impl Into<String>) -> Self {
        Self {
            character_key: Some(character_key.into()),
            phase_key: Some(phase_key.into()),
        }
    }

    /// True when neither a character nor a phase is set — i.e. voice-neutral.
    pub fn is_empty(&self) -> bool {
        self.character_key.is_none() && self.phase_key.is_none()
    }

    /// Decide how a stored TU's scope relates to the scope of the segment being
    /// looked up.
    ///
    /// This is the whole voice-scoping rule. Nothing else in the codebase may
    /// make this judgement.
    ///
    /// | Condition | Result |
    /// |---|---|
    /// | `tu` has neither key | [`VoiceCompat::Unscoped`] — the TU is voice-neutral |
    /// | `query` has no character | [`VoiceCompat::Unscoped`] — the segment has no speaker |
    /// | characters equal, phases equal | [`VoiceCompat::InScope`] |
    /// | characters equal, either phase `None` | [`VoiceCompat::PhaseUnconfirmed`] |
    /// | otherwise | [`VoiceCompat::OutOfScope`] |
    ///
    /// The rows are evaluated in the order above, so the first two rows are the
    /// backward-compatibility guarantees: every pre-existing TU has NULL voice
    /// keys and every pre-existing segment has a NULL speaker, so one of them
    /// always fires and the result is never `OutOfScope`. Only `OutOfScope`
    /// demotes a match, so legacy data behaves exactly as it did before.
    pub fn compare(query: &VoiceScope, tu: &VoiceScope) -> VoiceCompat {
        // Row 1: a voice-neutral TU is usable by anyone.
        if tu.is_empty() {
            return VoiceCompat::Unscoped;
        }

        // Row 2: a segment with no speaker has no voice to violate.
        let Some(query_character) = query.character_key.as_deref() else {
            return VoiceCompat::Unscoped;
        };

        let characters_equal = tu.character_key.as_deref() == Some(query_character);
        if !characters_equal {
            // Row 5 (first half): a different character is out of voice.
            return VoiceCompat::OutOfScope;
        }

        // Row 3: same character, same phase (including both phases absent).
        if query.phase_key == tu.phase_key {
            return VoiceCompat::InScope;
        }

        // Row 4: same character, but one side does not claim a phase.
        if query.phase_key.is_none() || tu.phase_key.is_none() {
            return VoiceCompat::PhaseUnconfirmed;
        }

        // Row 5 (second half): same character, two different named phases.
        VoiceCompat::OutOfScope
    }
}

/// The verdict of [`VoiceScope::compare`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceCompat {
    /// Same character, same phase.
    InScope,
    /// Same character, but at least one side does not claim a phase.
    PhaseUnconfirmed,
    /// Voice does not apply: the TU is voice-neutral, or the segment has no
    /// speaker. This is the verdict for all legacy data.
    Unscoped,
    /// A different character, or a different named phase of the same character.
    /// The only verdict that demotes an exact match.
    OutOfScope,
}

impl VoiceCompat {
    /// Whether a 100% exact match must be demoted to
    /// [`crate::models::TmMatchType::ExactOutOfVoice`].
    ///
    /// Only [`VoiceCompat::OutOfScope`] demotes. A demoted match is still
    /// shown — the translator must see that the words match; it just must not
    /// auto-apply.
    pub fn demotes_exact(&self) -> bool {
        matches!(self, Self::OutOfScope)
    }

    /// Rank used only to break ties between candidates with equal scores:
    /// in-scope before unscoped before out-of-scope. It never changes a score.
    pub fn tiebreak_rank(&self) -> u8 {
        match self {
            Self::InScope => 0,
            Self::PhaseUnconfirmed => 1,
            Self::Unscoped => 2,
            Self::OutOfScope => 3,
        }
    }
}

/// Voice-related project settings.
///
/// [`VoiceSettings::enabled`] defaults to `false`; while it is false the engine
/// skips scope resolution entirely and never issues a scope query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSettings {
    /// Master switch. Off by default so existing projects are untouched.
    #[serde(default)]
    pub enabled: bool,
    /// Subtracted from 100 when an exact match is out of voice (85 by default).
    #[serde(default = "default_out_of_scope_penalty")]
    pub out_of_scope_penalty: u8,
    /// How many few-shot examples to retrieve for prompting.
    #[serde(default = "default_few_shot_count")]
    pub few_shot_count: u8,
    /// Whether few-shot retrieval may fall back to other phases of the same
    /// character. It never falls back to unscoped TUs.
    #[serde(default)]
    pub allow_cross_phase_examples: bool,
}

fn default_out_of_scope_penalty() -> u8 {
    15
}

fn default_few_shot_count() -> u8 {
    3
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            out_of_scope_penalty: default_out_of_scope_penalty(),
            few_shot_count: default_few_shot_count(),
            allow_cross_phase_examples: false,
        }
    }
}

/// Character-scoped voice material handed to a prompt builder.
///
/// Present now so that later steps have a stable shape to fill; it holds no
/// behaviour.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VoiceContext {
    /// Portable scope keys this context was built for.
    pub scope: VoiceScope,
    /// Character display name.
    #[serde(default)]
    pub character_name: Option<String>,
    /// Phase display name.
    #[serde(default)]
    pub phase_name: Option<String>,
    /// Distilled voice spec for the phase.
    #[serde(default)]
    pub voice_spec: Option<VoiceSpec>,
    /// Retrieved few-shot examples, source/target pairs.
    #[serde(default)]
    pub examples: Vec<(String, String)>,
    /// Anything else a provider wants to carry.
    #[serde(default)]
    pub extra: HashMap<String, String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------------------------------------------------------
    // VoiceScope::compare — one test per row of the specification
    // table in MILESTONE-B-PLAN.md, in table order.
    // ---------------------------------------------------------

    /// Row 1. A TU with no voice keys is voice-neutral and must stay usable by
    /// every query, however specific that query is.
    #[test]
    fn voice_neutral_tu_is_unscoped_for_any_query() {
        let tu = VoiceScope::none();

        assert_eq!(
            VoiceScope::compare(&VoiceScope::none(), &tu),
            VoiceCompat::Unscoped
        );
        assert_eq!(
            VoiceScope::compare(&VoiceScope::character("miyako"), &tu),
            VoiceCompat::Unscoped
        );
        assert_eq!(
            VoiceScope::compare(&VoiceScope::new("miyako", "p3-yandere"), &tu),
            VoiceCompat::Unscoped
        );
    }

    /// Row 2. A segment with no attributed speaker has no voice to violate, so
    /// even a tightly scoped TU is merely unscoped for it — never demoted.
    #[test]
    fn query_without_speaker_treats_every_tu_as_unscoped() {
        let query = VoiceScope::none();

        assert_eq!(
            VoiceScope::compare(&query, &VoiceScope::new("miyako", "p1-shy")),
            VoiceCompat::Unscoped
        );
        assert_eq!(
            VoiceScope::compare(&query, &VoiceScope::character("kaoru")),
            VoiceCompat::Unscoped
        );
    }

    /// Row 3. The happy path: identical character and identical phase.
    #[test]
    fn same_character_and_same_phase_is_in_scope() {
        assert_eq!(
            VoiceScope::compare(
                &VoiceScope::new("miyako", "p3-yandere"),
                &VoiceScope::new("miyako", "p3-yandere"),
            ),
            VoiceCompat::InScope
        );
    }

    /// Row 4. Same character, but one side does not claim a phase. Not a
    /// conflict — the phase is simply unconfirmed, so the match is kept.
    #[test]
    fn same_character_with_a_missing_phase_is_phase_unconfirmed() {
        // TU knows its phase, query does not.
        assert_eq!(
            VoiceScope::compare(
                &VoiceScope::character("miyako"),
                &VoiceScope::new("miyako", "p3-yandere"),
            ),
            VoiceCompat::PhaseUnconfirmed
        );
        // Query knows its phase, TU does not.
        assert_eq!(
            VoiceScope::compare(
                &VoiceScope::new("miyako", "p3-yandere"),
                &VoiceScope::character("miyako"),
            ),
            VoiceCompat::PhaseUnconfirmed
        );
    }

    /// Row 5. The case the whole feature exists for: a different character, or
    /// a different named phase of the same character, is out of voice.
    #[test]
    fn different_character_or_different_phase_is_out_of_scope() {
        // Different character entirely.
        assert_eq!(
            VoiceScope::compare(
                &VoiceScope::new("miyako", "p3-yandere"),
                &VoiceScope::new("kaoru", "p3-yandere"),
            ),
            VoiceCompat::OutOfScope
        );
        // Same character, two different named phases — the Miyako case.
        assert_eq!(
            VoiceScope::compare(
                &VoiceScope::new("miyako", "p3-yandere"),
                &VoiceScope::new("miyako", "p1-shy"),
            ),
            VoiceCompat::OutOfScope
        );
        // Different character, and the query has no phase.
        assert_eq!(
            VoiceScope::compare(
                &VoiceScope::character("miyako"),
                &VoiceScope::character("kaoru"),
            ),
            VoiceCompat::OutOfScope
        );
    }

    // ---------------------------------------------------------
    // Backward compatibility — the two data guarantees
    // ---------------------------------------------------------

    /// Backward-compatibility guarantee 1 (data). Every translation unit that
    /// existed before migration 5 has NULL voice keys, so row 1 always fires
    /// and such a TU can never be demoted, whatever the segment's voice.
    #[test]
    fn backward_compat_legacy_tu_with_null_voice_keys_is_never_demoted() {
        let legacy_tu = VoiceScope::none();

        for query in [
            VoiceScope::none(),
            VoiceScope::character("miyako"),
            VoiceScope::new("miyako", "p3-yandere"),
            VoiceScope::new("kaoru", "p1-shy"),
        ] {
            let verdict = VoiceScope::compare(&query, &legacy_tu);
            assert_eq!(verdict, VoiceCompat::Unscoped);
            assert!(!verdict.demotes_exact());
        }
    }

    /// Backward-compatibility guarantee 2 (data). Every segment that existed
    /// before migration 5 has a NULL speaker, so row 2 always fires and no TU
    /// can be demoted for it, however tightly that TU is scoped.
    #[test]
    fn backward_compat_legacy_segment_without_speaker_never_demotes_a_tu() {
        let legacy_query = VoiceScope::none();

        for tu in [
            VoiceScope::none(),
            VoiceScope::character("miyako"),
            VoiceScope::new("miyako", "p3-yandere"),
            VoiceScope::new("kaoru", "p1-shy"),
        ] {
            let verdict = VoiceScope::compare(&legacy_query, &tu);
            assert_eq!(verdict, VoiceCompat::Unscoped);
            assert!(!verdict.demotes_exact());
        }
    }

    // ---------------------------------------------------------
    // Consequences of the verdict
    // ---------------------------------------------------------

    /// Only an outright voice conflict may demote a 100% match. If this ever
    /// widens, existing projects start losing exact matches.
    #[test]
    fn only_out_of_scope_demotes_an_exact_match() {
        assert!(!VoiceCompat::InScope.demotes_exact());
        assert!(!VoiceCompat::PhaseUnconfirmed.demotes_exact());
        assert!(!VoiceCompat::Unscoped.demotes_exact());
        assert!(VoiceCompat::OutOfScope.demotes_exact());
    }

    /// The tiebreak orders equal-scoring candidates in-scope first and
    /// out-of-scope last. It exists only to order ties; it never rescores.
    #[test]
    fn tiebreak_ranks_in_scope_before_unscoped_before_out_of_scope() {
        assert!(VoiceCompat::InScope.tiebreak_rank() < VoiceCompat::PhaseUnconfirmed.tiebreak_rank());
        assert!(
            VoiceCompat::PhaseUnconfirmed.tiebreak_rank() < VoiceCompat::Unscoped.tiebreak_rank()
        );
        assert!(VoiceCompat::Unscoped.tiebreak_rank() < VoiceCompat::OutOfScope.tiebreak_rank());
    }

    /// Table order matters where rows 3 and 4 overlap: same character with
    /// neither side claiming a phase satisfies both "phases equal" and "either
    /// phase None". Row 3 is listed first, so the verdict is `InScope`.
    #[test]
    fn same_character_with_no_phase_on_either_side_resolves_in_scope_by_table_order() {
        assert_eq!(
            VoiceScope::compare(
                &VoiceScope::character("miyako"),
                &VoiceScope::character("miyako"),
            ),
            VoiceCompat::InScope
        );
    }

    /// A TU carrying a phase but no character is malformed; it must not be
    /// mistaken for voice-neutral, because that would make it 100%-eligible
    /// everywhere.
    #[test]
    fn tu_with_a_phase_but_no_character_is_not_treated_as_voice_neutral() {
        let malformed_tu = VoiceScope {
            character_key: None,
            phase_key: Some("p3-yandere".to_string()),
        };
        assert_eq!(
            VoiceScope::compare(&VoiceScope::new("miyako", "p3-yandere"), &malformed_tu),
            VoiceCompat::OutOfScope
        );
    }

    /// The comparison must not be accidentally symmetric-blind: swapping the
    /// arguments is a different question and both directions are exercised
    /// above, but a query-scoped/TU-neutral pair must stay `Unscoped`, not
    /// `PhaseUnconfirmed`.
    #[test]
    fn neutral_tu_wins_over_phase_unconfirmed_because_row_one_is_checked_first() {
        assert_eq!(
            VoiceScope::compare(&VoiceScope::character("miyako"), &VoiceScope::none()),
            VoiceCompat::Unscoped
        );
    }

    // ---------------------------------------------------------
    // Settings and helpers
    // ---------------------------------------------------------

    /// Voice must be inert until explicitly switched on.
    #[test]
    fn voice_settings_are_disabled_by_default() {
        let settings = VoiceSettings::default();
        assert!(!settings.enabled);
        assert_eq!(settings.out_of_scope_penalty, 15);
        assert!(!settings.allow_cross_phase_examples);
    }

    /// Settings persisted before Milestone B contain no `voice` key at all.
    #[test]
    fn voice_settings_deserialize_from_an_empty_object_as_disabled() {
        let settings: VoiceSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, VoiceSettings::default());
    }

    #[test]
    fn normalize_alias_folds_case_and_collapses_whitespace() {
        assert_eq!(normalize_alias("  Miyako   Amane "), "miyako amane");
        assert_eq!(normalize_alias("MIYAKO"), "miyako");
        assert_eq!(normalize_alias("宮子"), "宮子");
    }

    #[test]
    fn enum_db_strings_round_trip() {
        for v in [DecidedBy::Human, DecidedBy::Agent] {
            assert_eq!(DecidedBy::from_db_str(v.as_str()), Some(v));
        }
        for v in [
            AttributionSource::Parser,
            AttributionSource::Alias,
            AttributionSource::Manual,
        ] {
            assert_eq!(AttributionSource::from_db_str(v.as_str()), Some(v));
        }
        for v in [PhaseSource::Boundary, PhaseSource::Default, PhaseSource::Manual] {
            assert_eq!(PhaseSource::from_db_str(v.as_str()), Some(v));
        }
        for v in [
            CardFormat::SillytavernV2,
            CardFormat::SillytavernV3,
            CardFormat::Housecat,
        ] {
            assert_eq!(CardFormat::from_db_str(v.as_str()), Some(v));
        }
        assert_eq!(AttributionSource::from_db_str("guessed"), None);
    }
}
