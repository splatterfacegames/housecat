/**
 * Chat Store
 *
 * Manages chat sessions with LLMs for translation refinement,
 * prompt crafting, character voice analysis, and terminology suggestions.
 */

import { create } from 'zustand';
import { devtools, persist } from 'zustand/middleware';
import type { ChatMessage, ChatSession, ChatContext } from '../types/chat';
import { chatApi } from '../lib/chatApi';
import type { ChatProtocol } from '../lib/chatApi';

interface ChatState {
  // State
  sessions: ChatSession[];
  currentSessionId: string | null;
  isLoading: boolean;
  isStreaming: boolean;
  error: string | null;
  model: string;
  endpoint: string;
  protocol: ChatProtocol;
  apiKey: string;
  availableModels: Array<{ name: string; model: string }>;
  isConnected: boolean;

  // Computed
  currentSession: () => ChatSession | null;

  // Session actions
  createSession: (context?: ChatContext) => string;
  deleteSession: (sessionId: string) => void;
  setCurrentSession: (sessionId: string) => void;
  clearSession: (sessionId?: string) => void;
  renameSession: (sessionId: string, name: string) => void;

  // Message actions
  sendMessage: (content: string) => Promise<void>;
  sendMessageStreaming: (content: string) => Promise<void>;
  addSystemMessage: (content: string) => void;

  // Context actions
  setContext: (sessionId: string, context: ChatContext) => void;
  addSegmentToContext: (segmentId: string) => void;
  removeSegmentFromContext: (segmentId: string) => void;
  clearContext: () => void;

  // Settings
  setModel: (model: string) => void;
  setEndpoint: (endpoint: string) => void;
  setProtocol: (protocol: ChatProtocol) => void;
  setApiKey: (apiKey: string) => void;
  loadModels: () => Promise<void>;
  checkConnection: () => Promise<boolean>;

  // Utility
  clearError: () => void;
}

const DEFAULT_MODEL = '';
const DEFAULT_ENDPOINT = 'http://localhost:1234/v1';

export const useChatStore = create<ChatState>()(
  devtools(
    persist(
      (set, get) => ({
        // Initial state
        sessions: [],
        currentSessionId: null,
        isLoading: false,
        isStreaming: false,
        error: null,
        model: DEFAULT_MODEL,
        endpoint: DEFAULT_ENDPOINT,
        protocol: 'openai_compatible',
        apiKey: '',
        availableModels: [],
        isConnected: false,

        // Get current session
        currentSession: () => {
          const { sessions, currentSessionId } = get();
          return sessions.find(s => s.id === currentSessionId) || null;
        },

        // Create a new session
        createSession: (context?: ChatContext) => {
          const id = crypto.randomUUID();
          const now = new Date().toISOString();
          const sessionNumber = get().sessions.length + 1;

          const newSession: ChatSession = {
            id,
            name: `Chat ${sessionNumber}`,
            messages: [],
            model: get().model,
            createdAt: now,
            updatedAt: now,
          };

          // Only add context if it's defined
          if (context) {
            newSession.context = context;
          }

          set(state => ({
            sessions: [...state.sessions, newSession],
            currentSessionId: id,
          }));

          return id;
        },

        // Delete a session
        deleteSession: (sessionId: string) => {
          set(state => {
            const newSessions = state.sessions.filter(s => s.id !== sessionId);
            const newCurrentId = state.currentSessionId === sessionId
              ? (newSessions[0]?.id || null)
              : state.currentSessionId;

            return {
              sessions: newSessions,
              currentSessionId: newCurrentId,
            };
          });
        },

        // Set current session
        setCurrentSession: (sessionId: string) => {
          set({ currentSessionId: sessionId });
        },

        // Clear session messages
        clearSession: (sessionId?: string) => {
          const targetId = sessionId || get().currentSessionId;
          if (!targetId) return;

          set(state => ({
            sessions: state.sessions.map(s =>
              s.id === targetId
                ? { ...s, messages: [], updatedAt: new Date().toISOString() }
                : s
            ),
          }));
        },

        // Rename session
        renameSession: (sessionId: string, name: string) => {
          set(state => ({
            sessions: state.sessions.map(s =>
              s.id === sessionId
                ? { ...s, name, updatedAt: new Date().toISOString() }
                : s
            ),
          }));
        },

        // Send message (non-streaming)
        sendMessage: async (content: string) => {
          const session = get().currentSession();
          if (!session) {
            // Create a new session if none exists
            get().createSession();
          }

          const currentSession = get().currentSession();
          if (!currentSession) return;

          const userMessage: ChatMessage = {
            id: crypto.randomUUID(),
            role: 'user',
            content,
            timestamp: new Date().toISOString(),
          };

          // Add user message
          set(state => ({
            isLoading: true,
            error: null,
            sessions: state.sessions.map(s =>
              s.id === currentSession.id
                ? {
                    ...s,
                    messages: [...s.messages, userMessage],
                    updatedAt: new Date().toISOString(),
                  }
                : s
            ),
          }));

          try {
            const updatedSession = get().currentSession();
            if (!updatedSession) return;

            const response = await chatApi.sendMessage(
              updatedSession.messages,
              get().model,
              {
                endpoint: get().endpoint,
                protocol: get().protocol,
                apiKey: get().apiKey,
              }
            );

            // Add assistant response
            set(state => ({
              isLoading: false,
              sessions: state.sessions.map(s =>
                s.id === currentSession.id
                  ? {
                      ...s,
                      messages: [...s.messages, response],
                      updatedAt: new Date().toISOString(),
                    }
                  : s
              ),
            }));
          } catch (error) {
            set({
              isLoading: false,
              error: error instanceof Error ? error.message : 'Failed to send message',
            });
          }
        },

        // Send message with streaming response
        sendMessageStreaming: async (content: string) => {
          let session = get().currentSession();
          if (!session) {
            get().createSession();
            session = get().currentSession();
          }
          if (!session) return;

          const userMessage: ChatMessage = {
            id: crypto.randomUUID(),
            role: 'user',
            content,
            timestamp: new Date().toISOString(),
          };

          const assistantMessageId = crypto.randomUUID();
          const assistantMessage: ChatMessage = {
            id: assistantMessageId,
            role: 'assistant',
            content: '',
            timestamp: new Date().toISOString(),
            isStreaming: true,
          };

          // Add user message and empty assistant message
          set(state => ({
            isStreaming: true,
            error: null,
            sessions: state.sessions.map(s =>
              s.id === session!.id
                ? {
                    ...s,
                    messages: [...s.messages, userMessage, assistantMessage],
                    updatedAt: new Date().toISOString(),
                  }
                : s
            ),
          }));

          try {
            const updatedSession = get().currentSession();
            if (!updatedSession) return;

            // Filter out the streaming assistant message for the API call
            const messagesForApi = updatedSession.messages.filter(
              m => m.id !== assistantMessageId
            );

            await chatApi.streamMessage(
              messagesForApi,
              get().model,
              (chunk: string) => {
                // Update streaming message content
                set(state => ({
                  sessions: state.sessions.map(s =>
                    s.id === session!.id
                      ? {
                          ...s,
                          messages: s.messages.map(m =>
                            m.id === assistantMessageId
                              ? { ...m, content: m.content + chunk }
                              : m
                          ),
                        }
                      : s
                  ),
                }));
              },
              {
                endpoint: get().endpoint,
                protocol: get().protocol,
                apiKey: get().apiKey,
              }
            );

            // Mark streaming as complete
            set(state => ({
              isStreaming: false,
              sessions: state.sessions.map(s =>
                s.id === session!.id
                  ? {
                      ...s,
                      messages: s.messages.map(m =>
                        m.id === assistantMessageId
                          ? { ...m, isStreaming: false }
                          : m
                      ),
                      updatedAt: new Date().toISOString(),
                    }
                  : s
              ),
            }));
          } catch (error) {
            set({
              isStreaming: false,
              error: error instanceof Error ? error.message : 'Failed to send message',
            });
          }
        },

        // Add system message
        addSystemMessage: (content: string) => {
          const session = get().currentSession();
          if (!session) return;

          const systemMessage: ChatMessage = {
            id: crypto.randomUUID(),
            role: 'system',
            content,
            timestamp: new Date().toISOString(),
          };

          set(state => ({
            sessions: state.sessions.map(s =>
              s.id === session.id
                ? {
                    ...s,
                    messages: [systemMessage, ...s.messages],
                    updatedAt: new Date().toISOString(),
                  }
                : s
            ),
          }));
        },

        // Set context for a session
        setContext: (sessionId: string, context: ChatContext) => {
          set(state => ({
            sessions: state.sessions.map(s =>
              s.id === sessionId
                ? { ...s, context, updatedAt: new Date().toISOString() }
                : s
            ),
          }));
        },

        // Add segment to current session context
        addSegmentToContext: (segmentId: string) => {
          const session = get().currentSession();
          if (!session) return;

          const currentSegmentIds = session.context?.segmentIds || [];
          if (currentSegmentIds.includes(segmentId)) return;

          set(state => ({
            sessions: state.sessions.map(s =>
              s.id === session.id
                ? {
                    ...s,
                    context: {
                      ...s.context,
                      segmentIds: [...currentSegmentIds, segmentId],
                    },
                    updatedAt: new Date().toISOString(),
                  }
                : s
            ),
          }));
        },

        // Remove segment from current session context
        removeSegmentFromContext: (segmentId: string) => {
          const session = get().currentSession();
          if (!session) return;

          const currentSegmentIds = session.context?.segmentIds || [];

          set(state => ({
            sessions: state.sessions.map(s =>
              s.id === session.id
                ? {
                    ...s,
                    context: {
                      ...s.context,
                      segmentIds: currentSegmentIds.filter(id => id !== segmentId),
                    },
                    updatedAt: new Date().toISOString(),
                  }
                : s
            ),
          }));
        },

        // Clear context for current session
        clearContext: () => {
          const session = get().currentSession();
          if (!session) return;

          set(state => ({
            sessions: state.sessions.map((s): ChatSession => {
              if (s.id !== session.id) return s;
              // Create a new session object without the context property
              const { context: _unused, ...rest } = s;
              void _unused;
              return {
                ...rest,
                updatedAt: new Date().toISOString(),
              };
            }),
          }));
        },

        // Set model
        setModel: (model: string) => {
          set({ model });
        },

        // Set endpoint
        setEndpoint: (endpoint: string) => {
          set({ endpoint });
        },

        setProtocol: (protocol: ChatProtocol) => {
          set({ protocol, availableModels: [], isConnected: false });
        },

        setApiKey: (apiKey: string) => {
          set({ apiKey });
        },

        // Load available models
        loadModels: async () => {
          try {
            const models = await chatApi.listModels({
              endpoint: get().endpoint,
              protocol: get().protocol,
              apiKey: get().apiKey,
            });
            const currentModel = get().model;
            set({
              availableModels: models,
              isConnected: true,
              model: models.some(item => item.name === currentModel)
                ? currentModel
                : models[0]?.name || currentModel,
            });
          } catch (error) {
            set({
              error: error instanceof Error ? error.message : 'Failed to load models',
              isConnected: false,
            });
          }
        },

        // Check the configured LLM endpoint.
        checkConnection: async () => {
          const connected = await chatApi.checkConnection({
            endpoint: get().endpoint,
            protocol: get().protocol,
            apiKey: get().apiKey,
          });
          set({ isConnected: connected });
          return connected;
        },

        // Clear error
        clearError: () => {
          set({ error: null });
        },
      }),
      {
        name: 'housecat-chat',
        partialize: (state) => ({
          sessions: state.sessions.slice(-10), // Keep last 10 sessions
          currentSessionId: state.currentSessionId,
          model: state.model,
          endpoint: state.endpoint,
          protocol: state.protocol,
        }),
        version: 2,
        migrate: (persisted, version) => {
          const state = persisted as Partial<ChatState>;
          if (version < 2 && !state.protocol) {
            state.protocol = state.endpoint?.includes('11434') ? 'ollama' : 'openai_compatible';
          }
          return state as ChatState;
        },
      }
    ),
    { name: 'chat-store' }
  )
);
