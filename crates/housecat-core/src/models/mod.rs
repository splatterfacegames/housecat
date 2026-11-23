//! Data models for HouseCat
//!
//! This module contains all the core data structures used throughout the application.

pub mod project;
pub mod segment;
pub mod translation_unit;
pub mod glossary;
pub mod voice_profile;
pub mod character_card;
pub mod character;
pub mod operation;
pub mod prompt;
pub mod sillytavern;
pub mod language;
pub mod qa;
pub mod mt;

// Re-export project types (excluding MtProviderConfig which is in mt module)
pub use project::{
    Project, ProjectSettings, MtProviderType, CustomField, CustomFieldType,
    ProjectStats, ProjectFile, FileFormat, FileStats, Client, SegmentationSettings,
};
// Character / voice model. Distinct from character_card above: a card is an
// imported payload, a character is an identity with ordered narrative phases.
pub use character::{
    AttributionSource, CardFormat, Character, CharacterAlias, CharacterPhase, DecidedBy,
    PhaseBoundary, PhaseSource, ProjectCharacter, UnattributedSpeaker, VoiceCompat, VoiceContext,
    VoiceScope, VoiceSettings, normalize_alias,
};
pub use sillytavern::{distill, CardData, CharacterCardV2, ExampleLine, VoiceSpec};
pub use prompt::{PromptContext, PromptSummary, TranslationPrompt};
pub use operation::*;

// Use MtProviderConfig from mt module (it has more fields like priority, rate_limit)
pub use mt::MtProviderConfig;

pub use segment::*;
pub use translation_unit::*;
pub use glossary::*;
pub use voice_profile::*;
pub use character_card::*;
pub use language::*;
pub use qa::*;
pub use mt::{
    MtProvider, MtRequest, MtContext, MtFormality, GlossaryHint,
    MtResponse,
};
pub mod batch_operation;

pub use batch_operation::*;

pub mod operation_v2;
pub use operation_v2::*;

pub mod variant;
pub use variant::*;
