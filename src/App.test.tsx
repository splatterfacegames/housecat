import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import App from './App';
import { projectApi, settingsApi } from './lib/api';
import { useAuthStore } from './stores/authStore';
import { useProjectStore } from './stores/projectStore';
import { useSettingsStore } from './stores/settingsStore';
import type { AppSettings } from './types';

const initialSettings: AppSettings = {
  theme: 'dark',
  language: 'en',
  auto_save: true,
  auto_save_interval: 60,
  show_source_preview: true,
  show_target_preview: true,
  font_size: 14,
  editor_font_family: 'system-ui',
  show_whitespace: false,
  show_non_breaking_spaces: false,
  show_bidi_chars: false,
  show_paragraph_markers: false,
  source_font_size: 14,
  target_font_size: 14,
  source_font_family: 'system-ui',
  target_font_family: 'system-ui',
  go_to_next_untranslated_after_confirm: true,
  insert_source_on_empty: false,
  allow_translation_equal_source: true,
  setup_completed: false,
  preferred_languages: [],
};

describe('first-run setup', () => {
  beforeEach(() => {
    vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
    useAuthStore.setState({ isAuthenticated: true, isLoading: false, error: null });
    useProjectStore.setState({ projects: [], currentProject: null, currentFile: null, files: [], isLoading: false, error: null });
    useSettingsStore.setState({ settings: initialSettings, isLoading: false, error: null });
    vi.spyOn(settingsApi, 'get').mockResolvedValue(initialSettings);
    vi.spyOn(settingsApi, 'save').mockResolvedValue();
    vi.spyOn(projectApi, 'list').mockResolvedValue([]);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it('renders the project welcome screen after setup completes', async () => {
    render(<App />);

    expect(await screen.findByText('Welcome to HouseCat')).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Get Started' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'English en' }));
    expect(screen.getByRole('button', { name: 'English en' }).getAttribute('aria-pressed')).toBe('true');
    expect((screen.getByRole('button', { name: 'Get Started' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'French Français fr' }));
    fireEvent.click(screen.getByRole('button', { name: 'Get Started' }));

    await waitFor(() => expect(settingsApi.save).toHaveBeenCalledOnce());
    expect(await screen.findByText('No projects yet')).toBeTruthy();
    expect(screen.getByText('HouseCat')).toBeTruthy();
    expect(screen.getByText('No project open')).toBeTruthy();
    expect(screen.queryByText('Welcome to HouseCat')).toBeNull();
  });
});
