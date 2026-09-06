import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { useKeyboardShortcuts } from './useKeyboardShortcuts';
import { registerEditorIntentDispatcher } from '../lib/editorCommands';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { useUIStore } from '../stores/uiStore';
import type { Project, Segment } from '../types';
import { ToastProvider } from '../components/ui/Toast';
import { useTmStore } from '../stores/tmStore';
import { registerEditorAuthority } from '../lib/editorAuthority';
import type { TmMatch } from '../types';

function Harness() { useKeyboardShortcuts(); return <ToastProvider><input aria-label="Input" /></ToastProvider>; }
beforeEach(() => {
  useProjectStore.setState({ currentProject: { id: 'p' } as Project, currentFile: null });
  useEditorStore.setState({ currentSegment: { id: 's', source: 'Source', target: 'Target' } as Segment, editingTarget: 'Target', isDirty: false });
  useUIStore.setState({ notifications: [], rightPanelRequestId: 0, rightPanelOpen: false });
  useTmStore.setState({ currentMatches: [], matchesContext: null });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('routes supported input shortcuts to the owner without a local draft', async () => {
  const dispatch = vi.fn().mockResolvedValue(undefined);
  const remove = registerEditorIntentDispatcher(dispatch);
  try {
    const { getByRole } = render(<Harness />);
    const input = getByRole('textbox');
    fireEvent.keyDown(input, { key: 'C', ctrlKey: true, shiftKey: true });
    fireEvent.keyDown(input, { key: 'Enter', ctrlKey: true });
    fireEvent.keyDown(input, { key: 'ArrowDown', ctrlKey: true });
    fireEvent.keyDown(input, { key: 'ArrowUp', ctrlKey: true });
    fireEvent.keyDown(document.body, { key: 'C', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(dispatch).toHaveBeenCalledTimes(5));
    expect(dispatch.mock.calls.map(call => call[0])).toEqual([{ type: 'copy-source' }, { type: 'confirm' }, { type: 'navigate', direction: 'next' }, { type: 'navigate', direction: 'previous' }, { type: 'copy-source' }]);
    expect(useEditorStore.getState().editingTarget).toBe('Target');
    expect(useEditorStore.getState().isDirty).toBe(false);
  } finally { remove(); }
});

it('surfaces dispatch failures instead of rejecting an event handler promise', async () => {
  const remove = registerEditorIntentDispatcher(async () => { throw new Error('Owner unavailable'); });
  try {
    const { getByRole, findByText } = render(<Harness />);
    fireEvent.keyDown(getByRole('textbox'), { key: 'C', ctrlKey: true, shiftKey: true });
    expect(await findByText('Owner unavailable')).toBeTruthy();
  } finally { remove(); }
});

it('activates shared tool tabs instead of toggling obsolete panel visibility', () => {
  render(<Harness />);
  fireEvent.keyDown(document.body, { key: 'B', ctrlKey: true, shiftKey: true });
  expect(useUIStore.getState().rightPanelRequestId).toBe(1);
  fireEvent.keyDown(document.body, { key: 'F7' });
  expect(useUIStore.getState().rightPanelRequestId).toBe(2);
  expect(useUIStore.getState().activeRightPanel).toBe('qa');
  expect(useUIStore.getState().rightPanelOpen).toBe(true);
});

it('routes numeric TM insertion with its displayed context and rejects stale matches', async () => {
  useTmStore.setState({ currentMatches: [{ tu: { target: 'TM result' } } as TmMatch], matchesContext: { projectId: 'p', fileId: null, segmentId: 's' } });
  const dispatch = vi.fn().mockResolvedValue(undefined);
  const remove = registerEditorIntentDispatcher(dispatch);
  try {
    const { getByRole, findByText } = render(<Harness />);
    fireEvent.keyDown(getByRole('textbox'), { key: '1', ctrlKey: true });
    await waitFor(() => expect(dispatch).toHaveBeenCalledWith({ type: 'insert-text', text: 'TM result' }));
    useEditorStore.setState({ currentSegment: { id: 'different' } as Segment });
    fireEvent.keyDown(getByRole('textbox'), { key: '1', ctrlKey: true });
    expect(await findByText(/selection changed/)).toBeTruthy();
    expect(dispatch).toHaveBeenCalledTimes(1);
  } finally { remove(); }
});

it('does not dispatch handled or composing keys and does not save from a detached window', async () => {
  const dispatch = vi.fn().mockResolvedValue(undefined);
  const remove = registerEditorIntentDispatcher(dispatch);
  const removeAuthority = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
  try {
    const { getByRole, findByText } = render(<Harness />);
    const input = getByRole('textbox');
    fireEvent.keyDown(input, { key: 'Enter', ctrlKey: true, isComposing: true });
    const handled = new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true, cancelable: true });
    handled.preventDefault();
    fireEvent(input, handled);
    fireEvent.keyDown(input, { key: 's', ctrlKey: true });
    expect(await findByText('Use the editor window for this command.')).toBeTruthy();
    expect(dispatch).not.toHaveBeenCalled();
  } finally { remove(); removeAuthority(); }
});
