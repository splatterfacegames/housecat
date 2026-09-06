import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { CommandPalette } from './CommandPalette';
import { useUIStore } from '../../stores/uiStore';
import { useProjectStore } from '../../stores/projectStore';
import type { Project } from '../../types';
import { Modal } from '../ui/Modal';

const project: Project = { id: 'p1', name: 'Demo', source_lang: 'en', target_lang: 'fr', path: '/demo', created_at: '', modified_at: '', stats: { total_segments: 10, translated_segments: 2, reviewed_segments: 1, approved_segments: 0, total_words: 20, translated_words: 4 }, settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 } };

describe('command palette', () => {
  beforeEach(() => {
    useUIStore.setState({ settingsModalOpen: false, importFileModalOpen: false, exportFileModalOpen: false, exportFileContext: null, currentView: 'editor' });
    useProjectStore.setState({ currentProject: null, currentFile: null });
  });
  afterEach(cleanup);

  it('does not open over another dialog', () => {
    render(<><CommandPalette /><div role="dialog">Existing task</div></>);
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    expect(screen.queryByRole('combobox')).toBeNull();
  });

  it('does not open over store-managed legacy overlays without dialog roles', () => {
    useUIStore.setState({ settingsModalOpen: true });
    render(<CommandPalette />);
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    expect(screen.queryByRole('combobox')).toBeNull();
  });

  it('hands focus to a command-opened modal', async () => {
    function Harness() {
      const { settingsModalOpen, closeSettingsModal } = useUIStore();
      return <><CommandPalette /><Modal isOpen={settingsModalOpen} onClose={closeSettingsModal} title="Preferences"><input aria-label="Preference" /></Modal></>;
    }
    render(<Harness />);
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const search = await screen.findByRole('combobox');
    fireEvent.change(search, { target: { value: 'settings' } });
    fireEvent.keyDown(search, { key: 'Enter' });
    await waitFor(() => expect(screen.queryByRole('combobox')).toBeNull());
    expect(screen.getByRole('dialog', { name: 'Preferences' }).contains(document.activeElement)).toBe(true);
  });

  it('requires a selected file for export and passes that file to the export dialog', async () => {
    useProjectStore.setState({ currentProject: project });
    const { rerender } = render(<CommandPalette />);
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const search = await screen.findByRole('combobox');
    fireEvent.change(search, { target: { value: 'export' } });
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(useUIStore.getState().exportFileModalOpen).toBe(false);
    act(() => useProjectStore.setState({ currentFile: { id: 'f1', project_id: 'p1', filename: 'story.txt', format: 'txt', relative_path: 'story.txt', imported_at: '', modified_at: '', stats: { total_segments: 10, translated_segments: 2, total_words: 20, translated_words: 4 } } }));
    rerender(<CommandPalette />);
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(useUIStore.getState().exportFileContext).toEqual({ fileId: 'f1', filename: 'story.txt' });
  });

  it('does not open for an already handled shortcut and shows empty search results safely', async () => {
    render(<CommandPalette />);
    const handled = new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, cancelable: true });
    handled.preventDefault();
    fireEvent(window, handled);
    expect(screen.queryByRole('dialog')).toBeNull();
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const search = await screen.findByRole('combobox');
    fireEvent.change(search, { target: { value: 'nonexistent command' } });
    fireEvent.keyDown(search, { key: 'ArrowDown' });
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(screen.getByRole('status').textContent).toContain('No commands');
    expect(search.getAttribute('aria-activedescendant')).toBeNull();
  });

  it('filters commands and executes the selected action', async () => {
    render(<CommandPalette />);
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const search = await screen.findByRole('combobox');
    fireEvent.change(search, { target: { value: 'settings' } });
    expect(screen.queryByRole('option', { name: 'New project' })).toBeNull();
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(useUIStore.getState().settingsModalOpen).toBe(true);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('keeps focus inside the palette and navigates to a project view', async () => {
    useProjectStore.setState({ currentProject: project });
    render(<><button>Outside</button><CommandPalette /></>);
    const outside = screen.getByRole('button', { name: 'Outside' });
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const search = await screen.findByRole('combobox');
    act(() => outside.focus());
    expect(document.activeElement).not.toBe(outside);
    fireEvent.change(search, { target: { value: 'project context' } });
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(useUIStore.getState().currentView).toBe('context');
  });

  it('does not execute commands that require a project', async () => {
    render(<CommandPalette />);
    fireEvent.click(screen.getByRole('button', { name: /Commands/ }));
    const search = await screen.findByRole('combobox');
    fireEvent.change(search, { target: { value: 'import file' } });
    const command = screen.getByRole('option');
    expect(command.getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(command);
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(useUIStore.getState().importFileModalOpen).toBe(false);
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('supports arrow navigation and restores focus on Escape', async () => {
    render(<CommandPalette />);
    const trigger = screen.getByRole('button', { name: /Commands/ });
    trigger.focus();
    fireEvent.keyDown(window, { key: 'k', metaKey: true });
    const search = await screen.findByRole('combobox');
    await waitFor(() => expect(document.activeElement).toBe(search));
    const first = search.getAttribute('aria-activedescendant');
    fireEvent.keyDown(search, { key: 'ArrowDown' });
    expect(search.getAttribute('aria-activedescendant')).not.toBe(first);
    fireEvent.keyDown(search, { key: 'ArrowUp' });
    expect(search.getAttribute('aria-activedescendant')).toBe(first);
    fireEvent.keyDown(search, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(document.activeElement).toBe(trigger);
  });

  it('ignores composition shortcuts and composition Enter/Escape', async () => {
    render(<CommandPalette />);
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true, isComposing: true });
    expect(screen.queryByRole('dialog')).toBeNull();
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const search = await screen.findByRole('combobox');
    fireEvent.change(search, { target: { value: 'settings' } });
    fireEvent.compositionStart(search);
    fireEvent.keyDown(search, { key: 'Enter' });
    fireEvent.keyDown(search, { key: 'Escape' });
    expect(useUIStore.getState().settingsModalOpen).toBe(false);
    expect(screen.getByRole('dialog')).toBeTruthy();
    fireEvent.compositionEnd(search);
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(useUIStore.getState().settingsModalOpen).toBe(true);
  });
});
