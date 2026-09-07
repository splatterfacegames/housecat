/**
 * LLM Chat Panel Component
 *
 * Dockable panel for chatting with LLMs about translation decisions,
 * prompt crafting, character voice analysis, and terminology suggestions.
 */

import { Button } from '../ui/Button';
import { Input, Textarea } from '../ui/Input';
import { Select } from '../ui/Select';

import { useState, useRef, useEffect, useCallback } from 'react';
import { useChatStore } from '../../stores/chatStore';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { ChatMessage } from './ChatMessage';
import { isComposing } from '../../lib/composition';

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
    if (isComposing(e)) return;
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
            <Button type="button" size="sm" variant="secondary"
              aria-expanded={showSessionList}
              onClick={() => setShowSessionList(!showSessionList)}
            >
              <span className="inline-flex items-center gap-1.5">
                <ArticleOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                {session?.name || 'No session'}
                <ExpandMoreOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
              </span>
            </Button>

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
                    <Button type="button" size="sm" variant="secondary"
                      onClick={() => {
                        const context = currentProject ? {
                          projectId: currentProject.id,
                          sourceLang: currentProject.source_lang,
                          targetLang: currentProject.target_lang,
                        } : undefined;
                        createSession(context);
                        setShowSessionList(false);
                      }}
                      style={{ width: '100%', textAlign: 'left' }}>
                      <span className="inline-flex items-center gap-1.5">
                        <AddOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                        New chat
                      </span>
                    </Button>
                  </div>
                </div>
              </>
            )}
          </div>

          {/* Clear chat */}
          <Button type="button" size="sm" variant="ghost" iconOnly aria-label="Clear chat"
            onClick={() => clearSession()}
            title="Clear chat"
          >
            <span className="inline-flex items-center gap-1.5">
              <DeleteOutlineOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            </span>
          </Button>

          {/* Settings */}
          <Button type="button" size="sm" variant={showSettings ? "primary" : "ghost"} iconOnly aria-label="Chat settings" aria-pressed={showSettings}
            onClick={() => setShowSettings(!showSettings)}
            title="Chat settings"
          >
            <span className="inline-flex items-center gap-1.5">
              <SettingsOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            </span>
          </Button>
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
              <Select aria-label="API protocol" options={[{ value: "openai_compatible", label: "OpenAI-compatible (LM Studio, vLLM, llama.cpp, OpenRouter…)" }, { value: "ollama", label: "Ollama native API" }]}
                value={protocol}
                onChange={(value) => {
                  const next = String(value) as 'openai_compatible' | 'ollama';
                  setProtocol(next);
                  setEndpoint(next === 'ollama' ? 'http://localhost:11434' : 'http://localhost:1234/v1');
                  setModel('');
                }}
                style={{ width: '100%' }} />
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
                <Input containerClassName="flex-1 min-w-0" aria-label="API endpoint"
                  type="text"
                  value={endpoint}
                  onChange={(e) => setEndpoint(e.target.value)}
                  placeholder={protocol === 'ollama' ? 'http://localhost:11434' : 'http://localhost:1234/v1'}
                  style={{ flex: 1 }} />
                <Button type="button" size="sm" variant="ghost" iconOnly aria-label="Test connection"
                  onClick={() => checkConnection().then(connected => {
                    if (connected) loadModels();
                  })}
                  title="Test connection"
                >
                  <span className="inline-flex items-center gap-1.5">
                    <RefreshOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                  </span>
                </Button>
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
                <Input fullWidth aria-label="API key (optional)"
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
                  style={{ width: '100%' }} />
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
                <Button type="button" size="sm" variant="secondary"
                  aria-label="Model"
                  aria-expanded={showModelDropdown}
                  rightIcon={<ExpandMoreOutlinedIcon aria-hidden="true" size={18} />}
                  onClick={() => setShowModelDropdown(!showModelDropdown)}
                  style={{ justifyContent: 'space-between', width: '100%', textAlign: 'left' }}>
                  {model}
                </Button>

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
          <Button type="button" size="sm" variant="ghost" iconOnly aria-label="Clear segment context"
            onClick={() => useChatStore.getState().clearContext()}
          >
            <span className="inline-flex items-center gap-1.5">
              <CloseOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
            </span>
          </Button>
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
          <Button type="button" size="sm" variant="secondary"
            key={action.id}
            onClick={() => handleQuickAction(action.prompt)}
            disabled={!currentSegment}
            style={{ whiteSpace: 'nowrap' }}>
            <span className="inline-flex items-center gap-1.5">
              {action.icon}
              {action.label}
            </span>
          </Button>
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
          <Button type="button" size="sm" variant="ghost" iconOnly aria-label="Dismiss chat error"
            onClick={clearError}
          >
            <span className="inline-flex items-center gap-1.5">
              <CloseOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
            </span>
          </Button>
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
          <Textarea containerClassName="flex-1 min-w-0" aria-label="Chat message"
            ref={inputRef}
            value={inputValue}
            onChange={(e) => setInputValue(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Ask about translation, prompts, terminology..."
            rows={1}
            onInput={(e) => {
              // Auto-resize
              const target = e.target as HTMLTextAreaElement;
              target.style.height = 'auto';
              target.style.height = `${Math.min(target.scrollHeight, 120)}px`;
            }}
            style={{ flex: 1, resize: 'none', minHeight: '40px', maxHeight: '120px' }} />
          <Button type="button" size="sm" variant="primary" iconOnly aria-label="Send message (Enter)"
            onClick={handleSend}
            disabled={!inputValue.trim() || isLoading || isStreaming}
            title="Send message (Enter)"
          >
            <span className="inline-flex items-center gap-1.5">
              {isLoading || isStreaming ? (
                <RefreshOutlinedIcon aria-hidden="true"
                  size={20} style={{ flexShrink: 0, animation: 'spin 1s linear infinite' }}
                />
              ) : (
                <SendOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
              )}
            </span>
          </Button>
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
