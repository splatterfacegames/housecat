import { beforeEach, describe, expect, it, vi } from 'vitest';
import { settingsApi } from '../lib/api';
import { useSettingsStore } from './settingsStore';
import type { AppSettings } from '../types';

const defaults = { ...useSettingsStore.getState().settings };

const resetState = () =>
  useSettingsStore.setState({
    settings: { ...defaults },
    isLoading: false,
    error: null,
    dataDirectory: null,
  });

describe('settings store', () => {
  beforeEach(() => {
    resetState();
    vi.restoreAllMocks();
  });

  it('merges a partial backend payload over the defaults', async () => {
    // An older build may persist only a subset of keys; nothing may become undefined.
    vi.spyOn(settingsApi, 'get').mockResolvedValue({ theme: 'light' } as AppSettings);
    await useSettingsStore.getState().loadSettings();
    const { settings } = useSettingsStore.getState();
    expect(settings.theme).toBe('light');
    for (const key of Object.keys(defaults) as Array<keyof AppSettings>) {
      expect(settings[key], `setting ${key}`).not.toBeUndefined();
    }
  });

  it('falls back to defaults and records the error when loading fails', async () => {
    useSettingsStore.setState({ settings: { ...defaults, font_size: 22 } });
    vi.spyOn(settingsApi, 'get').mockRejectedValue(new Error('db unavailable'));
    await useSettingsStore.getState().loadSettings();
    const state = useSettingsStore.getState();
    expect(state.settings).toEqual(defaults);
    expect(state.error).toBe('db unavailable');
    expect(state.isLoading).toBe(false);
  });

  it('saves a merged settings object', async () => {
    const save = vi.spyOn(settingsApi, 'save').mockResolvedValue();
    await useSettingsStore.getState().saveSettings({ font_size: 20 });
    expect(save).toHaveBeenCalledWith({ ...defaults, font_size: 20 });
    expect(useSettingsStore.getState().settings.font_size).toBe(20);
    expect(useSettingsStore.getState().isLoading).toBe(false);
  });

  it('keeps the previous settings when saving fails', async () => {
    vi.spyOn(settingsApi, 'save').mockRejectedValue(new Error('write failed'));
    await useSettingsStore.getState().saveSettings({ theme: 'light' });
    const state = useSettingsStore.getState();
    expect(state.settings.theme).toBe(defaults.theme);
    expect(state.error).toBe('write failed');
    expect(state.isLoading).toBe(false);
  });

  it('routes the quick setters through saveSettings', async () => {
    const save = vi.spyOn(settingsApi, 'save').mockResolvedValue();
    await useSettingsStore.getState().setTheme('light');
    expect(save).toHaveBeenLastCalledWith({ ...defaults, theme: 'light' });
    await useSettingsStore.getState().setGoToNextUntranslatedAfterConfirm(false);
    expect(save).toHaveBeenLastCalledWith(
      expect.objectContaining({ go_to_next_untranslated_after_confirm: false })
    );
  });

  it('stores the data directory, or records an error', async () => {
    vi.spyOn(settingsApi, 'getDataDirectory').mockResolvedValue('/data/housecat');
    await useSettingsStore.getState().loadDataDirectory();
    expect(useSettingsStore.getState().dataDirectory).toBe('/data/housecat');

    vi.spyOn(settingsApi, 'getDataDirectory').mockRejectedValue(new Error('no path'));
    await useSettingsStore.getState().loadDataDirectory();
    expect(useSettingsStore.getState().error).toBe('no path');
  });

  it('clears the error', async () => {
    vi.spyOn(settingsApi, 'get').mockRejectedValue(new Error('boom'));
    await useSettingsStore.getState().loadSettings();
    useSettingsStore.getState().clearError();
    expect(useSettingsStore.getState().error).toBeNull();
  });
});
