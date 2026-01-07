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
          set({ settings, isLoading: false });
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
