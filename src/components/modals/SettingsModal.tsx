/**
 * Settings Modal
 *
 * Application-wide settings dialog with Atlassian styling.
 */

import { useState } from 'react';
import { useSettingsStore } from '../../stores/settingsStore';
import { useUIStore } from '../../stores/uiStore';
import CloseIcon from '@mui/icons-material/Close';
import type { AppSettings, Theme } from '../../types';

export function SettingsModal() {
  const { settings, saveSettings, isLoading } = useSettingsStore();
  const { closeSettingsModal, setTheme } = useUIStore();
  const [localSettings, setLocalSettings] = useState<AppSettings>(settings);
  const [activeTab, setActiveTab] = useState<'general' | 'editor' | 'display' | 'mt'>('general');

  const handleSave = async () => {
    await saveSettings(localSettings);
    setTheme(localSettings.theme);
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
    { id: 'editor', label: 'Editor' },
    { id: 'display', label: 'Display' },
    { id: 'mt', label: 'Machine Translation' },
  ] as const;

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={closeSettingsModal}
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
            onClick={closeSettingsModal}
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
            onClick={closeSettingsModal}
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
  return (
    <div>
      {/* Theme */}
      <div style={sectionStyle}>
        <label style={labelStyle}>Theme</label>
        <div style={{ display: 'flex', gap: '8px' }}>
          {(['light', 'dark', 'system'] as Theme[]).map((theme) => (
            <button
              key={theme}
              onClick={() => updateSetting('theme', theme)}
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

function MTSettings() {
  const inputStyle: React.CSSProperties = {
    width: '100%',
    padding: '8px 12px',
    fontSize: '14px',
    backgroundColor: 'var(--hc-n0)',
    border: '1px solid var(--hc-n40)',
    borderRadius: '3px',
    color: 'var(--hc-text)',
    outline: 'none',
  };

  const cardStyle: React.CSSProperties = {
    padding: '16px',
    backgroundColor: 'var(--hc-n10)',
    borderRadius: '3px',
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
        Configure machine translation providers for automatic translation suggestions.
      </p>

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
          placeholder="API Key"
          style={inputStyle}
        />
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
          placeholder="API Key"
          style={inputStyle}
        />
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
          Ollama (Local)
        </h4>
        <input
          type="text"
          placeholder="Endpoint (default: http://localhost:11434)"
          style={inputStyle}
        />
      </div>
    </div>
  );
}
