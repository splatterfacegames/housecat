// HouseCat TypeScript Types
// These types mirror the Rust models for type-safe IPC communication

export * from './project';
export * from './segment';
export type { TranslationMemory, TranslationUnit, TmMatch, TmType, TmSourceType, DiffResult, DiffChunk, TuMetadata, TmLookupContext, VoiceScope, VoiceCompat } from './tm';
export * from './glossary';
export * from './qa';
export * from './git';
export type { AppSettings, Theme, MtSettings, MtProvider, DeepLSettings, OpenAISettings, OllamaSettings, LmStudioSettings, OpenAICompatibleSettings, OpenAICompatModel, OpenAICompatDetectionResult, KeyboardShortcuts } from './settings';
export type { TranslationRequest, GlossaryHint, TranslationResponse, MtUsageStats } from './mt';
export type { SegmentRevision, RevisionDiff, RevisionSourceType } from './revision';
export type { ChatMessage, ChatSession, ChatContext, ChatRole, QuickActionType, QuickAction, ChatModel } from './chat';
export type { TranslationPrompt, ModelTarget, CreatePromptInput, UpdatePromptInput } from './prompt';
export { TEMPLATE_PLACEHOLDERS, MODEL_TARGET_LABELS } from './prompt';
export type { CharacterCard, CharacterCardGroup, VoiceProfile, CreateCharacterCardInput, UpdateCharacterCardInput } from './characterCard';
export type {
  DecidedBy,
  CardFormat,
  ExampleLine,
  VoiceSpec,
  Character,
  CharacterPhase,
  CharacterAlias,
  PhaseBoundary,
  ProjectCharacter,
  UnattributedSpeaker,
  AnchorStatus,
  BoundaryStatus,
  BoundaryResult,
  ClearBoundaryResult,
  MaterializeResult,
  ResolveSpeakersResult,
  ImportedCardResult,
} from './voice';
export { EMPTY_VOICE_SPEC, effectiveIdx, sortPhases, boundaryLabel } from './voice';
export type { ProjectContext } from './projectContext';
export { DEFAULT_PROJECT_CONTEXT, GENRE_SUGGESTIONS, AUDIENCE_SUGGESTIONS } from './projectContext';
