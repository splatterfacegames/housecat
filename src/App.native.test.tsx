import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { StrictMode } from 'react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Project } from './types';
import { useProjectStore } from './stores/projectStore';
import { useAuthStore } from './stores/authStore';
import { useSettingsStore } from './stores/settingsStore';
import { useEditorStore } from './stores/editorStore';
import { useUIStore } from './stores/uiStore';
import { useTmStore } from './stores/tmStore';
import { useVoiceStore } from './stores/voiceStore';
import * as api from './lib/api';
import * as tauri from './lib/tauri';
import type { Segment } from './types';
const bridge = vi.hoisted(() => ({
  enabled: vi.fn(), acknowledgeReady: vi.fn().mockResolvedValue(undefined), returnToMain: vi.fn(), onLayoutChange: vi.fn(), retry: vi.fn().mockResolvedValue(undefined), readinessRevision: 0, clearError: vi.fn().mockResolvedValue(undefined),
  native: true, runtime: {}, state: { host: null as unknown, ready: false, busy: false, error: null as string | null, ownsWorkspace: false },
}));
const nativeInvoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke: nativeInvoke }));
vi.mock('./hooks/useNativeWorkspace', () => ({ useNativeWorkspace: (enabled: boolean) => { bridge.enabled(enabled); return bridge; } }));
import App from './App';

beforeEach(() => {
  useUIStore.setState({ addGlossaryTermModalOpen: false });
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
afterEach(() => { cleanup(); delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__; vi.restoreAllMocks(); vi.unstubAllGlobals(); });
it('opens Add Term from a glossary-only secondary without mounting the editor', async () => {
  useUIStore.setState({ currentView: 'editor', addGlossaryTermModalOpen: false });
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  vi.spyOn(api.glossaryApi, 'list').mockResolvedValue([]);
  bridge.state = { host: { identity: { secondary: true }, persistenceScope: { workspaceId: 'p1', windowId: 'glossary-child' },
    ownedPanelIds: ['housecat.tool.glossary'], subscribeOwnedPanels: () => () => {}, detachPanel: vi.fn() }, ready: true, busy: false, error: null, ownsWorkspace: false };
  const view = render(<App />);
  expect(screen.queryByPlaceholderText('Enter translation...')).toBeNull();
  fireEvent.click(screen.getByTitle('Add new term (Ctrl+Shift+G)'));
  expect(await screen.findByRole('dialog', { name: /Add.*Term/i })).toBeTruthy();
  expect(screen.queryByPlaceholderText('Enter translation...')).toBeNull();
  bridge.state = { ...bridge.state, busy: true }; view.rerender(<App />);
  const dialog = screen.getByRole('dialog', { name: /Add.*Term/i });
  expect(fireEvent.click(within(dialog).getByRole('button', { name: 'Close' }))).toBe(false);
  expect(useUIStore.getState().addGlossaryTermModalOpen).toBe(true);
  act(() => useUIStore.setState({ addGlossaryTermModalOpen: false }));
});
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

it('renders actual Settings after a native dirty save, confirmation, and next-segment navigation', async () => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  useUIStore.setState({ currentView: 'editor', settingsModalOpen: false });
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  const segment: Segment = { id: 's1', revision: 1, project_id: 'p1', file_id: 'f1', segment_number: 0, source: 'Hello', target: 'Bonjour', status: 'translated', locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' };
  const nextSegment: Segment = { ...segment, id: 's2', segment_number: 1, source: 'Goodbye', target: '', status: 'draft' };
  useEditorStore.setState({ segments: [segment, nextSegment], filteredSegments: [segment, nextSegment], currentSegment: segment, currentSegmentIndex: 0, editingTarget: 'Bonjour' });
  bridge.state = { host: { identity: { secondary: false }, persistenceScope: { workspaceId: 'p1', windowId: 'main' }, ownedPanelIds: ['housecat.workspace', 'housecat.tool.qa'], subscribeOwnedPanels: () => () => {}, detachPanel: vi.fn() }, ready: true, busy: false, error: null, ownsWorkspace: true };
  vi.spyOn(tauri, 'isTauri').mockReturnValue(true);
  (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = { invoke: nativeInvoke };
  vi.spyOn(tauri, 'listen').mockResolvedValue(() => {});
  nativeInvoke.mockImplementation(async (command, args) => {
    if (command === 'run_qa_check') return { segment_id: args.segmentId, passed: args.segmentId !== 's2', max_severity: args.segmentId === 's2' ? 'error' : null, issues: args.segmentId === 's2' ? [{ rule_id: 'empty_target', rule_name: 'Empty Translation', category: 'completeness', severity: 'error', message: 'Native empty target warning', source_span: null, target_span: null, suggestion: null, auto_fixable: false }] : [] };
    if (command === 'run_batch_qa') return { total_segments: 2, segments_with_errors: 1, segments_with_warnings: 0, segments_passed: 1, category_summary: {}, results: [{ segment_id: 's2', passed: false, max_severity: 'error', issues: [{ rule_id: 'empty_target', rule_name: 'Empty Translation', category: 'completeness', severity: 'error', message: 'Native batch empty target', source_span: null, target_span: null, suggestion: null, auto_fixable: false }] }] };
    throw new Error(`Unexpected native command: ${command}`);
  });
  vi.spyOn(api, 'isBrowserMode').mockReturnValue(false);
  vi.spyOn(api.segmentApi, 'applyEdit').mockImplementation(async request => ({ operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: { changed: true, segment: { segment_id: 's1', revision: request.expected_revision + 1, target: 'Salut', status: request.patch.status && request.patch.status !== 'keep' ? request.patch.status.set : 'translated', locked: false, staged: false, notes: [], match_info: null, voice: { speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null }, modified_by: null } } } } }));
  vi.spyOn(api.secretsApi, 'get').mockResolvedValue(null);
  vi.spyOn(api.segmentApi, 'getWithContext').mockResolvedValue({ previous: segment, current: nextSegment });
  vi.spyOn(useProjectStore.getState(), 'refreshStats').mockResolvedValue();
  vi.spyOn(useTmStore.getState(), 'findMatches').mockResolvedValue();
  vi.spyOn(useVoiceStore.getState(), 'setProjectId').mockImplementation(() => {});
  render(<StrictMode><App /></StrictMode>);
  fireEvent.change(screen.getByPlaceholderText('Enter translation...'), { target: { value: 'Salut' } });
  expect(useEditorStore.getState().isDirty).toBe(true);
  fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
  await waitFor(() => expect(useEditorStore.getState().currentSegment?.id).toBe('s2'));
  expect(useEditorStore.getState().segments[0]).toEqual(expect.objectContaining({ revision: 3, target: 'Salut', status: 'reviewed' }));
  expect(api.segmentApi.applyEdit).toHaveBeenCalledTimes(2);
  expect(useEditorStore.getState().editingTarget).toBe('');
  expect(await screen.findByText('Native empty target warning')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
  expect(await screen.findByRole('dialog', { name: 'Settings' })).toBeTruthy();
  expect(await screen.findByLabelText('Theme')).toBeTruthy();
  expect(screen.getByPlaceholderText('Enter translation...')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  act(() => useUIStore.getState().openBatchQaModal());
  const batch = await screen.findByRole('dialog', { name: 'Check Issues' });
  expect(await within(batch).findByText('Native batch empty target')).toBeTruthy();
  expect(within(batch).getByText('empty target')).toBeTruthy();
});
