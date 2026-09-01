// HouseCat TypeScript Types
// These types mirror the Rust models for type-safe IPC communication

export * from './project';
export * from './segment';
export type { TranslationMemory, TranslationUnit, TmMatch, TmType, TmSourceType, DiffResult, DiffChunk, TuMetadata, TmLookupContext } from './tm';
export * from './glossary';
export * from './qa';
export * from './character';
export * from './git';
export type { AppSettings, Theme, MtSettings, MtProvider, DeepLSettings, OpenAISettings, OllamaSettings, KeyboardShortcuts } from './settings';
export type { TranslationRequest, GlossaryHint, TranslationResponse, MtUsageStats } from './mt';
