import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { HousecatWorkspace } from './HousecatWorkspace';
import { Modal } from '../ui/Modal';
import { useUIStore } from '../../stores/uiStore';
import { useProjectStore } from '../../stores/projectStore';
import { registerWindowCommands } from '../../lib/windowCommands';
import type { WindowHostSession } from '@jethac/tools-frontend-stack/host';
import { mockProjects } from '../../lib/mockData';

describe('shared HouseCat workspace', () => {
  beforeEach(() => {
    vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
    localStorage.clear();
    useProjectStore.setState({ currentProject: null, currentFile: null, isTransitioning: false });
    useUIStore.setState({ settingsModalOpen: false, importFileModalOpen: false, exportFileModalOpen: false });
  });
  afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

  const mount = () => render(<HousecatWorkspace theme="dark" navigation={<p>Navigation content</p>}><textarea aria-label="Translation" /></HousecatWorkspace>);

  it('invokes the shared return-to-main action from the command palette', async () => {
    const returnToMain = vi.fn(async () => {});
    const host = { identity: { secondary: true }, ownedPanelIds: ['housecat.workspace'], returnToMain } as unknown as WindowHostSession;
    const stop = registerWindowCommands({ getHost: () => host, isReady: () => true, isBusy: () => false });
    useProjectStore.setState({ currentProject: mockProjects[0]! });
    try {
      mount();
      fireEvent.click(screen.getByRole('button', { name: 'Search commands' }));
      fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'Return to main window' } });
      fireEvent.click(screen.getByRole('option', { name: /Return to main window/ }));
      await waitFor(() => expect(returnToMain).toHaveBeenCalledOnce());
    } finally { stop(); }
  });

  it('renders shared menus and one workspace, and opens settings from the palette', () => {
    mount();
    expect(screen.getByRole('menubar', { name: 'Application menus' })).toBeTruthy();
    expect(screen.getAllByRole('textbox', { name: 'Translation' })).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: 'Search commands' }));
    expect(screen.getByRole('option', { name: /Import file/ }).getAttribute('aria-disabled')).toBe('true');
    expect(screen.getByRole('option', { name: /Export current file/ }).getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(screen.getByRole('option', { name: /^Settings/ }));
    expect(useUIStore.getState().settingsModalOpen).toBe(true);
    expect(screen.queryByRole('searchbox')).toBeNull();
  });

  it('freezes interaction during a project transition without remounting the draft', () => {
    mount();
    const input = screen.getByRole('textbox', { name: 'Translation' });
    fireEvent.change(input, { target: { value: 'Unsaved text' } });
    act(() => useProjectStore.setState({ isTransitioning: true }));
    expect(input.closest('[inert]')).not.toBeNull();
    expect(screen.getByText('Changing project…')).toBeTruthy();
    fireEvent.keyDown(document, { key: 'k', ctrlKey: true });
    expect(screen.queryByRole('searchbox')).toBeNull();
    act(() => useProjectStore.setState({ isTransitioning: false }));
    expect(screen.getByRole('textbox', { name: 'Translation' })).toBe(input);
    expect((input as HTMLTextAreaElement).value).toBe('Unsaved text');
    expect(input.closest('[inert]')).toBeNull();
  });

  it('replaces the Ready footer with the current frozen recovery status', () => {
    useProjectStore.setState({ currentProject: mockProjects[0]! });
    render(<HousecatWorkspace theme="dark" navigation={<p>Navigation content</p>}
      frozen frozenStatus="Batch recovery blocked"><textarea aria-label="Translation" /></HousecatWorkspace>);
    expect(screen.getByText('Batch recovery blocked')).toBeTruthy();
    expect(screen.queryByText(/^Ready/)).toBeNull();
    expect(screen.getByRole('textbox', { name: 'Translation' }).closest('[inert]')).not.toBeNull();
  });

  it('lets recovery disclosure keys through the real transition guard while blocking commands elsewhere', () => {
    const recoveryKey = vi.fn();
    const editorKey = vi.fn();
    useProjectStore.setState({ currentProject: mockProjects[0]!, isTransitioning: true });
    render(<>
      <div data-native-recovery-surface>
        <details>
          <summary data-native-recovery-control onKeyDown={recoveryKey}>Show technical details</summary>
        </details>
        <button type="button" data-native-recovery data-native-recovery-control onKeyDown={recoveryKey}>Retry recovery</button>
      </div>
      <HousecatWorkspace theme="dark" navigation={<p>Navigation content</p>}>
        <button type="button" onKeyDown={editorKey}>Editor action</button>
      </HousecatWorkspace>
    </>);

    const summary = screen.getByText('Show technical details');
    const retry = screen.getByRole('button', { name: 'Retry recovery' });
    fireEvent.keyDown(summary, { key: 'Enter' });
    fireEvent.keyDown(summary, { key: ' ', code: 'Space' });
    fireEvent.keyDown(summary, { key: 'c', ctrlKey: true });
    expect(recoveryKey).toHaveBeenCalledTimes(3);

    fireEvent.keyDown(retry, { key: 'k', ctrlKey: true });
    fireEvent.keyDown(screen.getByRole('button', { name: 'Editor action' }), { key: 'Enter' });
    expect(recoveryKey).toHaveBeenCalledTimes(3);
    expect(editorKey).not.toHaveBeenCalled();
  });

  it('uses the same guarded actions from shared menus', () => {
    mount();
    fireEvent.click(screen.getByRole('menuitem', { name: 'File' }));
    const importAction = screen.getByRole('menuitem', { name: /Import file/ });
    fireEvent.click(importAction);
    expect(useUIStore.getState().importFileModalOpen).toBe(false);
    expect(screen.getAllByText('Open a project first').length).toBeGreaterThan(0);
  });

  it('does not launch over a task dialog or consume IME launcher events', () => {
    mount();
    const dialog = render(<Modal isOpen title="Settings" onClose={() => {}}>Task content</Modal>);
    fireEvent.keyDown(document, { key: 'k', ctrlKey: true });
    expect(screen.queryByRole('searchbox')).toBeNull();
    dialog.unmount();
    fireEvent.keyDown(document, { key: 'k', ctrlKey: true, keyCode: 229 });
    expect(screen.queryByRole('searchbox')).toBeNull();
    fireEvent.keyDown(document, { key: 'k', ctrlKey: true });
    expect(screen.getByRole('searchbox')).toBeTruthy();
  });

  it('surfaces corrupt persisted layout errors without losing the workspace', async () => {
    localStorage.setItem('tools-frontend:settings:housecat:layouts:welcome:main:v1', 'broken');
    mount();
    await waitFor(() => expect(screen.getByRole('alert')).toBeTruthy());
    expect(screen.getByRole('textbox', { name: 'Translation' })).toBeTruthy();
  });
});

it('uses authoritative native panel ownership and persistence scope', async () => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
  const host = {
    persistenceScope: { workspaceId: 'native-project', windowId: 'host-child' }, ownedPanelIds: [],
    subscribeOwnedPanels: () => () => {}, detachPanel: vi.fn(),
  };
  render(<HousecatWorkspace theme="dark" navigation={null} windowHost={host}><textarea aria-label="Native draft" /></HousecatWorkspace>);
  expect(screen.queryByRole('textbox', { name: 'Native draft' })).toBeNull();
  cleanup(); vi.unstubAllGlobals();
});
