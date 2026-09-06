import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import { useProjectStore } from './projectStore';
import { useSettingsStore } from './settingsStore';
import type { Segment } from '../types';

const seg = (id: string, target = '', status: Segment['status'] = target ? 'translated' : 'draft'): Segment => ({ id, file_id: 'f', project_id: 'p', segment_number: Number(id.slice(1)), source: `Source ${id}`, target, status, locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' });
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
