import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { registerEditorAuthority } from '../lib/editorAuthority';
import { segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import { useProjectStore } from './projectStore';
import type { Segment } from '../types';

let cleanup = () => {};
beforeEach(() => {
  vi.useFakeTimers();
  useProjectStore.setState({ currentProject: null, currentFile: null, isTransitioning: false });
  const first = { id: 'one', source: 'Source', target: 'Saved', status: 'draft', locked: false, notes: [], metadata: { properties: {} } } as unknown as Segment;
  const second = { ...first, id: 'two', target: '' };
  useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, currentSegmentIndex: 0, editingTarget: 'Saved', isDirty: false, error: null, committedConflict: null, undoStack: [], redoStack: [], bookmarkedSegments: new Set(), navigationHistory: [0, 1], navigationHistoryIndex: -1 });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.useRealTimers(); });

it.each(['batchPropagate', 'confirmAllSegments', 'clearAllTargets'] as const)('does not publish %s into a replaced workspace', async action => {
  const initial = useEditorStore.getState();
  const replacement = { ...initial.segments[0]!, id: 'replacement', target: 'Other workspace' };
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(async () => {
    useEditorStore.setState({ segments: [replacement], filteredSegments: [replacement], currentSegment: replacement, editingTarget: replacement.target });
    useProjectStore.setState({ currentProject: { id: 'other' } as never });
  });
  vi.spyOn(segmentApi, 'confirm').mockImplementation(async () => {
    useEditorStore.setState({ segments: [replacement], filteredSegments: [replacement], currentSegment: replacement, editingTarget: replacement.target });
    useProjectStore.setState({ currentProject: { id: 'other' } as never });
  });
  useProjectStore.setState({ currentProject: { id: 'original' } as never });
  await initial[action]();
  expect(useEditorStore.getState().segments).toEqual([replacement]);
  expect(useEditorStore.getState().currentSegment).toBe(replacement);
});

it.each(['lockSegment', 'setSegmentStatus'] as const)('keeps the current selection when %s acknowledges an older row', async action => {
  const second = useEditorStore.getState().segments[1]!;
  const navigate = async () => { useEditorStore.setState({ currentSegment: second, currentSegmentIndex: 1, editingTarget: '' }); };
  vi.spyOn(segmentApi, 'lock').mockImplementation(navigate);
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(navigate);
  if (action === 'lockSegment') await useEditorStore.getState().lockSegment(true);
  else await useEditorStore.getState().setSegmentStatus('one', 'reviewed');
  expect(useEditorStore.getState().currentSegment).toBe(second);
});

it('preserves typing while a bulk clear is pending', async () => {
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(async () => { useEditorStore.getState().setEditingTarget('New draft'); });
  await useEditorStore.getState().clearAllTargets();
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'New draft', isDirty: true });
  expect(useEditorStore.getState().currentSegment?.target).toBe('');
});

it('preserves a conflicted draft when edit authority is lost during discard reload', async () => {
  let owner = true;
  cleanup = registerEditorAuthority({ canEdit: () => owner, canSave: () => owner });
  useProjectStore.setState({ currentProject: { id: 'project' } as never });
  useEditorStore.setState({ editingTarget: 'Keep draft', isDirty: true, committedConflict: 'Conflict', isLoading: false });
  vi.spyOn(segmentApi, 'listByProject').mockImplementation(async () => { owner = false; return []; });
  expect(await useEditorStore.getState().discardConflictedDraft()).toBe(false);
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'Keep draft', isDirty: true, committedConflict: 'Conflict' });
});

it.each(['batchPropagate', 'confirmAllSegments', 'clearAllTargets'] as const)('does not publish %s after ownership is lost', async action => {
  let owner = true;
  cleanup = registerEditorAuthority({ canEdit: () => owner, canSave: () => owner });
  const initial = useEditorStore.getState();
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(async () => { owner = false; });
  vi.spyOn(segmentApi, 'confirm').mockImplementation(async () => { owner = false; });
  await initial[action]();
  expect(useEditorStore.getState().segments).toBe(initial.segments);
  expect(useEditorStore.getState().currentSegment).toBe(initial.currentSegment);
});

it('blocks draft, history, bookmark, navigation and backend mutations in a nonowner window', async () => {
  cleanup = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
  const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
  const confirm = vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
  const lock = vi.spyOn(segmentApi, 'lock').mockResolvedValue();
  const context = vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: useEditorStore.getState().segments[1]! });
  const editor = useEditorStore.getState();
  editor.setEditingTarget('Intruder'); editor.insertMatch('Intruder'); editor.copySourceToTarget(); editor.cycleCase(); editor.insertAllMissingTags();
  editor.pushHistory('Saved', 'Intruder'); editor.undo(); editor.redo(); editor.toggleBookmark();
  await editor.selectSegment(1); await editor.nextSegment(); await editor.historyBack();
  await editor.confirmSegment(); await editor.lockSegment(true); await editor.setSegmentStatus('one', 'reviewed');
  expect(await editor.confirmAllSegments()).toEqual({ confirmed: 0, skipped: 2 });
  expect(await editor.clearAllTargets()).toEqual({ cleared: 0, skipped: 2 });
  expect(await editor.batchPropagate()).toEqual({ propagated: 0, skipped: 2 });
  expect((await editor.propagateTranslation('one', ['two'])).count).toBe(0);
  await editor.undoLastPropagation();
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'Saved', isDirty: false, currentSegmentIndex: 0, undoStack: [] });
  expect(useEditorStore.getState().bookmarkedSegments.size).toBe(0);
  expect(update).not.toHaveBeenCalled(); expect(confirm).not.toHaveBeenCalled(); expect(lock).not.toHaveBeenCalled(); expect(context).not.toHaveBeenCalled();
  expect(await editor.saveSegment()).toBe(true);
});

it('stops propagation when ownership changes during a write and reports only committed targets', async () => {
  let owner = true;
  cleanup = registerEditorAuthority({ canEdit: () => owner, canSave: () => owner });
  const third = { ...useEditorStore.getState().segments[1]!, id: 'three' };
  useEditorStore.setState(state => ({ segments: [...state.segments, third] }));
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(async () => { owner = false; });
  const result = await useEditorStore.getState().propagateTranslation('one', ['two', 'three']);
  expect(result).toMatchObject({ count: 1, targetSegmentIds: ['two'] });
  expect(useEditorStore.getState().segments.find(segment => segment.id === 'three')?.target).toBe('');
});

it('does not navigate or confirm after ownership is lost while saving', async () => {
  let owner = true;
  cleanup = registerEditorAuthority({ canEdit: () => owner, canSave: () => owner });
  useEditorStore.setState({ editingTarget: 'Draft', isDirty: true });
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(async () => { owner = false; });
  const confirm = vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
  await useEditorStore.getState().confirmSegment();
  expect(confirm).not.toHaveBeenCalled();
  expect(useEditorStore.getState().currentSegment?.id).toBe('one');
});

it('lets a frozen owner flush its draft but prevents typing, and observes subsequent ownership changes', async () => {
  let owner = true;
  cleanup = registerEditorAuthority({ canEdit: () => false, canSave: () => owner });
  const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
  useEditorStore.setState({ editingTarget: 'Draft', isDirty: true });
  const editor = useEditorStore.getState();
  editor.setEditingTarget('Blocked');
  expect(await editor.saveSegment()).toBe(true);
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'Draft', isDirty: false });
  owner = false;
  useEditorStore.setState({ editingTarget: 'Next draft', isDirty: true });
  expect(await editor.saveSegment()).toBe(false);
  expect(useEditorStore.getState().error).toMatch(/ownership/i);
  expect(update).toHaveBeenCalledTimes(1);
  cleanup();
  editor.setEditingTarget('Standalone');
  expect(useEditorStore.getState().editingTarget).toBe('Standalone');
});

it('old registration cleanup cannot remove the current authority or restore a stale one', () => {
  const old = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
  cleanup = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
  old();
  useEditorStore.getState().insertMatch('Blocked');
  expect(useEditorStore.getState().editingTarget).toBe('Saved');
  cleanup(); old();
  useEditorStore.getState().insertMatch('Standalone');
  expect(useEditorStore.getState().editingTarget).toBe('Standalone');
});
