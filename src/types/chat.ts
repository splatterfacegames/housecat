/**
 * Chat Types
 *
 * Types for the LLM chat interface used for translation refinement,
 * prompt crafting, character voice analysis, and terminology suggestions.
 */

/** Role of a message in the chat */
export type ChatRole = 'user' | 'assistant' | 'system';

/** A single chat message */
export interface ChatMessage {
  /** Unique identifier for the message */
  id: string;
  /** Role of the message sender */
  role: ChatRole;
  /** Content of the message */
  content: string;
  /** Timestamp when the message was created */
  timestamp: string;
  /** Whether this message is currently being streamed */
  isStreaming?: boolean;
}

/** Context for a chat session */
export interface ChatContext {
  /** Segment IDs that are in context for this chat */
  segmentIds?: string[];
  /** Character card ID if analyzing character voice */
  characterCardId?: string;
  /** Project ID for project-specific context */
  projectId?: string;
  /** Source language */
  sourceLang?: string;
  /** Target language */
  targetLang?: string;
}

/** A chat session containing messages and context */
export interface ChatSession {
  /** Unique identifier for the session */
  id: string;
  /** Display name for the session */
  name: string;
  /** Messages in this session */
  messages: ChatMessage[];
  /** Context for this session (undefined when cleared) */
  context?: ChatContext | undefined;
  /** Model used for this session */
  model: string;
  /** When the session was created */
  createdAt: string;
  /** When the session was last updated */
  updatedAt: string;
}

/** Quick action types for the chat interface */
export type QuickActionType =
  | 'analyze_segments'
  | 'suggest_prompt'
  | 'explain_translation'
  | 'analyze_character'
  | 'suggest_terminology';

/** Quick action configuration */
export interface QuickAction {
  type: QuickActionType;
  label: string;
  icon: string;
  promptTemplate: string;
}

/** Available models for chat */
export interface ChatModel {
  id: string;
  name: string;
  description?: string;
}
