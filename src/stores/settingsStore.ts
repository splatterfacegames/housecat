/**
 * Settings Store
 * 
 * Manages application settings including theme, MT configuration,
 * keyboard shortcuts, and other user preferences.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { AppSettings, Theme } from '../types';
import { settingsApi } from '../lib/api';

interface SettingsState {
  // State
  settings: AppSettings;
  isLoading: boolean;
  error: string | null;
  dataDirectory: string | null;

  // Actions
  loadSettings: () => Promise<void>;
  saveSettings: (settings: Partial<AppSettings>) => Promise<void>;
  
  // Quick setters
  setTheme: (theme: Theme) => Promise<void>;
  setFontSize: (size: number) => Promise<void>;
  setAutoSave: (enabled: boolean) => Promise<void>;
  setAutoSaveInterval: (interval: number) => Promise<void>;
  
  // Display options setters
  setShowWhitespace: (show: boolean) => Promise<void>;
  setShowNonBreakingSpaces: (show: boolean) => Promise<void>;
  setShowBidiChars: (show: boolean) => Promise<void>;
  setShowParagraphMarkers: (show: boolean) => Promise<void>;
  setSourceFontSize: (size: number) => Promise<void>;
  setTargetFontSize: (size: number) => Promise<void>;
  setSourceFontFamily: (family: string) => Promise<void>;
  setTargetFontFamily: (family: string) => Promise<void>;
  
  // Editor behavior setters
  setGoToNextUntranslatedAfterConfirm: (enabled: boolean) => Promise<void>;
  setInsertSourceOnEmpty: (enabled: boolean) => Promise<void>;
  
  // Data directory
  loadDataDirectory: () => Promise<void>;
  
  // Utility
  clearError: () => void;
}

const defaultSettings: AppSettings = {
  theme: 'dark',
  language: 'en',
  auto_save: true,
  auto_save_interval: 60,
  show_source_preview: true,
  show_target_preview: true,
  font_size: 14,
  editor_font_family: 'JetBrains Mono',
  
  // Display options (OmegaT-style)
  show_whitespace: false,
  show_non_breaking_spaces: false,
  show_bidi_chars: false,
  show_paragraph_markers: false,
  source_font_size: 14,
  target_font_size: 14,
  source_font_family: 'system-ui',
  target_font_family: 'system-ui',
  
  // Editor behavior
  go_to_next_untranslated_after_confirm: true,
  insert_source_on_empty: false,
  allow_translation_equal_source: true,
  ollama_endpoint: 'http://localhost:11434',
  openai_compatible_endpoint: '',
  openai_compatible_model: '',
};

export const useSettingsStore = create<SettingsState>()(
  devtools(
    (set, get) => ({
      // Initial state
      settings: defaultSettings,
      isLoading: false,
      error: null,
      dataDirectory: null,

      // Load settings from backend
      loadSettings: async () => {
        set({ isLoading: true, error: null });
        try {
          const settings = await settingsApi.get();
          // Merged over the defaults so a payload from an older build cannot
          // turn a setting into `undefined`
          set({ settings: { ...defaultSettings, ...settings }, isLoading: false });
        } catch (error) {
          // Use defaults if loading fails
          set({
            settings: defaultSettings,
            error: error instanceof Error ? error.message : 'Failed to load settings',
            isLoading: false,
          });
        }
      },

      // Save settings to backend
      saveSettings: async (partialSettings) => {
        const { settings } = get();
        const newSettings = { ...settings, ...partialSettings };
        
        set({ isLoading: true, error: null });
        try {
          await settingsApi.save(newSettings);
          set({ settings: newSettings, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to save settings',
            isLoading: false,
          });
        }
      },

      // Quick setters
      setTheme: async (theme) => {
        await get().saveSettings({ theme });
      },

      setFontSize: async (font_size) => {
        await get().saveSettings({ font_size });
      },

      setAutoSave: async (auto_save) => {
        await get().saveSettings({ auto_save });
      },

      setAutoSaveInterval: async (auto_save_interval) => {
        await get().saveSettings({ auto_save_interval });
      },

      // Display options setters
      setShowWhitespace: async (show_whitespace) => {
        await get().saveSettings({ show_whitespace });
      },

      setShowNonBreakingSpaces: async (show_non_breaking_spaces) => {
        await get().saveSettings({ show_non_breaking_spaces });
      },

      setShowBidiChars: async (show_bidi_chars) => {
        await get().saveSettings({ show_bidi_chars });
      },

      setShowParagraphMarkers: async (show_paragraph_markers) => {
        await get().saveSettings({ show_paragraph_markers });
      },

      setSourceFontSize: async (source_font_size) => {
        await get().saveSettings({ source_font_size });
      },

      setTargetFontSize: async (target_font_size) => {
        await get().saveSettings({ target_font_size });
      },

      setSourceFontFamily: async (source_font_family) => {
        await get().saveSettings({ source_font_family });
      },

      setTargetFontFamily: async (target_font_family) => {
        await get().saveSettings({ target_font_family });
      },

      // Editor behavior setters
      setGoToNextUntranslatedAfterConfirm: async (go_to_next_untranslated_after_confirm) => {
        await get().saveSettings({ go_to_next_untranslated_after_confirm });
      },

      setInsertSourceOnEmpty: async (insert_source_on_empty) => {
        await get().saveSettings({ insert_source_on_empty });
      },

      // Load data directory
      loadDataDirectory: async () => {
        try {
          const dataDirectory = await settingsApi.getDataDirectory();
          set({ dataDirectory });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to get data directory',
          });
        }
      },

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'settings-store' }
  )
);
