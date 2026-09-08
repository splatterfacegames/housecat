import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { BatchRecoveryPhase } from './types/batchRecovery';

const mocks = vi.hoisted(() => ({
  recovery: null as BatchRecoveryPhase | null,
  retryRecovery: vi.fn(async () => {}),
  retryConnection: vi.fn(async () => {}),
  acknowledgeReady: vi.fn(async () => {}),
  editorAction: vi.fn(),
}));

vi.mock('./hooks/useAppTheme', () => ({ useAppTheme: () => 'dark' }));
vi.mock('./hooks/useNativeWorkspace', () => ({
  useNativeWorkspace: () => ({
    native: true,
    runtime: {},
    state: {
      host: { identity: { secondary: false } },
      ready: false,
      busy: false,
      error: null,
      ownsWorkspace: true,
      acceptedWorkspace: true,
      writableWorkspace: false,
    },
    acknowledgeReady: mocks.acknowledgeReady,
    retryRecovery: mocks.retryRecovery,
    retry: mocks.retryConnection,
    clearError: vi.fn(),
    returnToMain: vi.fn(),
    onLayoutChange: vi.fn(),
    readinessRevision: 0,
  }),
}));
vi.mock('./hooks/useEditorWorkspaceData', () => ({ useEditorWorkspaceData: vi.fn() }));
vi.mock('./lib/windowHost', () => ({ isSecondaryHostRoute: () => false }));
vi.mock('./hooks', () => ({ useKeyboardShortcuts: vi.fn() }));
vi.mock('./stores/uiStore', () => ({ useUIStore: () => ({
  currentView: 'editor', settingsModalOpen: false, newProjectModalOpen: false,
  newTmModalOpen: false, newTmInitialType: null, newGlossaryModalOpen: false,
  importFileModalOpen: false, exportFileModalOpen: false, exportFileContext: null,
  closeExportFileModal: vi.fn(),
}) }));
vi.mock('./stores/settingsStore', () => ({ useSettingsStore: () => ({ loadSettings: vi.fn() }) }));
vi.mock('./stores/projectStore', () => ({ useProjectStore: () => ({
  currentProject: { id: 'p1' }, loadProjects: vi.fn(),
}) }));
vi.mock('./stores/editorStore', () => ({ useEditorStore: (selector: (state: unknown) => unknown) =>
  selector({ batchRecovery: mocks.recovery }) }));
vi.mock('./stores/authStore', () => ({ useAuthStore: () => ({
  isAuthenticated: true, isLoading: false, checkAuth: vi.fn(),
}) }));
vi.mock('./components/ui/Button', () => ({ Button: (props: ButtonHTMLAttributes<HTMLButtonElement>) => <button {...props} /> }));
vi.mock('./components/workspace/HousecatWorkspace', () => ({
  HousecatWorkspace: ({ frozen, frozenStatus, children }: { frozen: boolean; frozenStatus?: string; children: ReactNode }) => (
    <div data-testid="workspace" inert={frozen}>
      <span data-testid="workspace-status">{frozenStatus}</span>
      <button type="button" onClick={mocks.editorAction}>Editor action</button>
      {children}
    </div>
  ),
}));
vi.mock('./components/layout/Sidebar', () => ({ Sidebar: () => null }));
vi.mock('./components/views/WelcomeView', () => ({ WelcomeView: () => null }));
vi.mock('./components/views/EditorView', () => ({ EditorView: () => null }));
vi.mock('./components/views/ProjectSettingsView', () => ({ ProjectSettingsView: () => null }));
vi.mock('./components/views/TMView', () => ({ TMView: () => null }));
vi.mock('./components/views/GlossaryView', () => ({ GlossaryView: () => null }));
vi.mock('./components/views/CharactersView', () => ({ CharactersView: () => null }));
vi.mock('./components/views/GitView', () => ({ GitView: () => null }));
vi.mock('./components/auth/AuthModal', () => ({ AuthModal: () => null }));
vi.mock('./components/modals/SettingsModal', () => ({ SettingsModal: () => null }));
vi.mock('./components/modals/NewProjectModal', () => ({ NewProjectModal: () => null }));
vi.mock('./components/modals/NewTmModal', () => ({ NewTmModal: () => null }));
vi.mock('./components/modals/NewGlossaryModal', () => ({ NewGlossaryModal: () => null }));
vi.mock('./components/modals/ImportFileModal', () => ({ ImportFileModal: () => null }));
vi.mock('./components/modals/ExportFileModal', () => ({ ExportFileModal: () => null }));
vi.mock('./components/notifications/NewFilesNotification', () => ({ NewFilesNotification: () => null }));
vi.mock('./components/notifications/StoreNotifications', () => ({ StoreNotifications: () => null }));
vi.mock('./components/layout/GlobalDialogs', () => ({ GlobalDialogs: () => null }));

import App from './App';

afterEach(cleanup);

describe('App batch recovery freeze', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.recovery = {
      phase: 'blocked', projectId: 'p1', projectSessionToken: 7,
      reason: 'unsupported', message: 'Schema 2 is unsupported.',
      operation: { operationId: 'operation-1', kind: 'edit_segment_batch', requestSchema: 2 },
    };
  });

  it('keeps recovery controls operable and keyboard-contained while workspace mutations stay frozen', async () => {
    render(<App />);
    const workspace = screen.getByTestId('workspace');
    const retry = screen.getByRole('button', { name: 'Retry batch recovery' });
    expect(workspace.hasAttribute('inert')).toBe(true);
    expect(workspace.contains(retry)).toBe(false);
    expect(screen.getByTestId('workspace-status').textContent).toBe('Batch recovery blocked');
    expect(screen.queryByText('Synchronizing workspace…')).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(retry));

    const editorAction = screen.getByRole('button', { name: 'Editor action' });
    editorAction.focus();
    fireEvent.keyDown(editorAction, { key: 'Tab' });
    expect(document.activeElement).toBe(retry);

    const summary = screen.getByText('Show technical details');
    fireEvent.keyDown(retry, { key: 'Tab' });
    expect(document.activeElement).toBe(summary);
    expect(fireEvent.keyDown(summary, { key: 'Enter' })).toBe(true);
    expect(fireEvent.keyDown(summary, { key: ' ', code: 'Space' })).toBe(true);
    expect(fireEvent.keyDown(summary, { key: 'c', ctrlKey: true })).toBe(true);
    expect(fireEvent.keyDown(summary, { key: 'k', ctrlKey: true })).toBe(false);
    fireEvent.click(summary);
    expect(summary.closest('details')?.open).toBe(true);
    expect(screen.getByRole('alert').textContent).toContain('operation-1');

    fireEvent.keyDown(summary, { key: 'Tab' });
    expect(document.activeElement).toBe(retry);
    fireEvent.keyDown(retry, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(summary);

    fireEvent.click(editorAction);
    expect(mocks.editorAction).not.toHaveBeenCalled();
    fireEvent.click(retry);
    expect(mocks.retryRecovery).toHaveBeenCalledOnce();
    expect(screen.getByRole('alert').textContent).toContain('unsupported');
  });
});
