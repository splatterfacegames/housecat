import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Project } from './types';
import { useProjectStore } from './stores/projectStore';
import { useAuthStore } from './stores/authStore';
import { useSettingsStore } from './stores/settingsStore';
const bridge = vi.hoisted(() => ({
  enabled: vi.fn(), acknowledgeReady: vi.fn().mockResolvedValue(undefined), returnToMain: vi.fn(), onLayoutChange: vi.fn(), retry: vi.fn().mockResolvedValue(undefined), readinessRevision: 0, clearError: vi.fn().mockResolvedValue(undefined),
  native: true, runtime: {}, state: { host: null as unknown, ready: false, busy: false, error: null as string | null, ownsWorkspace: false },
}));
vi.mock('./hooks/useNativeWorkspace', () => ({ useNativeWorkspace: (enabled: boolean) => { bridge.enabled(enabled); return bridge; } }));
import App from './App';

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
  bridge.state = { host: null, ready: false, busy: false, error: null, ownsWorkspace: false };
  bridge.acknowledgeReady.mockClear();
  useAuthStore.setState({ isAuthenticated: true, isLoading: false });
  useSettingsStore.setState({ settings: { ...useSettingsStore.getState().settings, setup_completed: true }, isLoading: false });
  useProjectStore.setState({ currentProject: { id: 'p1', name: 'Native project', source_lang: 'en', target_lang: 'fr', settings: {}, stats: { translated_segments: 0, total_segments: 0 } } as Project, currentFile: null, isTransitioning: false });
  vi.spyOn(useAuthStore.getState(), 'checkAuth').mockResolvedValue();
  vi.spyOn(useSettingsStore.getState(), 'loadSettings').mockResolvedValue();
  vi.spyOn(useProjectStore.getState(), 'loadProjects').mockResolvedValue();
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });
it('keeps the project workspace unavailable until native authority connects', () => {
  render(<App />);
  expect(screen.getByText('Connecting workspace…')).toBeTruthy();
  expect(screen.queryByRole('menubar')).toBeNull();
  expect(bridge.acknowledgeReady).not.toHaveBeenCalled();
});
it('renders the authoritative empty shell before acknowledging readiness and surfaces failures', async () => {
  bridge.state.host = { identity: { secondary: false }, persistenceScope: { workspaceId: 'p1', windowId: 'host-child' }, ownedPanelIds: [], subscribeOwnedPanels: () => () => {}, detachPanel: vi.fn() };
  bridge.state.error = 'Could not hydrate the current segment';
  bridge.acknowledgeReady.mockImplementation(async () => { expect(screen.getByRole('menubar')).toBeTruthy(); });
  render(<App />);
  await waitFor(() => expect(bridge.acknowledgeReady).toHaveBeenCalledOnce());
  expect(screen.getByRole('alert').textContent).toContain('Could not hydrate');
  const retry = screen.getByRole('button', { name: 'Retry connection' });
  expect(document.activeElement).toBe(retry);
  expect(fireEvent.keyDown(retry, { key: 'Enter' })).toBe(true);
  fireEvent.keyDown(document.body, { key: 'Tab' });
  expect(document.activeElement).toBe(retry);
  expect(screen.queryByRole('textbox', { name: /Target/i })).toBeNull();
});

it('keeps recovery usable while a failed native startup freezes other input', () => {
  bridge.state.error = 'Hydration failed';
  render(<App />);
  fireEvent.click(screen.getByRole('button', { name: 'Retry connection' }));
  expect(bridge.retry).toHaveBeenCalledOnce();
});

it('offers dismissal for a ready session error without reconnecting', () => {
  bridge.state.ready = true;
  bridge.state.error = 'Secondary windows or pending transfers remain';
  render(<App />);
  fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
  expect(bridge.clearError).toHaveBeenCalledOnce();
  expect(screen.queryByRole('button', { name: 'Retry connection' })).toBeNull();
});

it('keeps native ownership alive while application settings are being saved', () => {
  render(<App />);
  act(() => useSettingsStore.setState({ isLoading: true }));
  expect(bridge.enabled).toHaveBeenLastCalledWith(true);
});
