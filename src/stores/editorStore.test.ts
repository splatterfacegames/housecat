import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import { useProjectStore } from './projectStore';
import { useSettingsStore } from './settingsStore';
import type { Segment } from '../types';

const seg = (id: string, target = '', status: Segment['status'] = target ? 'translated' : 'draft'): Segment => ({ id, revision: 0, file_id: 'f', project_id: 'p', segment_number: Number(id.slice(1)), source: `Source ${id}`, target, status, locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' });
describe('editor store', () => {
  beforeEach(() => {
    useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, currentSegmentIndex: 0, editingTarget: '', isDirty: false, error: null, segmentContext: null, navigationHistory: [], navigationHistoryIndex: -1 });
    useSettingsStore.setState(state => ({ settings: { ...state.settings, go_to_next_untranslated_after_confirm: true } }));
    vi.restoreAllMocks();
  });
  afterEach(() => vi.useRealTimers());
  it('inserts a match optimistically and marks the editor dirty', () => {
    useEditorStore.setState({ currentSegment: seg('s1'), editingTarget: '', isDirty: false });
    useEditorStore.getState().insertMatch('Bonjour');
    expect(useEditorStore.getState().editingTarget).toBe('Bonjour');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });
  it('confirms and advances to the next untranslated segment when configured', async () => {
    const first = seg('s1', 'Bonjour');
    const second = seg('s2', 'Déjà traduit', 'draft');
    const third = seg('s3', '', 'reviewed');
    useEditorStore.setState({ segments: [first, second, third], filteredSegments: [first, second, third], currentSegment: first, currentSegmentIndex: 0, editingTarget: 'Bonjour' });
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: third });
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s3');
  });

  it('retains selection and draft when navigation cannot save', async () => {
    const first = seg('s1'); const second = seg('s2');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'Unsaved work', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('Disk full'));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });
    await useEditorStore.getState().selectSegment(1);
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().editingTarget).toBe('Unsaved work');
    expect(useEditorStore.getState().isDirty).toBe(true);
    expect(useEditorStore.getState().error).toBe('Disk full');
  });

  it('does not confirm after a failed save', async () => {
    const first = seg('s1');
    useEditorStore.setState({ segments: [first], filteredSegments: [first], currentSegment: first, editingTarget: 'Unsaved work', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('Disk full'));
    const confirm = vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
    await useEditorStore.getState().confirmSegment();
    expect(confirm).not.toHaveBeenCalled();
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it.each(['historyBack', 'historyForward'] as const)('retains draft when %s cannot save', async action => {
    const first = seg('s1'); const second = seg('s2');
    const at = action === 'historyBack' ? 1 : 0;
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: [first, second][at]!, currentSegmentIndex: at, editingTarget: 'Keep this draft', isDirty: true, navigationHistory: [0, 1], navigationHistoryIndex: at });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('Disk full'));
    await useEditorStore.getState()[action]();
    expect(useEditorStore.getState().currentSegmentIndex).toBe(at);
    expect(useEditorStore.getState().editingTarget).toBe('Keep this draft');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('coalesces pending saves and preserves newer typing after acknowledgement', async () => {
    vi.useFakeTimers();
    const first = seg('s1');
    useEditorStore.setState({ segments: [first], filteredSegments: [first], currentSegment: first, editingTarget: 'First draft', isDirty: true });
    const completions: Array<() => void> = [];
    const update = vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<void>(resolve => { completions.push(resolve); }));
    const save = useEditorStore.getState().saveSegment();
    const overlappingSave = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('Newer draft');
    completions.forEach(complete => complete());
    await Promise.all([save, overlappingSave]);
    expect(update).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().currentSegment?.target).toBe('First draft');
    expect(useEditorStore.getState().editingTarget).toBe('Newer draft');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('keeps newer typing on the current row while confirmation is pending', async () => {
    vi.useFakeTimers();
    const first = seg('s1', 'Saved'); const second = seg('s2');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'Saved', isDirty: false });
    let complete!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise<void>(resolve => { complete = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });
    const confirmation = useEditorStore.getState().confirmSegment();
    useEditorStore.getState().setEditingTarget('Typing during confirmation');
    complete(); await confirmation;
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().editingTarget).toBe('Typing during confirmation');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('waits for an in-flight save even when typing returns to the old base', async () => {
    vi.useFakeTimers();
    const first = seg('s1', 'Original'); const second = seg('s2');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'Sent draft', isDirty: true });
    let complete!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<void>(resolve => { complete = resolve; }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });
    const save = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('Original');
    const navigation = useEditorStore.getState().selectSegment(1);
    complete(); await Promise.all([save, navigation]);
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().editingTarget).toBe('Original');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('does not replace newer saved text with a late confirmation response', async () => {
    vi.useFakeTimers();
    const first = seg('s1', 'Original'); const second = seg('s2');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'Original' });
    let complete!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise<void>(resolve => { complete = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });
    const confirmation = useEditorStore.getState().confirmSegment();
    useEditorStore.getState().setEditingTarget('New saved text');
    const save = useEditorStore.getState().saveSegment();
    complete(); await Promise.all([confirmation, save]);
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().currentSegment?.target).toBe('New saved text');
    expect(useEditorStore.getState().editingTarget).toBe('New saved text');
  });

  it('resolves the destination index again when filters change during save', async () => {
    vi.useFakeTimers();
    const first = seg('s1'); const second = seg('s2', 'Saved', 'reviewed');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'Draft', isDirty: true });
    let complete!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<void>(resolve => { complete = resolve; }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });
    const navigation = useEditorStore.getState().selectSegment(1);
    useEditorStore.getState().setFilterStatus('reviewed');
    complete(); await navigation;
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().currentSegmentIndex).toBe(0);
  });

  it('stores an emptied target with the backend draft status', async () => {
    vi.useFakeTimers();
    const current = seg('s1', 'Bonjour');
    useEditorStore.setState({ segments: [current], filteredSegments: [current], currentSegment: current, editingTarget: '', isDirty: true });
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
    const refreshStats = vi.spyOn(useProjectStore.getState(), 'refreshStats').mockResolvedValue();

    await useEditorStore.getState().saveSegment();
    await vi.advanceTimersByTimeAsync(400);

    expect(updateTarget).toHaveBeenCalledWith('s1', '', 'draft');
    expect(useEditorStore.getState().currentSegment?.status).toBe('draft');
    expect(refreshStats).toHaveBeenCalledOnce();
  });
});
