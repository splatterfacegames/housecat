import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { SegmentHistoryPanel } from './SegmentHistoryPanel';
import { useHistoryStore } from '../../stores/historyStore';
import type { SegmentRevision } from '../../types';

const revision: SegmentRevision = { id: 'r', segmentId: 's', targetText: 'Historical translation', version: 1, sourceType: 'human', createdAt: '2026-09-01T00:00:00Z' };
beforeEach(() => {
  useHistoryStore.getState().clearHistory();
  useHistoryStore.setState({ isPanelOpen: true, selectedSegmentHistory: [revision], currentSegmentId: 's' });
});
afterEach(cleanup);

it('selects and clears a comparison base without opening revision details', () => {
  render(<SegmentHistoryPanel />);
  fireEvent.click(screen.getByTitle('Select as comparison base'));
  expect(useHistoryStore.getState().selectedRevisionA?.id).toBe('r');
  expect(useHistoryStore.getState().viewingRevision).toBeNull();
  expect(screen.getByTitle('Select as comparison base').getAttribute('aria-pressed')).toBe('true');
  fireEvent.click(screen.getByRole('button', { name: 'Clear comparison selection' }));
  expect(useHistoryStore.getState().selectedRevisionA).toBeNull();
  expect(screen.getByTitle('Select as comparison base').getAttribute('aria-pressed')).toBe('false');
  fireEvent.click(screen.getByTitle('Close panel'));
  expect(screen.queryByText('Revision History')).toBeNull();
});
