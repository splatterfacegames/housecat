import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Project, Segment } from '../types';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { captureEditorContext, registerEditorIntentDispatcher, runEditorIntent } from './editorCommands';

beforeEach(() => {
  useProjectStore.setState({ currentProject: { id: 'p1' } as Project, currentFile: null });
  useEditorStore.setState({ currentSegment: { id: 's1', project_id: 'p1', source: 'Source', target: 'Saved' } as Segment, editingTarget: 'Saved', isDirty: false, error: null, committedConflict: null });
});
afterEach(() => vi.restoreAllMocks());
it('keeps standalone insert behavior', async () => {
  await runEditorIntent({ type: 'insert-text', text: 'Translation' }, captureEditorContext());
  expect(useEditorStore.getState().editingTarget).toBe('Translation');
});
it('routes native commands without creating a local draft', async () => {
  const dispatch = vi.fn().mockResolvedValue(undefined);
  const unregister = registerEditorIntentDispatcher(dispatch);
  try {
    await runEditorIntent({ type: 'insert-text', text: 'Translation' }, captureEditorContext());
    expect(dispatch).toHaveBeenCalledWith({ type: 'insert-text', text: 'Translation' });
    expect(useEditorStore.getState().editingTarget).toBe('Saved');
    expect(useEditorStore.getState().isDirty).toBe(false);
  } finally { unregister(); }
});
it('rejects a command whose displayed segment is no longer selected', async () => {
  const expected = captureEditorContext();
  useEditorStore.setState({ currentSegment: { id: 's2', project_id: 'p1' } as Segment });
  await expect(runEditorIntent({ type: 'insert-text', text: 'Stale result' }, expected)).rejects.toThrow('selection changed');
  expect(useEditorStore.getState().isDirty).toBe(false);
});
it('does not restore a stale dispatcher when old cleanup runs', async () => {
  const old = vi.fn(), current = vi.fn().mockResolvedValue(undefined);
  const removeOld = registerEditorIntentDispatcher(old);
  const removeCurrent = registerEditorIntentDispatcher(current);
  removeOld();
  try { await runEditorIntent({ type: 'copy-source' }); expect(current).toHaveBeenCalledOnce(); expect(old).not.toHaveBeenCalled(); }
  finally { removeCurrent(); }
});

it('rejects fallback commands when editing authority is frozen', async () => {
  const { registerEditorAuthority } = await import('./editorAuthority');
  const remove = registerEditorAuthority({ canEdit: () => false, canSave: () => true });
  try {
    await expect(runEditorIntent({ type: 'insert-text', text: 'Denied' })).rejects.toThrow('not writable');
    expect(useEditorStore.getState().editingTarget).toBe('Saved');
  } finally { remove(); }
});
