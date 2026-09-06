import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { mockProjects } from '../lib/mockData';
import { useEditorStore } from './editorStore';
import { useProjectStore } from './projectStore';
import type { ProjectFile, Segment } from '../types';
const row = (id: string, target = '', revision = 0): Segment => ({ id, target, revision, project_id: 'p', file_id: 'f', segment_number: 1, source: id, status: 'draft', locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' });
function deferred<T>() { let resolve!: (value: T) => void; let reject!: (error: Error) => void; const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; }); return { promise, resolve, reject }; }
beforeEach(() => {
  vi.restoreAllMocks(); vi.useFakeTimers();
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'p' }, currentFile: { id: 'f', project_id: 'p' } as ProjectFile, isTransitioning: false });
  const first = row('first', 'Saved'); const second = row('second');
  useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'Saved' });
});
afterEach(() => vi.useRealTimers());
it('refreshes committed rows without resetting selection, filters, or undo/navigation history', async () => {
  const history = [{ segmentId: 'first', previousValue: '', newValue: 'Saved', timestamp: 1 }];
  useEditorStore.setState({ filterStatus: 'draft', searchQuery: 'first', undoStack: history, navigationHistory: [1, 0] });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('second'), row('first', 'Remote', 1)]);
  await useEditorStore.getState().refreshCommittedSegments();
  const state = useEditorStore.getState();
  expect(state.currentSegment?.id).toBe('first'); expect(state.currentSegment?.revision).toBe(1);
  expect(state.editingTarget).toBe('Remote'); expect(state.filteredSegments.map(s => s.id)).toEqual(['first']);
  expect(state.currentSegmentIndex).toBe(0); expect(state.filterStatus).toBe('draft'); expect(state.searchQuery).toBe('first');
  expect(state.undoStack).toBe(history); expect(state.navigationHistory).toEqual([0]);
});
it('keeps typing during refresh on its original baseline while updating other rows', async () => {
  const initial = useEditorStore.getState().currentSegment;
  const response = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValue(response.promise);
  const refresh = useEditorStore.getState().refreshCommittedSegments(); useEditorStore.getState().setEditingTarget('Local draft');
  response.resolve([row('first', 'Saved'), row('second', 'Remote', 1)]); await refresh;
  expect(useEditorStore.getState().currentSegment).toBe(initial); expect(useEditorStore.getState().editingTarget).toBe('Local draft');
  expect(useEditorStore.getState().segments[1]?.target).toBe('Remote'); expect(useEditorStore.getState().committedConflict).toBeNull();
});
it.each(['revision', 'target', 'removed'] as const)('preserves the dirty baseline and blocks save when the committed row is %s', async change => {
  const initial = useEditorStore.getState().currentSegment; useEditorStore.getState().setEditingTarget('Recover this draft');
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue(change === 'removed' ? [] : [row('first', change === 'target' ? 'Remote' : 'Saved', change === 'revision' ? 1 : 0)]);
  const save = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
  await useEditorStore.getState().refreshCommittedSegments();
  expect(useEditorStore.getState().currentSegment).toBe(initial); expect(useEditorStore.getState().editingTarget).toBe('Recover this draft');
  expect(useEditorStore.getState().isDirty).toBe(true); expect(useEditorStore.getState().error).toMatch(/conflict/i);
  useEditorStore.getState().clearError(); expect(await useEditorStore.getState().saveSegment()).toBe(false);
  expect(save).not.toHaveBeenCalled();
});
it('refreshes project-wide rows using the active project without selecting a new first row', async () => {
  useProjectStore.setState({ currentFile: null }); useEditorStore.setState({ currentSegment: null, editingTarget: '', currentSegmentIndex: -1 });
  vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([row('remote')]);
  await useEditorStore.getState().refreshCommittedSegments();
  expect(useEditorStore.getState().segments.map(s => s.id)).toEqual(['remote']); expect(useEditorStore.getState().currentSegment).toBeNull();
});
it('ignores out-of-order refreshes and stale failures', async () => {
  const old = deferred<Segment[]>(); const newer = deferred<Segment[]>();
  vi.spyOn(segmentApi, 'listByFile').mockReturnValueOnce(old.promise).mockReturnValueOnce(newer.promise);
  const first = useEditorStore.getState().refreshCommittedSegments(); const second = useEditorStore.getState().refreshCommittedSegments();
  newer.resolve([row('first', 'Newest', 2)]); await second; old.reject(new Error('Stale')); await first;
  expect(useEditorStore.getState().editingTarget).toBe('Newest'); expect(useEditorStore.getState().error).toBeNull();
});
it('ignores a refresh after switching files', async () => {
  const response = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValue(response.promise);
  const refresh = useEditorStore.getState().refreshCommittedSegments(); useProjectStore.setState({ currentFile: { id: 'other', project_id: 'p' } as ProjectFile });
  response.resolve([row('first', 'Stale')]); await refresh;
  expect(useEditorStore.getState().editingTarget).toBe('Saved');
});
it('ignores a refresh captured before a successful save', async () => {
  const response = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValue(response.promise);
  vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
  const refresh = useEditorStore.getState().refreshCommittedSegments(); useEditorStore.getState().setEditingTarget('New saved');
  await useEditorStore.getState().saveSegment(); response.resolve([row('first', 'Saved')]); await refresh;
  expect(useEditorStore.getState().editingTarget).toBe('New saved'); expect(useEditorStore.getState().currentSegment?.target).toBe('New saved');
  expect(useEditorStore.getState().committedConflict).toBeNull();
});
it('clears a conflict only after the draft is deliberately discarded and rows reloaded', async () => {
  useEditorStore.getState().setEditingTarget('Recover this draft');
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('first', 'Remote', 1)]);
  vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: row('first', 'Remote', 1) });
  await useEditorStore.getState().refreshCommittedSegments();
  await useEditorStore.getState().loadSegments('f');
  expect(useEditorStore.getState().committedConflict).toBeTruthy();
  expect(useEditorStore.getState().editingTarget).toBe('Recover this draft');
  useEditorStore.getState().setEditingTarget('Saved');
  await useEditorStore.getState().loadSegments('f');
  expect(useEditorStore.getState().committedConflict).toBeNull();
  expect(useEditorStore.getState().currentSegment?.revision).toBe(1);
  expect(useEditorStore.getState().editingTarget).toBe('Remote');
});
it('ignores an older successful refresh after a newer refresh applies', async () => {
  const old = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValueOnce(old.promise).mockResolvedValueOnce([row('first', 'Newest', 2)]);
  const first = useEditorStore.getState().refreshCommittedSegments(); await useEditorStore.getState().refreshCommittedSegments();
  old.resolve([row('first', 'Old', 1)]); await first;
  expect(useEditorStore.getState().editingTarget).toBe('Newest');
});
it('does not let a refresh overwrite an explicit reload', async () => {
  const old = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValueOnce(old.promise).mockResolvedValueOnce([row('first', 'Reloaded', 2)]);
  vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: row('first', 'Reloaded', 2) });
  const refresh = useEditorStore.getState().refreshCommittedSegments(); await useEditorStore.getState().loadSegments('f');
  old.resolve([row('first', 'Old', 1)]); await refresh;
  expect(useEditorStore.getState().editingTarget).toBe('Reloaded');
});
it('does not rebase a dirty row hidden by the active filters', async () => {
  useEditorStore.getState().setEditingTarget('Local draft'); useEditorStore.getState().setSearchQuery('second');
  const baseline = useEditorStore.getState().currentSegment;
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('first', 'Saved'), row('second', 'Remote')]);
  await useEditorStore.getState().refreshCommittedSegments();
  expect(useEditorStore.getState().currentSegment).toBe(baseline); expect(useEditorStore.getState().currentSegmentIndex).toBe(-1);
  expect(useEditorStore.getState().editingTarget).toBe('Local draft'); expect(useEditorStore.getState().filteredSegments.map(s => s.id)).toEqual(['second']);
});
it('remaps navigation history through committed row reordering and removed entries', async () => {
  const a = row('a'); const b = row('b'); const c = row('c');
  useEditorStore.setState({ segments: [a,b,c], filteredSegments: [a,b,c], currentSegment: c, navigationHistory: [0,1,2], navigationHistoryIndex: 2 });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([c,a]);
  await useEditorStore.getState().refreshCommittedSegments();
  expect(useEditorStore.getState().navigationHistory).toEqual([1,0]);
  expect(useEditorStore.getState().navigationHistoryIndex).toBe(1);
});
it('drops history entries hidden by refreshed filters', async () => {
  useEditorStore.setState({ searchQuery: 'Saved', navigationHistory: [0,1], navigationHistoryIndex: 0 });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('first', 'Changed'), row('second', 'Saved')]);
  await useEditorStore.getState().refreshCommittedSegments();
  expect(useEditorStore.getState().navigationHistory).toEqual([0]);
  expect(useEditorStore.getState().canHistoryForward()).toBe(true);
});
function conflictDraft() {
  useEditorStore.setState({ editingTarget: 'Recoverable draft', isDirty: true, committedConflict: 'Translation conflict', error: 'Translation conflict' });
}
it('discards a conflicted draft only after committed rows are fetched', async () => {
  conflictDraft(); const pending = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValue(pending.promise);
  const discard = useEditorStore.getState().discardConflictedDraft();
  expect(useEditorStore.getState().editingTarget).toBe('Recoverable draft');
  pending.resolve([row('second'), row('first', 'Latest', 4)]);
  expect(await discard).toBe(true);
  expect(useEditorStore.getState().editingTarget).toBe('Latest'); expect(useEditorStore.getState().currentSegmentIndex).toBe(1);
  expect(useEditorStore.getState().isDirty).toBe(false); expect(useEditorStore.getState().committedConflict).toBeNull();
});
it('retains a recoverable conflict when discard cannot fetch authority', async () => {
  conflictDraft(); vi.spyOn(segmentApi, 'listByFile').mockRejectedValue(new Error('Offline'));
  expect(await useEditorStore.getState().discardConflictedDraft()).toBe(false);
  expect(useEditorStore.getState().editingTarget).toBe('Recoverable draft'); expect(useEditorStore.getState().committedConflict).toBeTruthy();
});
it.each(['typing', 'context'] as const)('does not discard after %s changes during the fetch', async change => {
  conflictDraft(); const pending = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValue(pending.promise);
  const discard = useEditorStore.getState().discardConflictedDraft();
  if (change === 'typing') useEditorStore.getState().setEditingTarget('Newer draft');
  else useProjectStore.setState({ currentFile: { id: 'other', project_id: 'p' } as ProjectFile });
  pending.resolve([row('first', 'Latest', 4)]); expect(await discard).toBe(false);
  expect(useEditorStore.getState().editingTarget).toBe(change === 'typing' ? 'Newer draft' : 'Recoverable draft');
  expect(useEditorStore.getState().committedConflict).toBeTruthy();
});
it('clears a deliberately discarded deleted row without selecting another row', async () => {
  conflictDraft(); vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('second')]);
  expect(await useEditorStore.getState().discardConflictedDraft()).toBe(true);
  expect(useEditorStore.getState().currentSegment).toBeNull(); expect(useEditorStore.getState().currentSegmentIndex).toBe(-1);
  expect(useEditorStore.getState().editingTarget).toBe('');
});
it('keeps the first surviving forward entry reachable when its predecessors disappear', async () => {
  const a = row('a'); const b = row('b'); const c = row('c');
  useEditorStore.setState({ segments: [a,b,c], filteredSegments: [a,b,c], currentSegment: b, editingTarget: '', navigationHistory: [0,1,2], navigationHistoryIndex: 1 });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([c]);
  await useEditorStore.getState().refreshCommittedSegments();
  await useEditorStore.getState().refreshCommittedSegments();
  expect(useEditorStore.getState().canHistoryBack()).toBe(false);
  expect(useEditorStore.getState().canHistoryForward()).toBe(true);
  expect(useEditorStore.getState().currentSegment).toBeNull();
  await useEditorStore.getState().historyForward();
  expect(useEditorStore.getState().currentSegment?.id).toBe('c');
  expect(useEditorStore.getState().canHistoryForward()).toBe(false);
});
