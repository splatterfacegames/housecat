import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SettingsModal } from './SettingsModal';
import { useSettingsStore } from '../../stores/settingsStore';
import { mtApi } from '../../lib/api';

const mocks = vi.hoisted(() => ({ close: vi.fn(), save: vi.fn(), backup: vi.fn(), secret: vi.fn() }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => ({ closeSettingsModal: mocks.close }) }));
vi.mock('../../lib/api', () => ({
  settingsApi: { save: mocks.save, backupDatabase: mocks.backup },
  secretsApi: { get: vi.fn().mockResolvedValue(null), set: mocks.secret },
  mtApi: { detectOllama: vi.fn().mockResolvedValue({ running: false, models: [], endpoint: '' }), detectLmStudio: vi.fn().mockResolvedValue({ running: false, models: [], endpoint: '' }) },
}));
beforeEach(() => {
  vi.clearAllMocks();
  mocks.save.mockResolvedValue(undefined);
  mocks.secret.mockResolvedValue(undefined);
  useSettingsStore.setState({ settings: { ...useSettingsStore.getInitialState().settings, theme: 'light', preferred_languages: ['en', 'de'] }, error: null, isLoading: false });
});
afterEach(cleanup);

describe('HouseCat shared settings', () => {
  it('keeps connected provider model selection and endpoint edits through shared fields', async () => {
    vi.mocked(mtApi.detectLmStudio).mockResolvedValueOnce({ running: true, endpoint: 'http://localhost:1234', models: [{ id: 'model-a' }, { id: 'model-b' }] });
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Machine Translation' }));
    const models = await screen.findByLabelText('LM Studio translation model');
    fireEvent.change(models, { target: { value: 'model-b' } });
    expect(localStorage.getItem('housecat_lmstudio_model')).toBe('model-b');
    fireEvent.change(screen.getByLabelText('Custom endpoint URL'), { target: { value: 'http://localhost:9000/v1' } });
    expect(localStorage.getItem('housecat_compat_endpoint')).toBe('http://localhost:9000/v1');
  });
  it('saves rapid edits to both cloud providers and flushes when leaving the section', async () => {
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Machine Translation' }));
    await waitFor(() => expect((screen.getByLabelText('DeepL API key') as HTMLInputElement).disabled).toBe(false));
    fireEvent.change(screen.getByLabelText('DeepL API key'), { target: { value: 'deepl-secret' } });
    fireEvent.change(screen.getByLabelText('OpenAI API key'), { target: { value: 'openai-secret' } });
    expect((screen.getByLabelText('OpenAI API key') as HTMLInputElement).value).toBe('openai-secret');
    fireEvent.click(screen.getByRole('button', { name: 'General' }));
    await waitFor(() => expect(mocks.secret).toHaveBeenCalledWith('deepl_api_key', 'deepl-secret'));
    await waitFor(() => expect(mocks.secret).toHaveBeenCalledWith('openai_api_key', 'openai-secret'));
  });
  it('keeps failed credential drafts across navigation and offers retry', async () => {
    mocks.secret.mockRejectedValue(new Error('Keychain locked'));
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Machine Translation' }));
    await waitFor(() => expect((screen.getByLabelText('DeepL API key') as HTMLInputElement).disabled).toBe(false));
    fireEvent.change(screen.getByLabelText('DeepL API key'), { target: { value: 'retry-secret' } });
    expect(await screen.findByRole('alert')).toHaveProperty('textContent', expect.stringContaining('Could not save DeepL API key'));
    fireEvent.click(screen.getByRole('button', { name: 'General' }));
    fireEvent.click(screen.getByRole('button', { name: 'Machine Translation' }));
    expect((screen.getByLabelText('DeepL API key') as HTMLInputElement).value).toBe('retry-secret');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(mocks.secret).toHaveBeenCalled());
    expect(mocks.close).not.toHaveBeenCalled();
    mocks.secret.mockResolvedValue(undefined);
    fireEvent.click(screen.getByRole('button', { name: 'Retry credential saves' }));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(mocks.close).toHaveBeenCalledOnce());
  });
  it('persists registered preferences through the existing backend', async () => {
    render(<SettingsModal />);
    await waitFor(() => expect((screen.getByLabelText('Theme') as HTMLSelectElement).value).toBe('light'));
    fireEvent.click(screen.getByLabelText('Auto-save translations'));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.close).toHaveBeenCalledOnce());
    expect(mocks.save).toHaveBeenCalledWith(expect.objectContaining({ auto_save: false, preferred_languages: ['en', 'de'] }));
    expect(useSettingsStore.getState().settings.auto_save).toBe(false);
  });
  it('keeps a failed save open with its draft and error', async () => {
    mocks.save.mockRejectedValue(new Error('Disk unavailable'));
    render(<SettingsModal />);
    fireEvent.change(screen.getByLabelText('Auto-save interval (seconds)'), { target: { value: '120' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'Disk unavailable');
    expect(mocks.close).not.toHaveBeenCalled();
    expect((screen.getByLabelText('Auto-save interval (seconds)') as HTMLInputElement).value).toBe('120');
  });
  it('restores the original theme when cancelling a preview', async () => {
    render(<SettingsModal />);
    await waitFor(() => expect((screen.getByLabelText('Theme') as HTMLSelectElement).value).toBe('light'));
    fireEvent.change(screen.getByLabelText('Theme'), { target: { value: 'dark' } });
    expect(document.documentElement.getAttribute('data-theme')).toBe('dark');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(document.documentElement.getAttribute('data-theme')).toBe('light');
    expect(mocks.save).not.toHaveBeenCalled();
  });
  it('retains language drafts across navigation and saves them independently', async () => {
    render(<SettingsModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Languages' }));
    fireEvent.click(screen.getByRole('button', { name: 'Japanese ja' }));
    fireEvent.click(screen.getByRole('button', { name: 'General' }));
    fireEvent.click(screen.getByRole('button', { name: 'Languages' }));
    expect(screen.getByRole('button', { name: 'Japanese ja' }).getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(screen.getByRole('button', { name: 'Save languages' }));
    await screen.findByText('Languages saved.');
    expect(useSettingsStore.getState().settings.preferred_languages).toEqual(['en', 'de', 'ja']);
    expect(mocks.close).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Backups' }));
    expect(screen.getByRole('button', { name: 'Back up now' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Machine Translation' }));
    expect(await screen.findByText('DeepL')).toBeTruthy();
    expect(screen.getByText('OpenAI')).toBeTruthy();
  });
});
