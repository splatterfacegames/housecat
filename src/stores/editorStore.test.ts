import { beforeEach, describe, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import type { Segment } from '../types';

const seg = (id: string, target = ''): Segment => ({ id, file_id: 'f', project_id: 'p', segment_number: Number(id.slice(1)), source: `Source ${id}`, target, status: target ? 'translated' : 'draft', locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' });
describe('editor store', () => {
  beforeEach(() => { useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, currentSegmentIndex: 0, editingTarget: '', isDirty: false, error: null, segmentContext: null, navigationHistory: [], navigationHistoryIndex: -1 }); vi.restoreAllMocks(); });
  it('inserts a match optimistically and marks the editor dirty', () => {
    useEditorStore.setState({ currentSegment: seg('s1'), editingTarget: '', isDirty: false });
    useEditorStore.getState().insertMatch('Bonjour');
    expect(useEditorStore.getState().editingTarget).toBe('Bonjour');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });
  it('confirms and advances to the next untranslated segment when configured', async () => {
    const first = seg('s1', 'Bonjour'); const second = seg('s2');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, currentSegmentIndex: 0, editingTarget: 'Bonjour' });
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue(); vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
  });
});
