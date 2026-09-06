import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { SegmentRow } from './SegmentRow';
import { useEditorStore } from '../../stores/editorStore';
import { useHistoryStore } from '../../stores/historyStore';
import { mockSegments } from '../../lib/mockData';
import { revisionApi } from '../../lib/revisionApi';
import { segmentApi } from '../../lib/api';
import { registerEditorAuthority } from '../../lib/editorAuthority';

beforeEach(() => {
  const segment = { ...mockSegments[0]!, locked: false };
  useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, currentSegmentIndex: 0, isDirty: false, bookmarkedSegments: new Set(), committedConflict: null });
  useHistoryStore.setState({ isPanelOpen: false, currentSegmentId: null });
  vi.spyOn(revisionApi, 'getSegmentHistory').mockResolvedValue([]);
  vi.spyOn(segmentApi, 'lock').mockResolvedValue();
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('executes row controls without bubbling a second row selection', async () => {
  let selections = 0;
  render(<SegmentRow segment={useEditorStore.getState().currentSegment!} index={0} displayIndex={0} isSelected onSelect={() => { selections++; }} />);
  fireEvent.click(screen.getByRole('button', { name: /Add bookmark/ }));
  expect(useEditorStore.getState().isBookmarked(mockSegments[0]!.id)).toBe(true);
  fireEvent.click(screen.getByRole('button', { name: /Lock segment/ }));
  await waitFor(() => expect(useEditorStore.getState().currentSegment?.locked).toBe(true));
  fireEvent.click(screen.getByRole('button', { name: 'View revision history' }));
  await waitFor(() => expect(useHistoryStore.getState().isPanelOpen).toBe(true));
  expect(useHistoryStore.getState().currentSegmentId).toBe(mockSegments[0]!.id);
  expect(selections).toBe(0);
});

it('disables modifying controls when authority is read-only while retaining history access', () => {
  const remove = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
  try {
    render(<SegmentRow segment={useEditorStore.getState().currentSegment!} index={0} displayIndex={0} isSelected={false} onSelect={() => {}} />);
    expect(screen.getByRole('button', { name: /Add bookmark/ })).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: /Lock segment/ })).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'View revision history' })).toHaveProperty('disabled', false);
  } finally { remove(); }
});
