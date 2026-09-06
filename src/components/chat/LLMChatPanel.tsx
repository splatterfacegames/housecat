/**
 * LLM Chat Panel Component
 *
 * Dockable panel for chatting with LLMs about translation decisions,
 * prompt crafting, character voice analysis, and terminology suggestions.
 */

import { useState, useRef, useEffect, useCallback } from 'react';
import { useChatStore } from '../../stores/chatStore';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { ChatMessage } from './ChatMessage';

// Icons
import {
  Bot as SmartToyOutlinedIcon,
  Send as SendOutlinedIcon,
  Plus as AddOutlinedIcon,
  Trash2 as DeleteOutlineOutlinedIcon,
  ChartNoAxesCombined as AnalyticsOutlinedIcon,
  Lightbulb as LightbulbOutlinedIcon,
  CircleHelp as HelpOutlineOutlinedIcon,
  Speech as RecordVoiceOverOutlinedIcon,
  ChevronDown as ExpandMoreOutlinedIcon,
  Settings as SettingsOutlinedIcon,
  RefreshCw as RefreshOutlinedIcon,
  X as CloseOutlinedIcon,
  FileText as ArticleOutlinedIcon,
} from 'lucide-react';

interface QuickAction {
  id: string;
  label: string;
  icon: React.ReactNode;
  prompt: string;
}

export function LLMChatPanel() {
  const {
    currentSession,
    sessions,
    isLoading,
    isStreaming,
    error,
    model,
    endpoint,
    protocol,
    apiKey,
    availableModels,
    isConnected,
    createSession,
    setCurrentSession,
    clearSession,
    sendMessageStreaming,
    setModel,
    setEndpoint,
    setProtocol,
    setApiKey,
    loadModels,
    checkConnection,
    clearError,
  } = useChatStore();

  const { currentSegment, currentSegmentIndex } = useEditorStore();
  const { currentProject } = useProjectStore();

  const [inputValue, setInputValue] = useState('');
  const [showSettings, setShowSettings] = useState(false);
  const [showModelDropdown, setShowModelDropdown] = useState(false);
  const [showSessionList, setShowSessionList] = useState(false);

  const messagesEndRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const session = currentSession();

  // Scroll to bottom when messages change
  useEffect(() => {
    if (messagesEndRef.current) {
      messagesEndRef.current.scrollIntoView({ behavior: 'smooth' });
    }
  }, [session?.messages]);

  // Load models on mount
  useEffect(() => {
    checkConnection().then(connected => {
      if (connected) {
        loadModels();
      }
    });
  }, [endpoint, protocol, apiKey, checkConnection, loadModels]);

  // API keys are kept in the OS credential store, never persisted with chat state.
  useEffect(() => {
    import('../../lib/api')
      .then(({ secretsApi }) => secretsApi.get('openai_compatible_api_key'))
      .then(value => setApiKey(value || ''))
      .catch(() => undefined);
  }, [setApiKey]);

  // Create default session if none exists
  useEffect(() => {
    if (sessions.length === 0) {
      const context = currentProject ? {
        projectId: currentProject.id,
        sourceLang: currentProject.source_lang,
        targetLang: currentProject.target_lang,
      } : undefined;
      createSession(context);
    }
  }, [sessions.length, createSession, currentProject]);

  const handleSend = useCallback(async () => {
    const trimmed = inputValue.trim();
    if (!trimmed || isLoading || isStreaming) return;

    setInputValue('');
    await sendMessageStreaming(trimmed);
  }, [inputValue, isLoading, isStreaming, sendMessageStreaming]);

  const handleKeyDown = useCallback((e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
  }, [handleSend]);

  const handleQuickAction = useCallback((prompt: string) => {
    // Replace placeholders with actual values
    let finalPrompt = prompt;

    if (currentSegment) {
      finalPrompt = finalPrompt
        .replace('{source}', currentSegment.source)
        .replace('{target}', currentSegment.target || '[empty]')
        .replace('{segment_number}', String(currentSegmentIndex + 1));
    }

    if (currentProject) {
      finalPrompt = finalPrompt
        .replace('{source_lang}', currentProject.source_lang)
        .replace('{target_lang}', currentProject.target_lang);
    }

    setInputValue(finalPrompt);
    inputRef.current?.focus();
  }, [currentSegment, currentSegmentIndex, currentProject]);

  const handleUseAsPrompt = useCallback((content: string) => {
    setInputValue(content);
    inputRef.current?.focus();
  }, []);

  const quickActions: QuickAction[] = [
    {
      id: 'analyze',
      label: 'Analyze segment',
      icon: <AnalyticsOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />,
      prompt: 'Analyze this translation segment:\n\nSource ({source_lang}): {source}\nTarget ({target_lang}): {target}\n\nPlease evaluate the translation quality and suggest improvements.',
    },
    {
      id: 'prompt',
      label: 'Craft prompt',
      icon: <LightbulbOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />,
      prompt: 'Help me create a translation prompt for this segment:\n\nSource ({source_lang}): {source}\n\nI want to translate this to {target_lang}. What prompt should I use?',
    },
    {
      id: 'explain',
      label: 'Explain choice',
      icon: <HelpOutlineOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />,
      prompt: 'Explain this translation choice:\n\nSource ({source_lang}): {source}\nTarget ({target_lang}): {target}\n\nWhy is this a good/bad translation? What are the alternatives?',
    },
    {
      id: 'character',
      label: 'Character voice',
      icon: <RecordVoiceOverOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />,
      prompt: 'Analyze the character voice in this text:\n\nSource: {source}\n\nWhat characteristics define this speaker? How should I maintain their voice in {target_lang}?',
    },
  ];

  return (
    <div
      style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        backgroundColor: 'var(--hc-bg-card)',
        color: 'var(--hc-text)',
      }}
    >
      {/* Header */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '14px 16px',
          backgroundColor: 'var(--hc-bg-subtle)',
          borderBottom: '1px solid var(--hc-border)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <SmartToyOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-primary)' }} />
          <span
            style={{
              fontSize: '12px',
              fontWeight: 600,
              textTransform: 'uppercase',
              letterSpacing: '0.05em',
              color: 'var(--hc-text-subtle)',
            }}
          >
            LLM Chat
          </span>

          {/* Connection status */}
          <div
            style={{
              width: '8px',
              height: '8px',
              borderRadius: '50%',
              backgroundColor: isConnected ? 'var(--hc-success)' : 'var(--hc-danger)',
            }}
            title={isConnected ? 'Connected to LLM endpoint' : 'Not connected'}
          />
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
          {/* Session selector */}
          <div style={{ position: 'relative' }}>
            <button
              onClick={() => setShowSessionList(!showSessionList)}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 8px',
                fontSize: '12px',
                backgroundColor: 'transparent',
                border: '1px solid var(--hc-border)',
                borderRadius: '4px',
                color: 'var(--hc-text-subtle)',
                cursor: 'pointer',
              }}
            >
              <ArticleOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
              {session?.name || 'No session'}
              <ExpandMoreOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
            </button>

            {showSessionList && (
              <>
                <div
                  onClick={() => setShowSessionList(false)}
                  style={{ position: 'fixed', inset: 0, zIndex: 40 }}
                />
                <div
                  style={{
                    position: 'absolute',
                    right: 0,
                    top: '100%',
                    marginTop: '4px',
                    width: '200px',
                    backgroundColor: 'var(--hc-bg-card)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '8px',
                    boxShadow: 'var(--hc-shadow-lg)',
                    zIndex: 50,
                    overflow: 'hidden',
                  }}
                >
                  <div style={{ maxHeight: '200px', overflowY: 'auto' }}>
                    {sessions.map(s => (
                      <button
                        key={s.id}
                        onClick={() => {
                          setCurrentSession(s.id);
                          setShowSessionList(false);
                        }}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          width: '100%',
                          padding: '8px 12px',
                          fontSize: '13px',
                          backgroundColor: s.id === session?.id ? 'var(--hc-bg-selected)' : 'transparent',
                          color: 'var(--hc-text)',
                          border: 'none',
                          cursor: 'pointer',
                          textAlign: 'left',
                        }}
                      >
                        <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {s.name}
                        </span>
                        <span style={{ fontSize: '10px', color: 'var(--hc-text-subtle)' }}>
                          {s.messages.length}
                        </span>
                      </button>
                    ))}
                  </div>
                  <div style={{ borderTop: '1px solid var(--hc-border)', padding: '4px' }}>
                    <button
                      onClick={() => {
                        const context = currentProject ? {
                          projectId: currentProject.id,
                          sourceLang: currentProject.source_lang,
                          targetLang: currentProject.target_lang,
                        } : undefined;
                        createSession(context);
                        setShowSessionList(false);
                      }}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: '6px',
                        width: '100%',
                        padding: '8px 12px',
                        fontSize: '13px',
                        backgroundColor: 'transparent',
                        color: 'var(--hc-primary)',
                        border: 'none',
                        cursor: 'pointer',
                        textAlign: 'left',
                      }}
                    >
                      <AddOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                      New chat
                    </button>
                  </div>
                </div>
              </>
            )}
          </div>

          {/* Clear chat */}
          <button
            onClick={() => clearSession()}
            style={{
              padding: '6px',
              borderRadius: '4px',
              backgroundColor: 'transparent',
              color: 'var(--hc-text-subtle)',
              border: 'none',
              cursor: 'pointer',
            }}
            title="Clear chat"
          >
            <DeleteOutlineOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
          </button>

          {/* Settings */}
          <button
            onClick={() => setShowSettings(!showSettings)}
            style={{
              padding: '6px',
              borderRadius: '4px',
              backgroundColor: showSettings ? 'var(--hc-primary-subtle)' : 'transparent',
              color: showSettings ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
              border: 'none',
              cursor: 'pointer',
            }}
            title="Chat settings"
          >
            <SettingsOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
          </button>
        </div>
      </div>

      {/* Settings panel */}
      {showSettings && (
        <div
          style={{
            padding: '12px 16px',
            backgroundColor: 'var(--hc-bg-subtle)',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '11px',
                  fontWeight: 600,
                  color: 'var(--hc-text-subtle)',
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                  marginBottom: '4px',
                }}
              >
                API protocol
              </label>
              <select
                value={protocol}
                onChange={(event) => {
                  const next = event.target.value as 'openai_compatible' | 'ollama';
                  setProtocol(next);
                  setEndpoint(next === 'ollama' ? 'http://localhost:11434' : 'http://localhost:1234/v1');
                  setModel('');
                }}
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '13px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '6px',
                  color: 'var(--hc-text)',
                }}
              >
                <option value="openai_compatible">OpenAI-compatible (LM Studio, vLLM, llama.cpp, OpenRouter…)</option>
                <option value="ollama">Ollama native API</option>
              </select>
            </div>

            {/* Endpoint */}
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '11px',
                  fontWeight: 600,
                  color: 'var(--hc-text-subtle)',
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                  marginBottom: '4px',
                }}
              >
                API endpoint
              </label>
              <div style={{ display: 'flex', gap: '8px' }}>
                <input
                  type="text"
                  value={endpoint}
                  onChange={(e) => setEndpoint(e.target.value)}
                  placeholder={protocol === 'ollama' ? 'http://localhost:11434' : 'http://localhost:1234/v1'}
                  style={{
                    flex: 1,
                    padding: '8px 12px',
                    fontSize: '13px',
                    backgroundColor: 'var(--hc-bg-card)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '6px',
                    color: 'var(--hc-text)',
                    outline: 'none',
                  }}
                />
                <button
                  onClick={() => checkConnection().then(connected => {
                    if (connected) loadModels();
                  })}
                  style={{
                    padding: '8px',
                    backgroundColor: 'var(--hc-bg-card)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '6px',
                    color: 'var(--hc-text-subtle)',
                    cursor: 'pointer',
                  }}
                  title="Test connection"
                >
                  <RefreshOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                </button>
              </div>
            </div>

            {protocol === 'openai_compatible' && (
              <div>
                <label
                  style={{
                    display: 'block',
                    fontSize: '11px',
                    fontWeight: 600,
                    color: 'var(--hc-text-subtle)',
                    textTransform: 'uppercase',
                    letterSpacing: '0.05em',
                    marginBottom: '4px',
                  }}
                >
                  API key (optional)
                </label>
                <input
                  type="password"
                  value={apiKey}
                  onChange={(event) => setApiKey(event.target.value)}
                  onBlur={() => {
                    import('../../lib/api')
                      .then(({ secretsApi }) => secretsApi.set('openai_compatible_api_key', apiKey))
                      .catch(() => undefined);
                  }}
                  placeholder="Not required for most local servers"
                  autoComplete="off"
                  style={{
                    width: '100%',
                    padding: '8px 12px',
                    fontSize: '13px',
                    backgroundColor: 'var(--hc-bg-card)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '6px',
                    color: 'var(--hc-text)',
                    boxSizing: 'border-box',
                  }}
                />
              </div>
            )}

            {/* Model selector */}
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '11px',
                  fontWeight: 600,
                  color: 'var(--hc-text-subtle)',
                  textTransform: 'uppercase',
                  letterSpacing: '0.05em',
                  marginBottom: '4px',
                }}
              >
                Model
              </label>
              <div style={{ position: 'relative' }}>
                <button
                  onClick={() => setShowModelDropdown(!showModelDropdown)}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    width: '100%',
                    padding: '8px 12px',
                    fontSize: '13px',
                    backgroundColor: 'var(--hc-bg-card)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '6px',
                    color: 'var(--hc-text)',
                    cursor: 'pointer',
                    textAlign: 'left',
                  }}
                >
                  <span>{model}</span>
                  <ExpandMoreOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                </button>

                {showModelDropdown && (
                  <>
                    <div
                      onClick={() => setShowModelDropdown(false)}
                      style={{ position: 'fixed', inset: 0, zIndex: 40 }}
                    />
                    <div
                      style={{
                        position: 'absolute',
                        left: 0,
                        right: 0,
                        top: '100%',
                        marginTop: '4px',
                        backgroundColor: 'var(--hc-bg-card)',
                        border: '1px solid var(--hc-border)',
                        borderRadius: '6px',
                        boxShadow: 'var(--hc-shadow-lg)',
                        zIndex: 50,
                        maxHeight: '200px',
                        overflowY: 'auto',
                      }}
                    >
                      {availableModels.length > 0 ? (
                        availableModels.map(m => (
                          <button
                            key={m.name}
                            onClick={() => {
                              setModel(m.name);
                              setShowModelDropdown(false);
                            }}
                            style={{
                              display: 'block',
                              width: '100%',
                              padding: '8px 12px',
                              fontSize: '13px',
                              backgroundColor: m.name === model ? 'var(--hc-bg-selected)' : 'transparent',
                              color: 'var(--hc-text)',
                              border: 'none',
                              cursor: 'pointer',
                              textAlign: 'left',
                            }}
                          >
                            {m.name}
                          </button>
                        ))
                      ) : (
                        <div
                          style={{
                            padding: '12px',
                            fontSize: '12px',
                            color: 'var(--hc-text-subtle)',
                            textAlign: 'center',
                          }}
                        >
                          No models found. Check the endpoint, API key, and server status.
                        </div>
                      )}
                    </div>
                  </>
                )}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Context indicator */}
      {session?.context?.segmentIds && session.context.segmentIds.length > 0 && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            padding: '8px 16px',
            backgroundColor: 'var(--hc-primary-subtle)',
            borderBottom: '1px solid var(--hc-border)',
            fontSize: '12px',
            color: 'var(--hc-primary)',
          }}
        >
          <span>{session.context.segmentIds.length} segment(s) in context</span>
          <button
            onClick={() => useChatStore.getState().clearContext()}
            style={{
              padding: '2px',
              backgroundColor: 'transparent',
              border: 'none',
              color: 'var(--hc-primary)',
              cursor: 'pointer',
            }}
          >
            <CloseOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
          </button>
        </div>
      )}

      {/* Quick actions */}
      <div
        style={{
          display: 'flex',
          gap: '8px',
          padding: '12px 16px',
          borderBottom: '1px solid var(--hc-border)',
          overflowX: 'auto',
        }}
      >
        {quickActions.map(action => (
          <button
            key={action.id}
            onClick={() => handleQuickAction(action.prompt)}
            disabled={!currentSegment}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '6px 12px',
              fontSize: '12px',
              fontWeight: 500,
              backgroundColor: 'var(--hc-bg-subtle)',
              border: '1px solid var(--hc-border)',
              borderRadius: '9999px',
              color: currentSegment ? 'var(--hc-text)' : 'var(--hc-text-subtle)',
              cursor: currentSegment ? 'pointer' : 'not-allowed',
              whiteSpace: 'nowrap',
              opacity: currentSegment ? 1 : 0.5,
              transition: 'all 0.15s ease',
            }}
          >
            {action.icon}
            {action.label}
          </button>
        ))}
      </div>

      {/* Error message */}
      {error && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '8px 16px',
            backgroundColor: 'var(--hc-danger-subtle)',
            color: 'var(--hc-danger)',
            fontSize: '12px',
          }}
        >
          <span>{error}</span>
          <button
            onClick={clearError}
            style={{
              padding: '2px',
              backgroundColor: 'transparent',
              border: 'none',
              color: 'var(--hc-danger)',
              cursor: 'pointer',
            }}
          >
            <CloseOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
          </button>
        </div>
      )}

      {/* Messages */}
      <div
        style={{
          flex: 1,
          overflowY: 'auto',
          padding: '16px',
        }}
      >
        {session?.messages && session.messages.length > 0 ? (
          <>
            {session.messages.map(message => (
              <ChatMessage
                key={message.id}
                message={message}
                onUseAsPrompt={handleUseAsPrompt}
              />
            ))}
            <div ref={messagesEndRef} />
          </>
        ) : (
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              height: '100%',
              color: 'var(--hc-text-subtle)',
              textAlign: 'center',
              padding: '24px',
            }}
          >
            <SmartToyOutlinedIcon aria-hidden="true" size={48} style={{ flexShrink: 0, opacity: 0.3, marginBottom: '16px' }} />
            <p style={{ fontSize: '14px', marginBottom: '8px' }}>
              Start a conversation with the LLM
            </p>
            <p style={{ fontSize: '12px', opacity: 0.7 }}>
              Use quick actions above or type your question below
            </p>
          </div>
        )}
      </div>

      {/* Input area */}
      <div
        style={{
          padding: '12px 16px',
          borderTop: '1px solid var(--hc-border)',
          backgroundColor: 'var(--hc-bg-subtle)',
        }}
      >
        <div
          style={{
            display: 'flex',
            gap: '8px',
            alignItems: 'flex-end',
          }}
        >
          <textarea
            ref={inputRef}
            value={inputValue}
            onChange={(e) => setInputValue(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Ask about translation, prompts, terminology..."
            rows={1}
            style={{
              flex: 1,
              padding: '10px 14px',
              fontSize: '14px',
              backgroundColor: 'var(--hc-bg-card)',
              border: '1px solid var(--hc-border)',
              borderRadius: '12px',
              color: 'var(--hc-text)',
              outline: 'none',
              resize: 'none',
              minHeight: '40px',
              maxHeight: '120px',
              lineHeight: 1.4,
              fontFamily: 'inherit',
            }}
            onInput={(e) => {
              // Auto-resize
              const target = e.target as HTMLTextAreaElement;
              target.style.height = 'auto';
              target.style.height = `${Math.min(target.scrollHeight, 120)}px`;
            }}
          />
          <button
            onClick={handleSend}
            disabled={!inputValue.trim() || isLoading || isStreaming}
            style={{
              padding: '10px',
              backgroundColor: (!inputValue.trim() || isLoading || isStreaming)
                ? 'var(--hc-bg-subtle)'
                : 'var(--hc-primary)',
              color: (!inputValue.trim() || isLoading || isStreaming)
                ? 'var(--hc-text-subtle)'
                : 'white',
              border: 'none',
              borderRadius: '12px',
              cursor: (!inputValue.trim() || isLoading || isStreaming)
                ? 'not-allowed'
                : 'pointer',
              transition: 'all 0.15s ease',
            }}
            title="Send message (Enter)"
          >
            {isLoading || isStreaming ? (
              <RefreshOutlinedIcon aria-hidden="true"
                size={20} style={{ flexShrink: 0, animation: 'spin 1s linear infinite' }}
              />
            ) : (
              <SendOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            )}
          </button>
        </div>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginTop: '8px',
            fontSize: '11px',
            color: 'var(--hc-text-subtle)',
          }}
        >
          <span>Press Enter to send, Shift+Enter for new line</span>
          <span style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
            <span
              style={{
                width: '6px',
                height: '6px',
                borderRadius: '50%',
                backgroundColor: isConnected ? 'var(--hc-success)' : 'var(--hc-danger)',
              }}
            />
            {model}
          </span>
        </div>
      </div>
    </div>
  );
}

export default LLMChatPanel;
