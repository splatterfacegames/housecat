/**
 * Settings Modal
 *
 * Application-wide settings dialog with Atlassian styling.
 */

import { useState, useEffect, useRef } from 'react';
import { useSettingsStore } from '../../stores/settingsStore';
import { useUIStore } from '../../stores/uiStore';
import CloseIcon from '@mui/icons-material/Close';
import CheckIcon from '@mui/icons-material/Check';
import type { AppSettings, Theme } from '../../types';
import { ALL_LANGUAGES } from '../../types/settings';

export function SettingsModal() {
  const { settings, saveSettings, isLoading } = useSettingsStore();
  const { closeSettingsModal } = useUIStore();
  const [localSettings, setLocalSettings] = useState<AppSettings>(settings);
  const [activeTab, setActiveTab] = useState<'general' | 'languages' | 'editor' | 'display' | 'mt'>('general');
  const [originalTheme] = useState(settings.theme); // Store original theme for cancel

  // Revert theme preview on cancel
  const revertThemePreview = () => {
    const root = document.documentElement;
    const effectiveTheme = originalTheme === 'system'
      ? (window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
      : originalTheme;
    root.setAttribute('data-theme', effectiveTheme);
    if (effectiveTheme === 'dark') {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
  };

  const handleSave = async () => {
    await saveSettings(localSettings);
    closeSettingsModal();
  };

  const handleCancel = () => {
    revertThemePreview();
    closeSettingsModal();
  };

  const updateSetting = <K extends keyof AppSettings>(
    key: K,
    value: AppSettings[K]
  ) => {
    setLocalSettings((prev) => ({ ...prev, [key]: value }));
  };

  const tabs = [
    { id: 'general', label: 'General' },
    { id: 'languages', label: 'Languages' },
    { id: 'editor', label: 'Editor' },
    { id: 'display', label: 'Display' },
    { id: 'mt', label: 'Machine Translation' },
  ] as const;

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={handleCancel}
        style={{
          position: 'fixed',
          inset: 0,
          backgroundColor: 'rgba(9, 30, 66, 0.54)',
          zIndex: 100,
        }}
      />

      {/* Modal */}
      <div
        style={{
          position: 'fixed',
          top: '50%',
          left: '50%',
          transform: 'translate(-50%, -50%)',
          width: '100%',
          maxWidth: '640px',
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '3px',
          boxShadow: '0 8px 16px -4px rgba(9, 30, 66, 0.25), 0 0 0 1px rgba(9, 30, 66, 0.08)',
          zIndex: 101,
          display: 'flex',
          flexDirection: 'column',
          maxHeight: '90vh',
        }}
      >
        {/* Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '20px 24px 16px',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <h2
            style={{
              fontSize: '20px',
              fontWeight: 500,
              color: 'var(--hc-text)',
              margin: 0,
            }}
          >
            Settings
          </h2>
          <button
            onClick={handleCancel}
            className="icon-btn"
            style={{ width: '32px', height: '32px' }}
          >
            <CloseIcon sx={{ fontSize: 20 }} />
          </button>
        </div>

        {/* Tabs */}
        <div
          style={{
            display: 'flex',
            borderBottom: '1px solid var(--hc-border)',
            padding: '0 24px',
          }}
        >
          {tabs.map((tab) => (
            <button
              key={tab.id}
              onClick={() => setActiveTab(tab.id)}
              style={{
                padding: '12px 16px',
                fontSize: '14px',
                fontWeight: 500,
                color: activeTab === tab.id ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
                backgroundColor: 'transparent',
                border: 'none',
                borderBottom: activeTab === tab.id ? '2px solid var(--hc-primary)' : '2px solid transparent',
                marginBottom: '-1px',
                cursor: 'pointer',
                transition: 'color 0.15s',
              }}
              onMouseEnter={(e) => {
                if (activeTab !== tab.id) {
                  e.currentTarget.style.color = 'var(--hc-text)';
                }
              }}
              onMouseLeave={(e) => {
                if (activeTab !== tab.id) {
                  e.currentTarget.style.color = 'var(--hc-text-subtle)';
                }
              }}
            >
              {tab.label}
            </button>
          ))}
        </div>

        {/* Content */}
        <div
          style={{
            padding: '24px',
            overflowY: 'auto',
            flex: 1,
          }}
        >
          {activeTab === 'general' && (
            <GeneralSettings settings={localSettings} updateSetting={updateSetting} />
          )}
          {activeTab === 'languages' && (
            <LanguageSettings settings={localSettings} updateSetting={updateSetting} />
          )}
          {activeTab === 'editor' && (
            <EditorSettings settings={localSettings} updateSetting={updateSetting} />
          )}
          {activeTab === 'display' && (
            <DisplaySettings settings={localSettings} updateSetting={updateSetting} />
          )}
          {activeTab === 'mt' && (
            <MTSettings />
          )}
        </div>

        {/* Footer */}
        <div
          style={{
            display: 'flex',
            justifyContent: 'flex-end',
            gap: '8px',
            padding: '16px 24px',
            borderTop: '1px solid var(--hc-border)',
          }}
        >
          <button
            onClick={handleCancel}
            className="btn btn-secondary"
          >
            Cancel
          </button>
          <button
            onClick={handleSave}
            disabled={isLoading}
            className="btn btn-primary"
            style={{ opacity: isLoading ? 0.5 : 1 }}
          >
            {isLoading ? 'Saving...' : 'Save changes'}
          </button>
        </div>
      </div>
    </>
  );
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

const checkboxLabelStyle: React.CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '10px',
  fontSize: '14px',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  padding: '4px 0',
};

const selectStyle: React.CSSProperties = {
  width: '100%',
  padding: '8px 12px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-n0)',
  border: '1px solid var(--hc-n40)',
  borderRadius: '3px',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  outline: 'none',
};

const rangeContainerStyle: React.CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
};

function GeneralSettings({ settings, updateSetting }: SettingsTabProps) {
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

  // Apply theme immediately for preview
  const applyThemePreview = (theme: Theme) => {
    const root = document.documentElement;
    const effectiveTheme = theme === 'system'
      ? (window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
      : theme;
    root.setAttribute('data-theme', effectiveTheme);
    if (effectiveTheme === 'dark') {
      root.classList.add('dark');
    } else {
      root.classList.remove('dark');
    }
  };

  const handleThemeChange = (theme: Theme) => {
    updateSetting('theme', theme);
    applyThemePreview(theme);
  };

  return (
    <div>
      {/* Theme */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Theme</label>
        <div style={{ display: 'flex', gap: '8px' }}>
          {(['light', 'dark', 'system'] as Theme[]).map((theme) => (
            <button
              key={theme}
              onClick={() => handleThemeChange(theme)}
              style={{
                padding: '8px 16px',
                fontSize: '14px',
                fontWeight: 500,
                borderRadius: '3px',
                border: settings.theme === theme
                  ? '2px solid var(--hc-primary)'
                  : '1px solid var(--hc-n40)',
                backgroundColor: settings.theme === theme
                  ? 'var(--hc-primary-subtle)'
                  : 'var(--hc-n0)',
                color: settings.theme === theme
                  ? 'var(--hc-primary)'
                  : 'var(--hc-text)',
                cursor: 'pointer',
                textTransform: 'capitalize',
                transition: 'all 0.15s',
              }}
            >
              {theme}
            </button>
          ))}
        </div>
      </div>

      {/* Auto-save */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Auto-save</label>
        <label style={checkboxLabelStyle}>
          <input
            type="checkbox"
            checked={settings.auto_save}
            onChange={(e) => updateSetting('auto_save', e.target.checked)}
            style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
          />
          <span>Auto-save translations</span>
        </label>
        {settings.auto_save && (
          <div style={{ marginTop: '12px', marginLeft: '26px' }}>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px' }}>
              Interval: {settings.auto_save_interval} seconds
            </div>
            <div style={rangeContainerStyle}>
              <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>10s</span>
              <input
                type="range"
                min="10"
                max="300"
                step="10"
                value={settings.auto_save_interval}
                onChange={(e) => updateSetting('auto_save_interval', Number(e.target.value))}
                style={{ flex: 1, accentColor: 'var(--hc-primary)' }}
              />
              <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>5m</span>
            </div>
          </div>
        )}
      </div>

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

function EditorSettings({ settings, updateSetting }: SettingsTabProps) {
  return (
    <div>
      {/* Font size */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Editor Font Size</label>
        <div style={{ fontSize: '14px', color: 'var(--hc-text)', marginBottom: '8px' }}>
          {settings.font_size}px
        </div>
        <div style={rangeContainerStyle}>
          <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>10</span>
          <input
            type="range"
            min="10"
            max="24"
            value={settings.font_size}
            onChange={(e) => updateSetting('font_size', Number(e.target.value))}
            style={{ flex: 1, accentColor: 'var(--hc-primary)' }}
          />
          <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>24</span>
        </div>
      </div>

      {/* Font family */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Editor Font</label>
        <select
          value={settings.editor_font_family}
          onChange={(e) => updateSetting('editor_font_family', e.target.value)}
          style={selectStyle}
        >
          <option value="JetBrains Mono">JetBrains Mono</option>
          <option value="Fira Code">Fira Code</option>
          <option value="SF Mono">SF Mono</option>
          <option value="Consolas">Consolas</option>
          <option value="Monaco">Monaco</option>
        </select>
      </div>

      {/* Preview toggles */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Preview Options</label>
        <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.show_source_preview}
              onChange={(e) => updateSetting('show_source_preview', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Show source preview</span>
          </label>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.show_target_preview}
              onChange={(e) => updateSetting('show_target_preview', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Show target preview</span>
          </label>
        </div>
      </div>
    </div>
  );
}

function DisplaySettings({ settings, updateSetting }: SettingsTabProps) {
  return (
    <div>
      {/* Whitespace visualization */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Whitespace Visualization</label>
        <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.show_whitespace}
              onChange={(e) => updateSetting('show_whitespace', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Show whitespace characters (spaces, tabs)</span>
          </label>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.show_non_breaking_spaces}
              onChange={(e) => updateSetting('show_non_breaking_spaces', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Show non-breaking spaces</span>
          </label>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.show_paragraph_markers}
              onChange={(e) => updateSetting('show_paragraph_markers', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Show paragraph markers</span>
          </label>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.show_bidi_chars}
              onChange={(e) => updateSetting('show_bidi_chars', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Show bidirectional control characters</span>
          </label>
        </div>
      </div>

      {/* Font settings */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Font Settings</label>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '16px' }}>
          {/* Source font size */}
          <div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px' }}>
              Source Font Size: {settings.source_font_size}px
            </div>
            <input
              type="range"
              min="10"
              max="24"
              value={settings.source_font_size}
              onChange={(e) => updateSetting('source_font_size', Number(e.target.value))}
              style={{ width: '100%', accentColor: 'var(--hc-primary)' }}
            />
          </div>
          {/* Target font size */}
          <div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px' }}>
              Target Font Size: {settings.target_font_size}px
            </div>
            <input
              type="range"
              min="10"
              max="24"
              value={settings.target_font_size}
              onChange={(e) => updateSetting('target_font_size', Number(e.target.value))}
              style={{ width: '100%', accentColor: 'var(--hc-primary)' }}
            />
          </div>
          {/* Source font family */}
          <div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px' }}>
              Source Font
            </div>
            <select
              value={settings.source_font_family}
              onChange={(e) => updateSetting('source_font_family', e.target.value)}
              style={selectStyle}
            >
              <option value="system-ui">System UI</option>
              <option value="'Noto Sans', sans-serif">Noto Sans</option>
              <option value="'Noto Sans JP', sans-serif">Noto Sans JP (Japanese)</option>
              <option value="'Noto Sans KR', sans-serif">Noto Sans KR (Korean)</option>
              <option value="'Noto Sans SC', sans-serif">Noto Sans SC (Chinese Simplified)</option>
              <option value="'Noto Sans TC', sans-serif">Noto Sans TC (Chinese Traditional)</option>
              <option value="Arial, sans-serif">Arial</option>
              <option value="'Times New Roman', serif">Times New Roman</option>
            </select>
          </div>
          {/* Target font family */}
          <div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px' }}>
              Target Font
            </div>
            <select
              value={settings.target_font_family}
              onChange={(e) => updateSetting('target_font_family', e.target.value)}
              style={selectStyle}
            >
              <option value="system-ui">System UI</option>
              <option value="'Noto Sans', sans-serif">Noto Sans</option>
              <option value="'Noto Sans JP', sans-serif">Noto Sans JP (Japanese)</option>
              <option value="'Noto Sans KR', sans-serif">Noto Sans KR (Korean)</option>
              <option value="'Noto Sans SC', sans-serif">Noto Sans SC (Chinese Simplified)</option>
              <option value="'Noto Sans TC', sans-serif">Noto Sans TC (Chinese Traditional)</option>
              <option value="Arial, sans-serif">Arial</option>
              <option value="'Times New Roman', serif">Times New Roman</option>
            </select>
          </div>
        </div>
      </div>

      {/* Editor behavior */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Editor Behavior</label>
        <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.go_to_next_untranslated_after_confirm}
              onChange={(e) => updateSetting('go_to_next_untranslated_after_confirm', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Go to next untranslated segment after confirm</span>
          </label>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.insert_source_on_empty}
              onChange={(e) => updateSetting('insert_source_on_empty', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Insert source text when target is empty</span>
          </label>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.allow_translation_equal_source}
              onChange={(e) => updateSetting('allow_translation_equal_source', e.target.checked)}
              style={{ width: '16px', height: '16px', accentColor: 'var(--hc-primary)' }}
            />
            <span>Allow translation equal to source</span>
          </label>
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
                      <CheckIcon sx={{ fontSize: 12 }} style={{ color: 'white' }} />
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

function MTSettings() {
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
    apiKey: '',
    model: localStorage.getItem('housecat_compat_model') || '',
    testing: false,
    testResult: null as boolean | null,
  });

  // Cloud API keys live in the OS credential store
  const [cloudKeys, setCloudKeys] = useState({ deepl: '', openai: '', loaded: false });
  const keysSaveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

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
        setCloudKeys({ deepl: deepl || '', openai: openai || '', loaded: true });
        setCustomCompat(prev => ({ ...prev, apiKey: compatibleKey }));
        if (!openaiCompatible && legacyCompatibleKey) {
          await secretsApi.set('openai_compatible_api_key', legacyCompatibleKey);
        }
        // Remove values written by older builds now that keys use the OS store.
        localStorage.removeItem('housecat_compat_api_key');
      } catch {
        setCloudKeys(prev => ({ ...prev, loaded: true }));
      }
    };
    loadKeys();
  }, []);

  const saveCloudKey = (provider: 'deepl' | 'openai', value: string) => {
    setCloudKeys(prev => ({ ...prev, [provider]: value }));
    // Debounce keychain writes while typing
    if (keysSaveTimer.current) clearTimeout(keysSaveTimer.current);
    keysSaveTimer.current = setTimeout(async () => {
      try {
        const { secretsApi } = await import('../../lib/api');
        await secretsApi.set(`${provider}_api_key`, value);
      } catch (err) {
        console.error('Failed to save API key:', err);
      }
    }, 600);
  };

  const testCustomEndpoint = async () => {
    setCustomCompat(prev => ({ ...prev, testing: true, testResult: null }));
    try {
      const { mtApi } = await import('../../lib/api');
      const ok = await mtApi.testOpenAICompatibleConnection(
        customCompat.endpoint,
        customCompat.apiKey || undefined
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
              value={customCompat.apiKey}
              onChange={(e) => {
                const v = e.target.value;
                setCustomCompat(prev => ({ ...prev, apiKey: v, testResult: null }));
              }}
              onBlur={() => {
                import('../../lib/api')
                  .then(({ secretsApi }) => secretsApi.set('openai_compatible_api_key', customCompat.apiKey))
                  .catch(err => console.error('Failed to save API key:', err));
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
          placeholder={cloudKeys.loaded ? 'API Key' : 'Loading...'}
          value={cloudKeys.deepl}
          onChange={(e) => saveCloudKey('deepl', e.target.value)}
          disabled={!cloudKeys.loaded}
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
          placeholder={cloudKeys.loaded ? 'API Key' : 'Loading...'}
          value={cloudKeys.openai}
          onChange={(e) => saveCloudKey('openai', e.target.value)}
          disabled={!cloudKeys.loaded}
          style={inputStyle}
        />
        <p style={{ fontSize: '11px', color: 'var(--hc-text-subtle)', marginTop: '6px' }}>
          Stored in the system credential store.
        </p>
      </div>
    </div>
  );
}
