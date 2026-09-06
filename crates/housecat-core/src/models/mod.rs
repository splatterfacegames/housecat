//! Data models for HouseCat
//!
//! This module contains all the core data structures used throughout the application.

pub mod project;
pub mod segment;
pub mod translation_unit;
pub mod glossary;
pub mod voice_profile;
pub mod language;
pub mod qa;
pub mod mt;
pub mod prompt;
pub mod character;
pub mod sillytavern;
pub mod operation;

// Re-export project types (excluding MtProviderConfig which is in mt module)
pub use project::{
    Project, ProjectSettings, MtProviderType, CustomField, CustomFieldType,
    ProjectStats, ProjectFile, FileFormat, FileStats, Client,
};
// Character / voice model (Milestone B)
pub use character::{
    AttributionSource, CardFormat, Character, CharacterAlias, CharacterPhase, DecidedBy,
    PhaseBoundary, PhaseSource, ProjectCharacter, UnattributedSpeaker, VoiceCompat, VoiceContext,
    VoiceScope, VoiceSettings, normalize_alias,
};
pub use sillytavern::{distill, CardData, CharacterCardV2, ExampleLine, VoiceSpec};
pub use operation::*;
// Use MtProviderConfig from mt module (it has more fields like priority, rate_limit)
pub use mt::MtProviderConfig;

pub use segment::*;
pub use translation_unit::*;
pub use glossary::*;
pub use voice_profile::*;
pub use language::*;
pub use qa::*;
pub use mt::{
    MtProvider, MtRequest, MtContext, MtFormality, GlossaryHint,
    MtResponse, DeepLSettings, OpenAISettings, OllamaSettings,
    MtBatchRequest, MtBatchResponse,
};
pub use prompt::{TranslationPrompt, PromptContext, PromptSummary};
