/**
 * Settings Modal
 * 
 * Application-wide settings dialog.
 */

import { useState } from 'react';
import { useSettingsStore } from '../../stores/settingsStore';
import { useUIStore } from '../../stores/uiStore';
import { XMarkIcon } from '@heroicons/react/24/outline';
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

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black bg-opacity-50">
      <div className="w-full max-w-2xl bg-surface-100 dark:bg-surface-700 rounded-lg shadow-xl">
        {/* Header */}
        <div className="flex items-center justify-between p-4 border-b border-surface-300 dark:border-surface-600">
          <h2 className="text-lg font-medium text-surface-900 dark:text-surface-100">
            Settings
          </h2>
          <button
            onClick={closeSettingsModal}
            className="p-1 rounded hover:bg-surface-200 dark:hover:bg-surface-600 text-surface-700 dark:text-surface-300"
          >
            <XMarkIcon className="w-5 h-5" />
          </button>
        </div>

        {/* Tabs */}
        <div className="flex border-b border-surface-300 dark:border-surface-600">
          {(['general', 'editor', 'display', 'mt'] as const).map((tab) => (
            <button
              key={tab}
              onClick={() => setActiveTab(tab)}
              className={`px-4 py-2 text-sm font-medium capitalize transition-colors ${
                activeTab === tab
                  ? 'text-primary dark:text-primary-300 border-b-2 border-primary dark:border-primary-300'
                  : 'text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100'
              }`}
            >
              {tab === 'mt' ? 'Machine Translation' : tab}
            </button>
          ))}
        </div>

        {/* Content */}
        <div className="p-6 max-h-96 overflow-y-auto">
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
        <div className="flex justify-end gap-2 p-4 border-t border-surface-300 dark:border-surface-600">
          <button
            onClick={closeSettingsModal}
            className="px-4 py-2 text-sm text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100"
          >
            Cancel
          </button>
          <button
            onClick={handleSave}
            disabled={isLoading}
            className="px-4 py-2 text-sm bg-primary dark:bg-primary-300 text-white rounded hover:opacity-90 disabled:opacity-50"
          >
            {isLoading ? 'Saving...' : 'Save'}
          </button>
        </div>
      </div>
    </div>
  );
}

interface SettingsTabProps {
  settings: AppSettings;
  updateSetting: <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => void;
}

function GeneralSettings({ settings, updateSetting }: SettingsTabProps) {
  return (
    <div className="space-y-6">
      {/* Theme */}
      <div>
        <label className="block text-sm font-medium text-surface-900 dark:text-surface-100 mb-2">
          Theme
        </label>
        <div className="flex gap-2">
          {(['dark', 'light', 'system'] as Theme[]).map((theme) => (
            <button
              key={theme}
              onClick={() => updateSetting('theme', theme)}
              className={`px-4 py-2 text-sm rounded capitalize ${
                settings.theme === theme
                  ? 'bg-primary dark:bg-primary-300 text-white'
                  : 'bg-surface-200 dark:bg-surface-800 text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100'
              }`}
            >
              {theme}
            </button>
          ))}
        </div>
      </div>

      {/* Auto-save */}
      <div>
        <label className="flex items-center gap-3">
          <input
            type="checkbox"
            checked={settings.auto_save}
            onChange={(e) => updateSetting('auto_save', e.target.checked)}
            className="w-4 h-4"
          />
          <span className="text-sm text-surface-900 dark:text-surface-100">
            Auto-save translations
          </span>
        </label>
        {settings.auto_save && (
          <div className="mt-2 ml-7">
            <label className="text-xs text-surface-700 dark:text-surface-300">
              Interval: {settings.auto_save_interval} seconds
            </label>
            <input
              type="range"
              min="10"
              max="300"
              step="10"
              value={settings.auto_save_interval}
              onChange={(e) => updateSetting('auto_save_interval', Number(e.target.value))}
              className="w-full mt-1"
            />
          </div>
        )}
      </div>
    </div>
  );
}

function EditorSettings({ settings, updateSetting }: SettingsTabProps) {
  return (
    <div className="space-y-6">
      {/* Font size */}
      <div>
        <label className="block text-sm font-medium text-surface-900 dark:text-surface-100 mb-2">
          Font Size: {settings.font_size}px
        </label>
        <input
          type="range"
          min="10"
          max="24"
          value={settings.font_size}
          onChange={(e) => updateSetting('font_size', Number(e.target.value))}
          className="w-full"
        />
      </div>

      {/* Font family */}
      <div>
        <label className="block text-sm font-medium text-surface-900 dark:text-surface-100 mb-2">
          Editor Font
        </label>
        <select
          value={settings.editor_font_family}
          onChange={(e) => updateSetting('editor_font_family', e.target.value)}
          className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
        >
          <option value="JetBrains Mono">JetBrains Mono</option>
          <option value="Fira Code">Fira Code</option>
          <option value="SF Mono">SF Mono</option>
          <option value="Consolas">Consolas</option>
          <option value="Monaco">Monaco</option>
        </select>
      </div>

      {/* Preview toggles */}
      <div className="space-y-3">
        <label className="flex items-center gap-3">
          <input
            type="checkbox"
            checked={settings.show_source_preview}
            onChange={(e) => updateSetting('show_source_preview', e.target.checked)}
            className="w-4 h-4"
          />
          <span className="text-sm text-surface-900 dark:text-surface-100">
            Show source preview
          </span>
        </label>
        <label className="flex items-center gap-3">
          <input
            type="checkbox"
            checked={settings.show_target_preview}
            onChange={(e) => updateSetting('show_target_preview', e.target.checked)}
            className="w-4 h-4"
          />
          <span className="text-sm text-surface-900 dark:text-surface-100">
            Show target preview
          </span>
        </label>
      </div>
    </div>
  );
}

function DisplaySettings({ settings, updateSetting }: SettingsTabProps) {
  return (
    <div className="space-y-6">
      {/* Whitespace visualization */}
      <div>
        <h4 className="text-sm font-medium text-surface-900 dark:text-surface-100 mb-3">
          Whitespace Visualization
        </h4>
        <div className="space-y-3">
          <label className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={settings.show_whitespace}
              onChange={(e) => updateSetting('show_whitespace', e.target.checked)}
              className="w-4 h-4"
            />
            <span className="text-sm text-surface-900 dark:text-surface-100">
              Show whitespace characters (spaces, tabs)
            </span>
          </label>
          <label className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={settings.show_non_breaking_spaces}
              onChange={(e) => updateSetting('show_non_breaking_spaces', e.target.checked)}
              className="w-4 h-4"
            />
            <span className="text-sm text-surface-900 dark:text-surface-100">
              Show non-breaking spaces
            </span>
          </label>
          <label className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={settings.show_paragraph_markers}
              onChange={(e) => updateSetting('show_paragraph_markers', e.target.checked)}
              className="w-4 h-4"
            />
            <span className="text-sm text-surface-900 dark:text-surface-100">
              Show paragraph markers
            </span>
          </label>
          <label className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={settings.show_bidi_chars}
              onChange={(e) => updateSetting('show_bidi_chars', e.target.checked)}
              className="w-4 h-4"
            />
            <span className="text-sm text-surface-900 dark:text-surface-100">
              Show bidirectional control characters (LRM, RLM, etc.)
            </span>
          </label>
        </div>
      </div>

      {/* Font settings */}
      <div>
        <h4 className="text-sm font-medium text-surface-900 dark:text-surface-100 mb-3">
          Font Settings
        </h4>
        <div className="grid grid-cols-2 gap-4">
          {/* Source font size */}
          <div>
            <label className="block text-xs text-surface-700 dark:text-surface-300 mb-1">
              Source Font Size: {settings.source_font_size}px
            </label>
            <input
              type="range"
              min="10"
              max="24"
              value={settings.source_font_size}
              onChange={(e) => updateSetting('source_font_size', Number(e.target.value))}
              className="w-full"
            />
          </div>
          {/* Target font size */}
          <div>
            <label className="block text-xs text-surface-700 dark:text-surface-300 mb-1">
              Target Font Size: {settings.target_font_size}px
            </label>
            <input
              type="range"
              min="10"
              max="24"
              value={settings.target_font_size}
              onChange={(e) => updateSetting('target_font_size', Number(e.target.value))}
              className="w-full"
            />
          </div>
          {/* Source font family */}
          <div>
            <label className="block text-xs text-surface-700 dark:text-surface-300 mb-1">
              Source Font
            </label>
            <select
              value={settings.source_font_family}
              onChange={(e) => updateSetting('source_font_family', e.target.value)}
              className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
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
            <label className="block text-xs text-surface-700 dark:text-surface-300 mb-1">
              Target Font
            </label>
            <select
              value={settings.target_font_family}
              onChange={(e) => updateSetting('target_font_family', e.target.value)}
              className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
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
      <div>
        <h4 className="text-sm font-medium text-surface-900 dark:text-surface-100 mb-3">
          Editor Behavior
        </h4>
        <div className="space-y-3">
          <label className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={settings.go_to_next_untranslated_after_confirm}
              onChange={(e) => updateSetting('go_to_next_untranslated_after_confirm', e.target.checked)}
              className="w-4 h-4"
            />
            <span className="text-sm text-surface-900 dark:text-surface-100">
              Go to next untranslated segment after confirm
            </span>
          </label>
          <label className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={settings.insert_source_on_empty}
              onChange={(e) => updateSetting('insert_source_on_empty', e.target.checked)}
              className="w-4 h-4"
            />
            <span className="text-sm text-surface-900 dark:text-surface-100">
              Insert source text when target is empty
            </span>
          </label>
          <label className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={settings.allow_translation_equal_source}
              onChange={(e) => updateSetting('allow_translation_equal_source', e.target.checked)}
              className="w-4 h-4"
            />
            <span className="text-sm text-surface-900 dark:text-surface-100">
              Allow translation equal to source
            </span>
          </label>
        </div>
      </div>
    </div>
  );
}

function MTSettings() {
  // TODO: Implement MT settings
  return (
    <div className="space-y-6">
      <p className="text-sm text-surface-500 dark:text-surface-500">
        Machine translation settings will be available here.
      </p>
      
      <div className="space-y-4">
        <div className="p-4 bg-surface-200 dark:bg-surface-800 rounded-lg">
          <h4 className="font-medium text-surface-900 dark:text-surface-100 mb-2">DeepL</h4>
          <input
            type="password"
            placeholder="API Key"
            className="w-full px-3 py-2 bg-surface-100 dark:bg-surface-700 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
          />
        </div>

        <div className="p-4 bg-surface-200 dark:bg-surface-800 rounded-lg">
          <h4 className="font-medium text-surface-900 dark:text-surface-100 mb-2">OpenAI</h4>
          <input
            type="password"
            placeholder="API Key"
            className="w-full px-3 py-2 bg-surface-100 dark:bg-surface-700 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
          />
        </div>

        <div className="p-4 bg-surface-200 dark:bg-surface-800 rounded-lg">
          <h4 className="font-medium text-surface-900 dark:text-surface-100 mb-2">Ollama (Local)</h4>
          <input
            type="text"
            placeholder="Endpoint (default: http://localhost:11434)"
            className="w-full px-3 py-2 bg-surface-100 dark:bg-surface-700 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
          />
        </div>
      </div>
    </div>
  );
}
