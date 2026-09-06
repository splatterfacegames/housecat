import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { HousecatWorkspace } from './HousecatWorkspace';
import { Modal } from '../ui/Modal';
import { useUIStore } from '../../stores/uiStore';
import { useProjectStore } from '../../stores/projectStore';

describe('shared HouseCat workspace', () => {
  beforeEach(() => {
    vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
    localStorage.clear();
    useProjectStore.setState({ currentProject: null, currentFile: null });
    useUIStore.setState({ settingsModalOpen: false, importFileModalOpen: false, exportFileModalOpen: false });
  });
  afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

  const mount = () => render(<HousecatWorkspace theme="dark" navigation={<p>Navigation content</p>}><textarea aria-label="Translation" /></HousecatWorkspace>);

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
