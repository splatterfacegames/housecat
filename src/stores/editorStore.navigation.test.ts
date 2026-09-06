import { afterEach, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import type { Segment } from '../types';

afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

it.each(['nextBookmark', 'previousBookmark'] as const)('keeps the bookmarked destination through a filter change in %s', async action => {
  vi.useFakeTimers();
  const segment = (id: string, status: Segment['status']): Segment => ({
    id, revision: 0, file_id: 'file', project_id: 'project', segment_number: 1,
    source: id, target: '', status, locked: false, staged: false,
    metadata: { properties: {} }, notes: [], created_at: '', modified_at: '',
  });
  const segments = [segment('first', 'draft'), segment('bookmark', 'reviewed'), segment('last', 'draft')];
  const index = action === 'nextBookmark' ? 0 : 2;
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useEditorStore.setState({ segments, filteredSegments: segments, currentSegment: segments[index]!, currentSegmentIndex: index, editingTarget: 'Draft to save', isDirty: true, bookmarkedSegments: new Set(['bookmark']) });
  let complete!: () => void;
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<void>(resolve => { complete = resolve; }));
  vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: segments[1]! });
  const navigation = useEditorStore.getState()[action]();
  useEditorStore.getState().setFilterStatus('reviewed');
  complete(); await navigation;
  expect(useEditorStore.getState().currentSegment?.id).toBe('bookmark');
  expect(useEditorStore.getState().currentSegmentIndex).toBe(0);
});
