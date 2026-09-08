import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Segment } from '../../types';

const state = vi.hoisted(() => ({
  editor: {
    setSegmentStatus: vi.fn(), copySourceToTarget: vi.fn(), confirmSegment: vi.fn(),
    lockSegment: vi.fn(), getIdenticalSegments: vi.fn(() => []), setEditingTarget: vi.fn(),
    selectSegmentById: vi.fn(async () => true), segmentsWithQaIssues: new Set<string>(),
    isBookmarked: vi.fn(() => false), toggleBookmark: vi.fn(),
  },
  ui: { openPropagationModal: vi.fn() },
  characters: { speakers: [], cards: [] },
}));
vi.mock('../../stores/editorStore', () => ({ useEditorStore: () => state.editor }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => state.ui }));
vi.mock('../../stores/characterStore', () => ({ useCharacterStore: () => state.characters }));

import { SegmentRow } from './SegmentRow';

const segment = {
  id: 'segment-a', project_id: 'project-a', file_id: 'file-a', segment_number: 9,
  source: 'Short source', target: 'A twenty char target', status: 'draft', locked: false,
  metadata: { original_id: 'Original-import-unit-identifier-123456789' },
  match_info: { match_type: 'context_102', match_percentage: 102 },
} as Segment;
const onSelect = vi.fn();
function row(props: Partial<{ compactColumns: boolean; segment: Segment }> = {}) {
  return <SegmentRow segment={segment} index={0} displayIndex={1} isSelected={false} onSelect={onSelect} {...props} />;
}
beforeEach(() => { vi.clearAllMocks(); state.editor.segmentsWithQaIssues.clear(); });
afterEach(cleanup);

it('gives compact text columns more room while keeping the ID and two controls in separate grid tracks', () => {
  const view = render(row({ compactColumns: true }));
  const column = (name: string) => view.container.querySelector<HTMLElement>(`[data-segment-column="${name}"]`)!;
  expect([column('id').style.width, column('status').style.width, column('match').style.width]).toEqual(['84px', '32px', '48px']);
  const idLabel = view.getByTitle(segment.metadata.original_id!);
  const bookmark = view.getByRole('button', { name: 'Add bookmark' });
  const lock = view.getByRole('button', { name: 'Lock segment' });
  expect(idLabel.textContent).toBe(segment.metadata.original_id);
  expect(idLabel.style.gridRow).toBe('1');
  expect(idLabel.style.gridColumn).toBe('1 / -1');
  expect(bookmark.style.gridRow).toBe('2');
  expect(lock.style.gridRow).toBe('2');
  expect(bookmark.style.gridColumn).not.toBe(lock.style.gridColumn);
  for (const control of [bookmark, lock]) {
    expect([control.style.width, control.style.height]).toEqual(['32px', '32px']);
    expect(control.getAttribute('aria-describedby')).toBe(idLabel.id);
    expect(control.style.position).not.toBe('absolute');
  }
  expect(column('source').style.padding).toBe('10px 12px');
  expect(column('target').style.padding).toBe('10px 12px');
  view.rerender(row());
  expect([column('id').style.width, column('status').style.width, column('match').style.width]).toEqual(['112px', '48px', '80px']);
  expect(idLabel.style.gridColumn).toBe('2');
  expect(lock.style.gridColumn).toBe('3');
  expect(column('target').style.padding).toBe('10px 16px');
});

it('reveals both controls on keyboard focus and preserves their scoped actions without selecting the row', async () => {
  const view = render(row({ compactColumns: true }));
  const bookmark = view.getByRole('button', { name: 'Add bookmark' });
  const lock = view.getByRole('button', { name: 'Lock segment' });
  expect(bookmark.style.opacity).toBe('0');
  act(() => bookmark.focus());
  expect(bookmark.style.opacity).toBe('0.6');
  expect(lock.style.opacity).toBe('0.6');
  fireEvent.click(bookmark);
  expect(state.editor.toggleBookmark).toHaveBeenCalledWith('segment-a', { projectId: 'project-a', fileId: 'file-a' });
  act(() => lock.focus());
  expect(lock.style.opacity).toBe('0.6');
  fireEvent.click(lock);
  await waitFor(() => expect(state.editor.lockSegment).toHaveBeenCalledWith(true));
  expect(state.editor.selectSegmentById).toHaveBeenCalledWith('segment-a', { projectId: 'project-a', fileId: 'file-a' });
  expect(onSelect).not.toHaveBeenCalled();
  act(() => lock.blur());
  expect(lock.style.opacity).toBe('0');
});

it.each([
  ['context_102', 102, '102%'], ['context_101', 101, '101%'],
  ['exact', 100, '100%'], ['fuzzy', 99.987654, '99.987654%'], ['mt', 0, 'MT'],
])('retains the complete %s badge and readable font in a narrow match cell', (type, percentage, label) => {
  const view = render(row({ compactColumns: true, segment: { ...segment, match_info: { ...segment.match_info!, match_type: type, match_percentage: percentage } } as Segment }));
  const badge = view.container.querySelector<HTMLElement>('[data-match-badge]')!;
  expect(badge.textContent).toBe(label);
  expect(badge.style.fontSize).toBe('12px');
  expect(badge.style.padding).toBe('4px');
  if (type === 'mt') {
    expect(badge.querySelector('svg')?.getAttribute('width')).toBe('12');
    expect(badge.title).toBe('Machine translation');
  } else {
    expect(badge.style.maxWidth).toBe('100%');
    expect(badge.style.overflowWrap).toBe('anywhere');
    expect(badge.title).toBe(`${percentage}% match`);
  }
});

it('keeps the full source and target wrapping naturally and retains the 32px status action', () => {
  const longSegment = { ...segment, source: 'Long source text '.repeat(100), target: 'Long target text '.repeat(100) };
  const view = render(row({ compactColumns: true, segment: longSegment }));
  for (const name of ['source', 'target']) {
    const column = view.container.querySelector<HTMLElement>(`[data-segment-column="${name}"]`)!;
    const text = column.firstElementChild as HTMLElement;
    expect(column.textContent).toBe(name === 'source' ? longSegment.source : longSegment.target);
    expect(text.style.overflowWrap).toBe('break-word');
    expect(text.style.maxHeight).toBe('');
    expect(text.style.height).toBe('');
  }
  const status = view.getByTitle('Status: draft (click to change)');
  expect([status.style.width, status.style.height]).toEqual(['32px', '32px']);
  fireEvent.click(status);
  fireEvent.click(view.getByRole('button', { name: 'Approved' }));
  expect(state.editor.setSegmentStatus).toHaveBeenCalledWith('segment-a', 'approved', { projectId: 'project-a', fileId: 'file-a' });
  expect(onSelect).not.toHaveBeenCalled();
});

it.each(['QA issues', 'notes'])('keeps the complete status hit target beneath the %s marker', (kind) => {
  if (kind === 'QA issues') state.editor.segmentsWithQaIssues.add('project-a\u0000file-a\u0000segment-a');
  const view = render(row({ compactColumns: true, segment: { ...segment, notes: kind === 'notes'
    ? [{ id: 'note-a', content: 'Review terminology', author: null, created_at: '2026-09-09T00:00:00Z', note_type: 'comment' }]
    : [] } }));
  const marker = view.getByTitle(`This segment has ${kind}`);
  const status = view.getByTitle('Status: draft (click to change)');
  // jsdom does not perform coordinate hit testing. Require the marker's CSS
  // pass-through, then exercise the status action at its covered corner.
  expect(marker.style.pointerEvents).toBe('none');
  expect([status.style.width, status.style.height]).toEqual(['32px', '32px']);
  fireEvent.click(status, { clientX: 31, clientY: 1 });
  fireEvent.click(view.getByRole('button', { name: 'Reviewed' }));
  expect(state.editor.setSegmentStatus).toHaveBeenCalledWith('segment-a', 'reviewed', { projectId: 'project-a', fileId: 'file-a' });
  expect(onSelect).not.toHaveBeenCalled();
});
