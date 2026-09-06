/**
 * MT Panel Component
 *
 * Machine Translation panel with provider selection, translation button,
 * and MT result display with insert action.
 *
 * Google Blue styled to match the theme.
 * Supports both light and dark modes.
 */

import { useState, useCallback, useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useMtStore } from '../../stores/mtStore';
import { mtApi, glossaryApi } from '../../lib/api';
import { captureEditorContext, runEditorIntent } from '../../lib/editorCommands';
import type { TranslationResponse, GlossaryHint, MtProvider } from '../../types';

// Icons
import {
  Languages as TranslateOutlinedIcon,
  Bot as SmartToyOutlinedIcon,
  ClipboardPaste as ContentPasteOutlinedIcon,
  Settings as SettingsOutlinedIcon,
  RefreshCw as RefreshOutlinedIcon,
  CircleCheck as CheckCircleOutlinedIcon,
  CircleAlert as ErrorOutlineIcon,
} from 'lucide-react';

// Provider configurations
const PROVIDERS: { id: MtProvider; name: string; icon: string; description: string }[] = [
  { id: 'deepl', name: 'DeepL', icon: '', description: 'High-quality neural MT' },
  { id: 'openai', name: 'OpenAI', icon: '', description: 'GPT-powered translation' },
  { id: 'lmstudio', name: 'LM Studio', icon: '', description: 'Local LLM (offline)' },
  { id: 'openai_compatible', name: 'OpenAI-compatible', icon: '', description: 'LM Studio, vLLM, llama.cpp, OpenRouter, and more' },
  { id: 'ollama', name: 'Ollama native', icon: '', description: 'Ollama native API' },
];

export function MTPanel() {
  const {
    currentResult,
    lastTranslatedSource,
    resultContext,
    isTranslating,
    error: mtError,
    provider,
    setResult,
    setTranslating,
    setError,
    setProvider,
  } = useMtStore();

  const [showSettings, setShowSettings] = useState(false);
  const [insertError, setInsertError] = useState<string | null>(null);

  // Cloud keys come from the OS credential store (shared with Settings);
  // local-server settings shared with the Settings modal via localStorage
  const [apiKeys, setApiKeys] = useState(() => ({
    deepl: '',
    openai: '',
    ollamaEndpoint: 'http://localhost:11434',
    ollamaModel: localStorage.getItem('housecat_ollama_translation_model') || 'llama3.2',
    lmstudioEndpoint: localStorage.getItem('housecat_lmstudio_endpoint') || 'http://localhost:1234/v1',
    lmstudioModel: localStorage.getItem('housecat_lmstudio_model') || '',
    compatEndpoint: localStorage.getItem('housecat_compat_endpoint') || '',
    compatApiKey: '',
    compatModel: localStorage.getItem('housecat_compat_model') || '',
  }));

  useEffect(() => {
    const loadKeys = async () => {
      try {
        const { secretsApi } = await import('../../lib/api');
        const legacyCompatibleKey = localStorage.getItem('housecat_compat_api_key') || '';
        const [deepl, openai, openaiCompatible] = await Promise.all([
          secretsApi.get('deepl_api_key'),
          secretsApi.get('openai_api_key'),
          secretsApi.get('openai_compatible_api_key'),
        ]);
        const compatibleKey = openaiCompatible || legacyCompatibleKey;
        setApiKeys(prev => ({
          ...prev,
          deepl: deepl || prev.deepl,
          openai: openai || prev.openai,
          compatApiKey: compatibleKey,
        }));
        if (!openaiCompatible && legacyCompatibleKey) {
          await secretsApi.set('openai_compatible_api_key', legacyCompatibleKey);
        }
        localStorage.removeItem('housecat_compat_api_key');
      } catch {
        // Credential store unavailable; keys can still be typed manually
      }
    };
    loadKeys();
  }, []);

  const saveCloudKey = useCallback((provider: 'deepl' | 'openai', value: string) => {
    setApiKeys(prev => ({ ...prev, [provider]: value }));
    import('../../lib/api')
      .then(({ secretsApi }) => secretsApi.set(`${provider}_api_key`, value))
      .catch(err => console.error('Failed to save API key:', err));
  }, []);

  const { currentSegment } = useEditorStore();
  const { currentProject, currentFile } = useProjectStore();

  const translate = useCallback(async () => {
    if (!currentSegment || !currentProject) return;

    const context = captureEditorContext();
    setTranslating(true);
    setError(null);

    try {
      // Get glossary hints for better translation
      let glossaryHints: GlossaryHint[] = [];
      const glossaryIds = currentProject.settings.glossary_ids;

      if (glossaryIds?.length) {
        try {
          const entries = await glossaryApi.findMatchingTerms(
            currentSegment.source,
            glossaryIds
          );
          glossaryHints = entries.map(e => ({
            source: e.source_term,
            target: e.target_term,
          }));
        } catch {
          // Glossary hints are optional, continue without them
        }
      }

      let response: TranslationResponse;

      switch (provider) {
        case 'deepl':
          if (!apiKeys.deepl) {
            throw new Error('DeepL API key not configured');
          }
          response = await mtApi.translateWithDeepL(
            apiKeys.deepl,
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang
          );
          break;

        case 'openai':
          if (!apiKeys.openai) {
            throw new Error('OpenAI API key not configured');
          }
          response = await mtApi.translateWithOpenAI(
            apiKeys.openai,
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang,
            undefined, // default model
            glossaryHints
          );
          break;

        case 'ollama':
          response = await mtApi.translateWithOllama(
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang,
            apiKeys.ollamaEndpoint,
            apiKeys.ollamaModel
          );
          break;

        case 'lmstudio':
          if (!apiKeys.lmstudioModel) {
            throw new Error('No LM Studio model selected — load a model in LM Studio and set it in Settings');
          }
          response = await mtApi.translateWithOpenAICompatible(
            apiKeys.lmstudioEndpoint,
            undefined,
            apiKeys.lmstudioModel,
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang,
            glossaryHints
          );
          break;

        case 'openai_compatible':
          if (!apiKeys.compatEndpoint) {
            throw new Error('Endpoint not configured — set the API root URL below');
          }
          if (!apiKeys.compatModel) {
            throw new Error('Model not configured — set the model name below');
          }
          response = await mtApi.translateWithOpenAICompatible(
            apiKeys.compatEndpoint,
            apiKeys.compatApiKey || undefined,
            apiKeys.compatModel,
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang,
            glossaryHints
          );
          break;

        default:
          throw new Error(`Unknown provider: ${provider}`);
      }

      setResult(response, currentSegment.source, context);
      setTranslating(false);
    } catch (error) {
      setTranslating(false);
      setError(error instanceof Error ? error.message : 'Translation failed');
    }
  }, [currentSegment, currentProject, provider, apiKeys, setResult, setTranslating, setError]);

  const insertText = useCallback(async (text: string) => {
    setInsertError(null);
    try {
      if (!resultContext) throw new Error('Translate the current segment before inserting a result.');
      await runEditorIntent({ type: 'insert-text', text }, resultContext);
    } catch (error) {
      setInsertError(error instanceof Error ? error.message : 'Unable to insert this translation.');
    }
  }, [resultContext]);

  const handleInsert = useCallback(() => {
    if (currentResult) void insertText(currentResult.translated_text);
  }, [currentResult, insertText]);

  const isStale = currentSegment?.source !== lastTranslatedSource
    || !resultContext || resultContext.projectId !== currentProject?.id
    || resultContext.fileId !== (currentFile?.id ?? null) || resultContext.segmentId !== currentSegment?.id;
  const [resultHovered, setResultHovered] = useState(false);

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      backgroundColor: 'var(--hc-bg-card)',
      color: 'var(--hc-text)',
    }}>
      {/* Header */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        padding: '14px 16px',
        backgroundColor: 'var(--hc-bg-subtle)',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <SmartToyOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-primary)' }} />
          <span style={{
            fontSize: '12px',
            fontWeight: 600,
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
            color: 'var(--hc-text-subtle)',
          }}>
            Machine Translation
          </span>
        </div>
        <button
          onClick={() => setShowSettings(!showSettings)}
          style={{
            padding: '6px',
            borderRadius: '50%',
            transition: 'all 0.15s ease',
            backgroundColor: showSettings ? 'var(--hc-primary-100)' : 'transparent',
            color: showSettings ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
            border: 'none',
            cursor: 'pointer',
          }}
          title="MT Settings"
        >
          <SettingsOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
        </button>
      </div>

      {/* Settings panel (collapsible) */}
      {showSettings && (
        <div style={{
          padding: '16px',
          backgroundColor: 'var(--hc-bg-subtle)',
          borderBottom: '1px solid var(--hc-border)',
          display: 'flex',
          flexDirection: 'column',
          gap: '12px',
        }}>
          <div style={{
            fontSize: '12px',
            fontWeight: 500,
            color: 'var(--hc-text-subtle)',
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
            marginBottom: '8px',
          }}>
            API Configuration
          </div>

          {/* DeepL API Key */}
          <div>
            <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
              DeepL API Key
            </label>
            <input
              type="password"
              value={apiKeys.deepl}
              onChange={(e) => saveCloudKey('deepl', e.target.value)}
              placeholder="Enter DeepL API key..."
              style={{
                width: '100%',
                padding: '8px 12px',
                fontSize: '14px',
                backgroundColor: 'var(--hc-bg-card)',
                border: '1px solid var(--hc-border)',
                borderRadius: '8px',
                color: 'var(--hc-text)',
                outline: 'none',
              }}
            />
          </div>

          {/* OpenAI API Key */}
          <div>
            <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
              OpenAI API Key
            </label>
            <input
              type="password"
              value={apiKeys.openai}
              onChange={(e) => saveCloudKey('openai', e.target.value)}
              placeholder="Enter OpenAI API key..."
              style={{
                width: '100%',
                padding: '8px 12px',
                fontSize: '14px',
                backgroundColor: 'var(--hc-bg-card)',
                border: '1px solid var(--hc-border)',
                borderRadius: '8px',
                color: 'var(--hc-text)',
                outline: 'none',
              }}
            />
          </div>

          {/* Ollama Settings */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '8px' }}>
            <div>
              <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
                Ollama Endpoint
              </label>
              <input
                type="text"
                value={apiKeys.ollamaEndpoint}
                onChange={(e) => setApiKeys(prev => ({ ...prev, ollamaEndpoint: e.target.value }))}
                placeholder="http://localhost:11434"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>
            <div>
              <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
                Ollama Model
              </label>
              <input
                type="text"
                value={apiKeys.ollamaModel}
                onChange={(e) => setApiKeys(prev => ({ ...prev, ollamaModel: e.target.value }))}
                placeholder="llama3.2"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>
          </div>

          {/* LM Studio Settings */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '8px' }}>
            <div>
              <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
                LM Studio Endpoint
              </label>
              <input
                type="text"
                value={apiKeys.lmstudioEndpoint}
                onChange={(e) => {
                  const v = e.target.value;
                  setApiKeys(prev => ({ ...prev, lmstudioEndpoint: v }));
                  localStorage.setItem('housecat_lmstudio_endpoint', v);
                }}
                placeholder="http://localhost:1234/v1"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>
            <div>
              <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
                LM Studio Model
              </label>
              <input
                type="text"
                value={apiKeys.lmstudioModel}
                onChange={(e) => {
                  const v = e.target.value;
                  setApiKeys(prev => ({ ...prev, lmstudioModel: v }));
                  localStorage.setItem('housecat_lmstudio_model', v);
                }}
                placeholder="(loaded model id)"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>
          </div>

          {/* Custom OpenAI-compatible Settings */}
          <div>
            <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
              Custom Endpoint (OpenAI-compatible)
            </label>
            <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr 1fr', gap: '8px' }}>
              <input
                type="text"
                value={apiKeys.compatEndpoint}
                onChange={(e) => {
                  const v = e.target.value;
                  setApiKeys(prev => ({ ...prev, compatEndpoint: v }));
                  localStorage.setItem('housecat_compat_endpoint', v);
                }}
                placeholder="https://server/v1"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
              <input
                type="password"
                value={apiKeys.compatApiKey}
                onChange={(e) => {
                  const v = e.target.value;
                  setApiKeys(prev => ({ ...prev, compatApiKey: v }));
                }}
                onBlur={() => {
                  import('../../lib/api')
                    .then(({ secretsApi }) => secretsApi.set('openai_compatible_api_key', apiKeys.compatApiKey))
                    .catch(err => console.error('Failed to save API key:', err));
                }}
                placeholder="API key (optional)"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
              <input
                type="text"
                value={apiKeys.compatModel}
                onChange={(e) => {
                  const v = e.target.value;
                  setApiKeys(prev => ({ ...prev, compatModel: v }));
                  localStorage.setItem('housecat_compat_model', v);
                }}
                placeholder="model name"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>
          </div>
        </div>
      )}

      {/* Provider Selection */}
      <div style={{
        padding: '12px',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <div style={{ display: 'flex', gap: '8px' }}>
          {PROVIDERS.map((p) => (
            <button
              key={p.id}
              onClick={() => setProvider(p.id)}
              style={{
                flex: 1,
                padding: '10px 12px',
                borderRadius: '12px',
                fontSize: '12px',
                fontWeight: 500,
                transition: 'all 0.15s ease',
                backgroundColor: provider === p.id ? 'var(--hc-primary-100)' : 'var(--hc-bg-subtle)',
                color: provider === p.id ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
                border: provider === p.id ? '1px solid var(--hc-primary)' : '1px solid transparent',
                cursor: 'pointer',
              }}
              title={p.description}
            >
              {p.icon && <span style={{ marginRight: '4px' }}>{p.icon}</span>}
              {p.name}
            </button>
          ))}
        </div>
      </div>

      {/* Translate Button */}
      <div style={{ padding: '16px' }}>
        <button
          onClick={translate}
          disabled={!currentSegment || isTranslating}
          style={{
            width: '100%',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            gap: '8px',
            padding: '12px 16px',
            borderRadius: '9999px',
            fontWeight: 500,
            fontSize: '14px',
            transition: 'all 0.15s ease',
            backgroundColor: (!currentSegment || isTranslating) ? 'var(--hc-bg-subtle)' : 'var(--hc-primary)',
            color: (!currentSegment || isTranslating) ? 'var(--hc-text-subtle)' : 'white',
            border: 'none',
            cursor: (!currentSegment || isTranslating) ? 'not-allowed' : 'pointer',
            boxShadow: (!currentSegment || isTranslating) ? 'none' : '0 2px 8px rgba(0,0,0,0.15)',
          }}
        >
          {isTranslating ? (
            <>
              <RefreshOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0, animation: 'spin 1s linear infinite' }} />
              Translating...
            </>
          ) : (
            <>
              <TranslateOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
              Translate with {PROVIDERS.find(p => p.id === provider)?.name}
            </>
          )}
        </button>
      </div>

      {/* Result / Error Display */}
      <div style={{ flex: 1, overflowY: 'auto', padding: '0 16px 16px' }}>
        {insertError && <div role="alert" style={{ padding: '12px', color: 'var(--hc-error)' }}>{insertError}</div>}
        {mtError && (
          <div style={{
            display: 'flex',
            alignItems: 'flex-start',
            gap: '8px',
            padding: '16px',
            borderRadius: '16px',
            backgroundColor: 'var(--hc-error-container)',
            border: '1px solid var(--hc-error)',
            color: 'var(--hc-error)',
          }}>
            <ErrorOutlineIcon aria-hidden="true" size={18} style={{ marginTop: '2px', flexShrink: 0 }} />
            <div style={{ flex: 1 }}>
              <div style={{ fontWeight: 500, fontSize: '14px' }}>Translation failed</div>
              <div style={{ fontSize: '12px', marginTop: '4px', opacity: 0.8 }}>{mtError}</div>
              <button
                onClick={translate}
                disabled={isTranslating}
                style={{
                  marginTop: '8px',
                  display: 'flex',
                  alignItems: 'center',
                  gap: '4px',
                  padding: '6px 12px',
                  fontSize: '12px',
                  fontWeight: 500,
                  backgroundColor: 'rgba(255,255,255,0.2)',
                  border: 'none',
                  borderRadius: '9999px',
                  cursor: isTranslating ? 'not-allowed' : 'pointer',
                  color: 'inherit',
                  transition: 'background-color 0.15s ease',
                }}
              >
                <RefreshOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0, animation: isTranslating ? 'spin 1s linear infinite' : 'none' }} />
                Retry
              </button>
            </div>
          </div>
        )}

        {currentResult && (
          <div
            style={{
              borderRadius: '16px',
              border: `1px solid ${resultHovered && !isStale ? 'var(--hc-primary)' : 'var(--hc-border)'}`,
              overflow: 'hidden',
              transition: 'all 0.15s ease',
              cursor: 'pointer',
              backgroundColor: isStale ? 'var(--hc-bg-subtle)' : 'var(--hc-bg-card)',
              opacity: isStale ? 0.6 : 1,
              boxShadow: resultHovered && !isStale ? '0 4px 12px rgba(0,0,0,0.1)' : 'none',
            }}
            onClick={handleInsert}
            onMouseEnter={() => setResultHovered(true)}
            onMouseLeave={() => setResultHovered(false)}
          >
            {/* Result header */}
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '10px 16px',
              backgroundColor: 'var(--hc-bg-subtle)',
              borderBottom: '1px solid var(--hc-border)',
            }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                <CheckCircleOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0, color: 'var(--hc-success)' }} />
                <span style={{
                  fontSize: '10px',
                  fontWeight: 700,
                  color: 'white',
                  backgroundColor: 'var(--hc-primary)',
                  padding: '2px 8px',
                  borderRadius: '9999px',
                }}>
                  MT
                </span>
                <span style={{
                  fontSize: '10px',
                  color: 'var(--hc-text-subtle)',
                  textTransform: 'uppercase',
                }}>
                  {currentResult.provider}
                </span>
                {isStale && (
                  <span style={{
                    fontSize: '10px',
                    color: 'var(--hc-error)',
                    fontWeight: 500,
                  }}>
                    (outdated)
                  </span>
                )}
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
                {isStale && (
                  <button
                    style={{
                      color: 'var(--hc-primary)',
                      padding: '4px',
                      borderRadius: '50%',
                      backgroundColor: 'transparent',
                      border: 'none',
                      cursor: isTranslating ? 'not-allowed' : 'pointer',
                      transition: 'background-color 0.15s ease',
                    }}
                    title="Re-translate current segment"
                    onClick={(e) => {
                      e.stopPropagation();
                      translate();
                    }}
                    disabled={isTranslating}
                  >
                    <RefreshOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0, animation: isTranslating ? 'spin 1s linear infinite' : 'none' }} />
                  </button>
                )}
                <button
                  style={{
                    color: 'var(--hc-text-subtle)',
                    opacity: resultHovered ? 1 : 0,
                    transition: 'opacity 0.15s ease',
                    padding: '4px',
                    borderRadius: '50%',
                    backgroundColor: 'transparent',
                    border: 'none',
                    cursor: 'pointer',
                  }}
                  title="Insert (Ctrl+M)"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleInsert();
                  }}
                >
                  <ContentPasteOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                </button>
              </div>
            </div>

            {/* Translation result */}
            <div style={{ padding: '16px', fontSize: '14px' }}>
              <div style={{ color: 'var(--hc-text)', lineHeight: 1.6 }}>
                {currentResult.translated_text}
              </div>

              {/* Confidence indicator */}
              {currentResult.confidence !== undefined && (
                <div style={{ marginTop: '12px', display: 'flex', alignItems: 'center', gap: '8px' }}>
                  <div style={{
                    flex: 1,
                    height: '4px',
                    backgroundColor: 'var(--hc-bg-subtle)',
                    borderRadius: '9999px',
                    overflow: 'hidden',
                  }}>
                    <div
                      style={{
                        height: '100%',
                        backgroundColor: 'var(--hc-primary)',
                        borderRadius: '9999px',
                        transition: 'width 0.3s ease',
                        width: `${currentResult.confidence * 100}%`,
                      }}
                    />
                  </div>
                  <span style={{ fontSize: '10px', color: 'var(--hc-text-subtle)' }}>
                    {Math.round(currentResult.confidence * 100)}% confident
                  </span>
                </div>
              )}

              {/* Alternatives */}
              {currentResult.alternatives && currentResult.alternatives.length > 0 && (
                <div style={{
                  marginTop: '12px',
                  paddingTop: '12px',
                  borderTop: '1px solid var(--hc-border)',
                }}>
                  <div style={{
                    fontSize: '10px',
                    color: 'var(--hc-text-subtle)',
                    textTransform: 'uppercase',
                    letterSpacing: '0.05em',
                    marginBottom: '8px',
                  }}>
                    Alternatives
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
                    {currentResult.alternatives.map((alt: string, idx: number) => (
                      <button
                        key={idx}
                        onClick={(e) => {
                          e.stopPropagation();
                          void insertText(alt);
                        }}
                        style={{
                          display: 'block',
                          width: '100%',
                          textAlign: 'left',
                          fontSize: '12px',
                          color: 'var(--hc-text-subtle)',
                          padding: '6px 8px',
                          borderRadius: '8px',
                          backgroundColor: 'transparent',
                          border: 'none',
                          cursor: 'pointer',
                          transition: 'all 0.15s ease',
                        }}
                      >
                        {alt}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {/* Empty state */}
        {!currentResult && !mtError && !isTranslating && (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            color: 'var(--hc-text-subtle)',
          }}>
            <TranslateOutlinedIcon aria-hidden="true" size={40} style={{ flexShrink: 0, opacity: 0.3, marginBottom: '12px' }} />
            <p style={{ fontSize: '14px' }}>No translation yet</p>
            <p style={{ fontSize: '12px', marginTop: '4px', opacity: 0.6 }}>
              Select a segment and click Translate
            </p>
          </div>
        )}
      </div>
    </div>
  );
}

export default MTPanel;
