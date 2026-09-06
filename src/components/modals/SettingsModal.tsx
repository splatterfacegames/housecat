/**
 * Settings Modal
 *
 * Application settings registered with the shared workbench settings screen.
 */

import { useState, useEffect, useRef, useCallback } from 'react';
import { useSettingsStore } from '../../stores/settingsStore';
import { useUIStore } from '../../stores/uiStore';
import { SettingsScreen } from '@jethac/tools-frontend-stack/ui';
import { createHousecatSettingsRegistration, persistHousecatSettings } from '../../lib/settingsRegistration';
import {
  Check as CheckIcon,
} from 'lucide-react';
import type { AppSettings } from '../../types';
import { ALL_LANGUAGES } from '../../types/settings';
import { setThemePreview } from '../../hooks/useAppTheme';
import { secretsApi } from '../../lib/api';

export function SettingsModal() {
  const { settings, isLoading } = useSettingsStore();
  const { closeSettingsModal, addNotification } = useUIStore();
  const credentials = useCredentialDrafts(message => addNotification?.({ type: 'error', title: 'Credential save failed', message }));
  useEffect(() => () => setThemePreview(null), []);
  const close = () => { setThemePreview(null); closeSettingsModal(); };
  const requestClose = () => {
    if (!credentials.hasUnsaved()) { close(); return; }
    void credentials.flushAll().then(saved => { if (saved) close(); });
  };
  const [registration] = useState(createHousecatSettingsRegistration);
  const [initialValues] = useState(() => ({ theme: settings.theme }));
  const [localSettings, setLocalSettings] = useState<AppSettings>(settings);
  const [languageStatus, setLanguageStatus] = useState<{ message: string; error: boolean } | null>(null);
  const updateSetting = <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => {
    setLocalSettings(previous => ({ ...previous, [key]: value }));
    setLanguageStatus(null);
  };
  const saveLanguages = async () => {
    setLanguageStatus(null);
    try {
      await persistHousecatSettings({ preferred_languages: localSettings.preferred_languages });
      setLanguageStatus({ message: 'Languages saved.', error: false });
    } catch (cause) {
      setLanguageStatus({ message: cause instanceof Error ? cause.message : 'Failed to save languages', error: true });
    }
  };
  return <SettingsScreen registration={registration} initialValues={initialValues} open onOpenChange={open => { if (!open) requestClose(); }} extensionSections={[
    { id: 'languages', label: 'Languages', description: 'Choose your preferred working languages. Save languages here before closing Settings.', content: <>
      <LanguageSettings settings={localSettings} updateSetting={updateSetting} />
      <button type="button" className="btn btn-primary" disabled={isLoading} onClick={() => void saveLanguages()}>Save languages</button>
      {languageStatus && <p role={languageStatus.error ? 'alert' : 'status'}>{languageStatus.message}</p>}
    </> },
    { id: 'backup', label: 'Backups', description: 'Database backups and data recovery.', content: <BackupSettings /> },
    { id: 'mt', label: 'Machine Translation', description: 'Providers, endpoints, models and credentials are saved as you edit them, independently of Save and Cancel.', content: <MTSettings credentials={credentials} /> },
  ]} />;
}

interface SettingsTabProps {
  settings: AppSettings;
  updateSetting: <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => void;
}

// Shared styles
const labelStyle: React.CSSProperties = {
  display: 'block',
  fontSize: '12px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  marginBottom: '8px',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
};

const sectionStyle: React.CSSProperties = {
  marginBottom: '24px',
};

function BackupSettings() {
  const [backupState, setBackupState] = useState<{
    busy: boolean;
    message: string | null;
    error: boolean;
  }>({ busy: false, message: null, error: false });

  const handleBackupNow = async () => {
    setBackupState({ busy: true, message: null, error: false });
    try {
      const { settingsApi } = await import('../../lib/api');
      const path = await settingsApi.backupDatabase();
      setBackupState({ busy: false, message: `Backed up to ${path}`, error: false });
    } catch (err) {
      setBackupState({ busy: false, message: `Backup failed: ${err}`, error: true });
    }
  };

  return (
    <div>
      {/* Data / Backups */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Data</label>
        <p style={{ fontSize: '13px', color: 'var(--hc-text-subtle)', margin: '0 0 8px' }}>
          The database is backed up automatically each time HouseCat starts
          (the 10 most recent backups are kept).
        </p>
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
          <button
            onClick={handleBackupNow}
            disabled={backupState.busy}
            style={{
              padding: '8px 16px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: 'var(--hc-bg-card)',
              color: 'var(--hc-text)',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              cursor: backupState.busy ? 'wait' : 'pointer',
              opacity: backupState.busy ? 0.6 : 1,
            }}
          >
            {backupState.busy ? 'Backing up...' : 'Back up now'}
          </button>
          {backupState.message && (
            <span
              style={{
                fontSize: '12px',
                color: backupState.error ? '#ef4444' : '#10b981',
                wordBreak: 'break-all',
              }}
            >
              {backupState.message}
            </span>
          )}
        </div>
      </div>
    </div>
  );
}

function LanguageSettings({ settings, updateSetting }: SettingsTabProps) {
  const selectedLanguages = settings.preferred_languages || [];

  const toggleLanguage = (code: string) => {
    const newLanguages = selectedLanguages.includes(code)
      ? selectedLanguages.filter((c) => c !== code)
      : [...selectedLanguages, code];
    updateSetting('preferred_languages', newLanguages);
  };

  return (
    <div>
      <div style={sectionStyle}>
        <label style={labelStyle}>Preferred Languages</label>
        <p
          style={{
            fontSize: '14px',
            color: 'var(--hc-text-subtle)',
            marginBottom: '16px',
          }}
        >
          Select the languages you work with. Only these will appear in project creation dropdowns.
        </p>

        <div
          style={{
            backgroundColor: 'var(--hc-bg)',
            borderRadius: '6px',
            border: '1px solid var(--hc-border)',
            padding: '8px',
            maxHeight: '320px',
            overflowY: 'auto',
          }}
        >
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(160px, 1fr))',
              gap: '4px',
            }}
          >
            {ALL_LANGUAGES.map((lang) => {
              const isSelected = selectedLanguages.includes(lang.code);
              return (
                <button
                  key={lang.code}
                  aria-pressed={isSelected}
                  onClick={() => toggleLanguage(lang.code)}
                  type="button"
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: '8px',
                    padding: '8px 10px',
                    borderRadius: '4px',
                    border: isSelected
                      ? '2px solid var(--hc-primary)'
                      : '2px solid transparent',
                    backgroundColor: isSelected
                      ? 'var(--hc-primary-subtle)'
                      : 'transparent',
                    cursor: 'pointer',
                    textAlign: 'left',
                    transition: 'all 0.15s',
                  }}
                  onMouseEnter={(e) => {
                    if (!isSelected) {
                      e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                    }
                  }}
                  onMouseLeave={(e) => {
                    if (!isSelected) {
                      e.currentTarget.style.backgroundColor = 'transparent';
                    }
                  }}
                >
                  <div
                    style={{
                      width: '18px',
                      height: '18px',
                      borderRadius: '3px',
                      border: isSelected ? 'none' : '2px solid var(--hc-border)',
                      backgroundColor: isSelected ? 'var(--hc-primary)' : 'transparent',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      flexShrink: 0,
                    }}
                  >
                    {isSelected && (
                      <CheckIcon aria-hidden="true" size={12} style={{ flexShrink: 0, color: 'white' }} />
                    )}
                  </div>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: '13px',
                        fontWeight: 500,
                        color: 'var(--hc-text)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {lang.name}
                    </div>
                  </div>
                  <span
                    style={{
                      fontSize: '11px',
                      color: 'var(--hc-text-subtlest)',
                      fontFamily: 'monospace',
                    }}
                  >
                    {lang.code}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        <p
          style={{
            fontSize: '13px',
            color: selectedLanguages.length < 2 ? 'var(--hc-warning)' : 'var(--hc-text-subtle)',
            marginTop: '12px',
          }}
        >
          {selectedLanguages.length === 0
            ? 'Select at least 2 languages'
            : selectedLanguages.length === 1
              ? 'Select at least 1 more language'
              : `${selectedLanguages.length} languages selected`}
        </p>
      </div>
    </div>
  );
}

type CredentialProvider = 'deepl' | 'openai' | 'openai_compatible';
const credentialProviders: CredentialProvider[] = ['deepl', 'openai', 'openai_compatible'];
const credentialLabels = { deepl: 'DeepL', openai: 'OpenAI', openai_compatible: 'OpenAI-compatible' };

/** Drafts outlive extension navigation; each provider has its own serial save queue. */
function useCredentialDrafts(onError: (message: string) => void) {
  const values = useRef<Record<CredentialProvider, string>>({ deepl: '', openai: '', openai_compatible: '' });
  const dirty = useRef(new Set<CredentialProvider>());
  const timers = useRef<Partial<Record<CredentialProvider, ReturnType<typeof setTimeout>>>>({});
  const flights = useRef<Partial<Record<CredentialProvider, Promise<boolean>>>>({});
  const notify = useRef(onError);
  notify.current = onError;
  const [drafts, setDrafts] = useState(values.current);
  const [loaded, setLoaded] = useState(false);
  const [errors, setErrors] = useState<Partial<Record<CredentialProvider | 'load', string>>>({});
  const flush = useCallback((provider: CredentialProvider): Promise<boolean> => {
    clearTimeout(timers.current[provider]);
    delete timers.current[provider];
    if (flights.current[provider]) return flights.current[provider]!;
    const save = async () => {
      while (dirty.current.has(provider)) {
        const value = values.current[provider];
        try {
          await secretsApi.set(`${provider}_api_key`, value);
          if (values.current[provider] === value) dirty.current.delete(provider);
          setErrors(previous => ({ ...previous, [provider]: undefined }));
        } catch {
          const message = `Could not save ${credentialLabels[provider]} API key. Your draft is retained; retry when the credential store is available.`;
          setErrors(previous => ({ ...previous, [provider]: message }));
          notify.current(message);
          return false;
        }
      }
      return true;
    };
    const flight = save().finally(() => { delete flights.current[provider]; });
    flights.current[provider] = flight;
    return flight;
  }, []);
  const flushAll = useCallback(async () => (await Promise.all(credentialProviders.map(flush))).every(Boolean), [flush]);
  useEffect(() => {
    let live = true;
    void (async () => {
      try {
        const keys = await Promise.all(credentialProviders.map(provider => secretsApi.get(`${provider}_api_key`)));
        const legacy = localStorage.getItem('housecat_compat_api_key') || '';
        if (!keys[2] && legacy) {
          await secretsApi.set('openai_compatible_api_key', legacy);
          keys[2] = legacy;
        }
        localStorage.removeItem('housecat_compat_api_key');
        if (!live) return;
        credentialProviders.forEach((provider, index) => { values.current[provider] = keys[index] || ''; });
        setDrafts({ ...values.current });
        setLoaded(true);
      } catch {
        if (live) setErrors({ load: 'Could not load API keys. Reopen Settings to try again.' });
      }
    })();
    return () => { live = false; void flushAll(); };
  }, [flushAll]);
  const update = (provider: CredentialProvider, value: string) => {
    values.current = { ...values.current, [provider]: value };
    setDrafts(values.current);
    dirty.current.add(provider);
    setErrors(previous => ({ ...previous, [provider]: undefined }));
    clearTimeout(timers.current[provider]);
    timers.current[provider] = setTimeout(() => { void flush(provider); }, 600);
  };
  return { drafts, loaded, errors, update, flushAll, hasUnsaved: () => dirty.current.size > 0 };
}

function MTSettings({ credentials }: { credentials: ReturnType<typeof useCredentialDrafts> }) {
  const { flushAll } = credentials;
  useEffect(() => () => { void flushAll(); }, [flushAll]);

  const [ollamaStatus, setOllamaStatus] = useState<{
    checking: boolean;
    running: boolean;
    endpoint: string;
    models: { name: string; model: string }[];
    version?: string | undefined;
    translationModel: string;
    commitModel: string;
  }>({
    checking: true,
    running: false,
    endpoint: 'http://localhost:11434',
    models: [],
    translationModel: 'translategemma:12b',
    commitModel: 'gemma4:e4b',
  });

  const [lmStudioStatus, setLmStudioStatus] = useState<{
    checking: boolean;
    running: boolean;
    endpoint: string;
    models: { id: string }[];
    model: string;
  }>({
    checking: true,
    running: false,
    endpoint: localStorage.getItem('housecat_lmstudio_endpoint') || 'http://localhost:1234/v1',
    models: [],
    model: localStorage.getItem('housecat_lmstudio_model') || '',
  });

  const [customCompat, setCustomCompat] = useState({
    endpoint: localStorage.getItem('housecat_compat_endpoint') || '',
    model: localStorage.getItem('housecat_compat_model') || '',
    testing: false,
    testResult: null as boolean | null,
  });

  const testCustomEndpoint = async () => {
    setCustomCompat(prev => ({ ...prev, testing: true, testResult: null }));
    try {
      const { mtApi } = await import('../../lib/api');
      const ok = await mtApi.testOpenAICompatibleConnection(
        customCompat.endpoint,
        credentials.drafts.openai_compatible || undefined
      );
      setCustomCompat(prev => ({ ...prev, testing: false, testResult: ok }));
    } catch {
      setCustomCompat(prev => ({ ...prev, testing: false, testResult: false }));
    }
  };

  // Auto-detect LM Studio on mount
  useEffect(() => {
    const detectLmStudio = async () => {
      try {
        const { mtApi } = await import('../../lib/api');
        const result = await mtApi.detectLmStudio();

        const savedModel = localStorage.getItem('housecat_lmstudio_model');
        const model =
          savedModel && result.models.some(m => m.id === savedModel)
            ? savedModel
            : result.models[0]?.id || '';
        if (model) {
          localStorage.setItem('housecat_lmstudio_model', model);
        }

        setLmStudioStatus(prev => ({
          ...prev,
          checking: false,
          running: result.running,
          endpoint: result.running ? result.endpoint : prev.endpoint,
          models: result.models,
          model,
        }));
      } catch {
        setLmStudioStatus(prev => ({ ...prev, checking: false, running: false }));
      }
    };
    detectLmStudio();
  }, []);

  // Auto-detect Ollama on mount
  useEffect(() => {
    const detectOllama = async () => {
      try {
        const { mtApi } = await import('../../lib/api');
        const result = await mtApi.detectOllama();

        // Load saved preferences or find best defaults
        const savedTranslationModel = localStorage.getItem('housecat_ollama_translation_model');
        const savedCommitModel = localStorage.getItem('housecat_ollama_commit_model');

        const findModel = (saved: string | null, preferred: string[], fallback: string) => {
          if (saved && result.models.some(m => m.name === saved)) {
            return saved;
          }
          const found = result.models.find(m =>
            preferred.some(p => m.name.toLowerCase().includes(p.toLowerCase()))
          );
          return found?.name || result.models[0]?.name || fallback;
        };

        setOllamaStatus({
          checking: false,
          running: result.running,
          endpoint: result.endpoint,
          models: result.models,
          version: result.version,
          translationModel: findModel(savedTranslationModel, ['translategemma', 'gemma'], 'translategemma:12b'),
          commitModel: findModel(savedCommitModel, ['gemma4:e4b', 'gemma4', 'gemma3'], 'gemma4:e4b'),
        });
      } catch {
        setOllamaStatus(prev => ({ ...prev, checking: false, running: false }));
      }
    };
    detectOllama();
  }, []);

  const inputStyle: React.CSSProperties = {
    width: '100%',
    padding: '8px 12px',
    fontSize: '14px',
    backgroundColor: 'var(--hc-bg-input)',
    border: '1px solid var(--hc-border)',
    borderRadius: '3px',
    color: 'var(--hc-text)',
    outline: 'none',
  };

  const cardStyle: React.CSSProperties = {
    padding: '16px',
    backgroundColor: 'var(--hc-bg-subtle)',
    borderRadius: '6px',
    border: '1px solid var(--hc-border)',
    marginBottom: '12px',
  };

  return (
    <div>
      <p
        style={{
          fontSize: '14px',
          color: 'var(--hc-text-subtle)',
          marginBottom: '20px',
        }}
      >
        Configure OpenAI-compatible endpoints (including LM Studio), cloud MT,
        or the optional Ollama native API for translation suggestions.
      </p>

      {Object.values(credentials.errors).some(Boolean) && <div role="alert">
        {Object.entries(credentials.errors).map(([provider, message]) => message && <p key={provider}>{message}</p>)}
        {credentials.hasUnsaved() && <button type="button" onClick={() => void credentials.flushAll()}>Retry credential saves</button>}
      </div>}

      {/* Ollama native API (optional) */}
      <div style={{
        ...cardStyle,
        border: ollamaStatus.running ? '2px solid #10b981' : '1px solid var(--hc-border)',
        backgroundColor: ollamaStatus.running ? 'rgba(16, 185, 129, 0.08)' : 'var(--hc-bg-subtle)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: '12px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            <h4 style={{ fontSize: '14px', fontWeight: 600, color: 'var(--hc-text)', margin: 0 }}>
              Ollama (Local)
            </h4>
            {ollamaStatus.checking ? (
              <span style={{
                fontSize: '11px',
                padding: '2px 8px',
                borderRadius: '10px',
                backgroundColor: 'rgba(245, 158, 11, 0.15)',
                color: '#d97706',
              }}>
                Detecting...
              </span>
            ) : ollamaStatus.running ? (
              <span style={{
                fontSize: '11px',
                padding: '2px 8px',
                borderRadius: '10px',
                backgroundColor: 'rgba(16, 185, 129, 0.15)',
                color: '#10b981',
                fontWeight: 500,
              }}>
                Connected {ollamaStatus.version && `v${ollamaStatus.version}`}
              </span>
            ) : (
              <span style={{
                fontSize: '11px',
                padding: '2px 8px',
                borderRadius: '10px',
                backgroundColor: 'rgba(220, 38, 38, 0.15)',
                color: '#ef4444',
              }}>
                Not running
              </span>
            )}
          </div>
        </div>

        {ollamaStatus.running && ollamaStatus.models.length > 0 ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
            {/* Translation Model */}
            <div>
              <label style={{ display: 'block', fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '6px' }}>
                Translation Model
              </label>
              <select
                value={ollamaStatus.translationModel}
                onChange={(e) => {
                  const model = e.target.value;
                  setOllamaStatus(prev => ({ ...prev, translationModel: model }));
                  localStorage.setItem('housecat_ollama_translation_model', model);
                }}
                style={{
                  ...inputStyle,
                  cursor: 'pointer',
                }}
              >
                {ollamaStatus.models.map((model) => (
                  <option key={model.name} value={model.name}>
                    {model.name}
                  </option>
                ))}
              </select>
              <p style={{ fontSize: '11px', color: '#9ca3af', marginTop: '4px' }}>
                Used for auto-translation (recommended: translategemma:12b)
              </p>
            </div>

            {/* Commit Message Model */}
            <div>
              <label style={{ display: 'block', fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '6px' }}>
                Commit Message Model
              </label>
              <select
                value={ollamaStatus.commitModel}
                onChange={(e) => {
                  const model = e.target.value;
                  setOllamaStatus(prev => ({ ...prev, commitModel: model }));
                  localStorage.setItem('housecat_ollama_commit_model', model);
                }}
                style={{
                  ...inputStyle,
                  cursor: 'pointer',
                }}
              >
                {ollamaStatus.models.map((model) => (
                  <option key={model.name} value={model.name}>
                    {model.name}
                  </option>
                ))}
              </select>
              <p style={{ fontSize: '11px', color: '#9ca3af', marginTop: '4px' }}>
                Used for generating commit messages (recommended: gemma4:e4b)
              </p>
            </div>

            <p style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
              Endpoint: {ollamaStatus.endpoint} • {ollamaStatus.models.length} models available
            </p>
          </div>
        ) : ollamaStatus.running ? (
          <p style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
            No models found. Run <code style={{ backgroundColor: 'var(--hc-bg-subtle)', padding: '2px 6px', borderRadius: '3px' }}>ollama pull llama3.1</code> to download a model.
          </p>
        ) : (
          <p style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
            Start Ollama to enable local machine translation. Visit{' '}
            <a href="https://ollama.ai" target="_blank" rel="noopener noreferrer" style={{ color: '#1a73e8' }}>
              ollama.ai
            </a>
          </p>
        )}
      </div>

      {/* LM Studio - local OpenAI-compatible server */}
      <div style={{
        ...cardStyle,
        border: lmStudioStatus.running ? '2px solid #10b981' : '1px solid var(--hc-border)',
        backgroundColor: lmStudioStatus.running ? 'rgba(16, 185, 129, 0.08)' : 'var(--hc-bg-subtle)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px', marginBottom: '12px' }}>
          <h4 style={{ fontSize: '14px', fontWeight: 600, color: 'var(--hc-text)', margin: 0 }}>
            LM Studio (Local)
          </h4>
          {lmStudioStatus.checking ? (
            <span style={{
              fontSize: '11px',
              padding: '2px 8px',
              borderRadius: '10px',
              backgroundColor: 'rgba(245, 158, 11, 0.15)',
              color: '#d97706',
            }}>
              Detecting...
            </span>
          ) : lmStudioStatus.running ? (
            <span style={{
              fontSize: '11px',
              padding: '2px 8px',
              borderRadius: '10px',
              backgroundColor: 'rgba(16, 185, 129, 0.15)',
              color: '#10b981',
              fontWeight: 500,
            }}>
              Connected
            </span>
          ) : (
            <span style={{
              fontSize: '11px',
              padding: '2px 8px',
              borderRadius: '10px',
              backgroundColor: 'rgba(220, 38, 38, 0.15)',
              color: '#ef4444',
            }}>
              Not running
            </span>
          )}
        </div>

        {lmStudioStatus.running && lmStudioStatus.models.length > 0 ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
            <div>
              <label style={{ display: 'block', fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '6px' }}>
                Translation Model
              </label>
              <select
                value={lmStudioStatus.model}
                onChange={(e) => {
                  const model = e.target.value;
                  setLmStudioStatus(prev => ({ ...prev, model }));
                  localStorage.setItem('housecat_lmstudio_model', model);
                }}
                style={{
                  ...inputStyle,
                  cursor: 'pointer',
                }}
              >
                {lmStudioStatus.models.map((model) => (
                  <option key={model.id} value={model.id}>
                    {model.id}
                  </option>
                ))}
              </select>
            </div>
            <p style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
              Endpoint: {lmStudioStatus.endpoint} • {lmStudioStatus.models.length} models available
            </p>
          </div>
        ) : lmStudioStatus.running ? (
          <p style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
            No models loaded. Load a model in LM Studio (Developer tab → Start Server).
          </p>
        ) : (
          <p style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
            Start the LM Studio server to enable local machine translation. Visit{' '}
            <a href="https://lmstudio.ai" target="_blank" rel="noopener noreferrer" style={{ color: '#1a73e8' }}>
              lmstudio.ai
            </a>
          </p>
        )}
      </div>

      {/* Custom OpenAI-compatible endpoint */}
      <div style={cardStyle}>
        <h4
          style={{
            fontSize: '14px',
            fontWeight: 600,
            color: 'var(--hc-text)',
            marginBottom: '4px',
          }}
        >
          Custom Endpoint (OpenAI-compatible)
        </h4>
        <p style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '12px' }}>
          vLLM, llama.cpp, LiteLLM, OpenRouter, or any server speaking the OpenAI API.
        </p>
        <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
          <input
            type="text"
            placeholder="API root, e.g. https://openrouter.ai/api/v1"
            value={customCompat.endpoint}
            onChange={(e) => {
              const v = e.target.value;
              setCustomCompat(prev => ({ ...prev, endpoint: v, testResult: null }));
              localStorage.setItem('housecat_compat_endpoint', v);
            }}
            style={inputStyle}
          />
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '8px' }}>
            <input
              type="password"
              placeholder="API key (optional for local servers)"
              aria-label="OpenAI-compatible API key"
              disabled={!credentials.loaded}
              value={credentials.drafts.openai_compatible}
              onChange={(e) => {
                const v = e.target.value;
                credentials.update('openai_compatible', v);
                setCustomCompat(prev => ({ ...prev, testResult: null }));
              }}
              style={inputStyle}
            />
            <input
              type="text"
              placeholder="Model name"
              value={customCompat.model}
              onChange={(e) => {
                const v = e.target.value;
                setCustomCompat(prev => ({ ...prev, model: v }));
                localStorage.setItem('housecat_compat_model', v);
              }}
              style={inputStyle}
            />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
            <button
              onClick={testCustomEndpoint}
              disabled={customCompat.testing || !customCompat.endpoint.trim()}
              style={{
                padding: '8px 16px',
                fontSize: '13px',
                fontWeight: 500,
                backgroundColor: 'var(--hc-bg-card)',
                color: 'var(--hc-text)',
                border: '1px solid var(--hc-border)',
                borderRadius: '4px',
                cursor: customCompat.testing || !customCompat.endpoint.trim() ? 'not-allowed' : 'pointer',
                opacity: customCompat.testing || !customCompat.endpoint.trim() ? 0.5 : 1,
              }}
            >
              {customCompat.testing ? 'Testing...' : 'Test Connection'}
            </button>
            {customCompat.testResult === true && (
              <span style={{ fontSize: '12px', color: '#10b981', fontWeight: 500 }}>
                ✓ Connected
              </span>
            )}
            {customCompat.testResult === false && (
              <span style={{ fontSize: '12px', color: '#ef4444', fontWeight: 500 }}>
                ✗ Connection failed
              </span>
            )}
          </div>
        </div>
      </div>

      <div style={cardStyle}>
        <h4
          style={{
            fontSize: '14px',
            fontWeight: 600,
            color: 'var(--hc-text)',
            marginBottom: '12px',
          }}
        >
          DeepL
        </h4>
        <input
          type="password"
          placeholder={credentials.loaded ? 'API Key' : 'Loading...'}
          aria-label="DeepL API key"
          value={credentials.drafts.deepl}
          onChange={(e) => credentials.update('deepl', e.target.value)}
          disabled={!credentials.loaded}
          style={inputStyle}
        />
        <p style={{ fontSize: '11px', color: 'var(--hc-text-subtle)', marginTop: '6px' }}>
          Stored in the system credential store.
        </p>
      </div>

      <div style={cardStyle}>
        <h4
          style={{
            fontSize: '14px',
            fontWeight: 600,
            color: 'var(--hc-text)',
            marginBottom: '12px',
          }}
        >
          OpenAI
        </h4>
        <input
          type="password"
          placeholder={credentials.loaded ? 'API Key' : 'Loading...'}
          aria-label="OpenAI API key"
          value={credentials.drafts.openai}
          onChange={(e) => credentials.update('openai', e.target.value)}
          disabled={!credentials.loaded}
          style={inputStyle}
        />
        <p style={{ fontSize: '11px', color: 'var(--hc-text-subtle)', marginTop: '6px' }}>
          Stored in the system credential store.
        </p>
      </div>
    </div>
  );
}
