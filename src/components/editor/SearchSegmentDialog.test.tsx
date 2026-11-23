import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SearchSegmentDialog } from './SearchSegmentDialog';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import type { Segment } from '../../types';

const segment = (id: string, source: string): Segment => ({
  id, file_id: 'file-a', project_id: 'project-a', segment_number: Number(id.slice(-1)),
  source, target: '', target_present: false, status: 'draft', locked: false, staged: false, match_info: null,
  metadata: { original_id: null, context_group: null, resname: null, max_length: null, size_unit: null, state_qualifier: null, properties: {} },
  notes: [], created_at: '', modified_at: '', modified_by: null, revision: 0, speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null,
});

describe('SearchSegmentDialog ownership', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useProjectStore.setState({ currentProject: { id: 'project-a' } as never, currentFile: null, files: [] });
    useUIStore.setState({ lastSearch: null });
    useEditorStore.setState({
      segments: [segment('s1', 'needle')], filteredSegments: [segment('s1', 'needle')],
      currentSegment: null, currentSegmentIndex: 0,
    });
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('does not search or select after closing when the segment list changes', () => {
    const selectSegmentById = vi.fn();
    useEditorStore.setState({ selectSegmentById: selectSegmentById as never });
    const view = render(<SearchSegmentDialog isOpen onClose={vi.fn()} />);
    fireEvent.change(screen.getByPlaceholderText(/Enter search text/i), { target: { value: 'needle' } });
    act(() => { vi.advanceTimersByTime(200); });
    expect(selectSegmentById).toHaveBeenCalledTimes(1);

    view.rerender(<SearchSegmentDialog isOpen={false} onClose={vi.fn()} />);
    useEditorStore.setState({ segments: [segment('s2', 'needle after close')] });
    view.rerender(<SearchSegmentDialog isOpen={false} onClose={vi.fn()} />);
    act(() => { vi.advanceTimersByTime(500); });

    expect(selectSegmentById).toHaveBeenCalledTimes(1);
  });
});
