import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Segment } from '../../types';

const state = vi.hoisted(() => ({
  editor: {
    setSegmentStatus: vi.fn(), copySourceToTarget: vi.fn(), confirmSegment: vi.fn(),
    lockSegment: vi.fn(), getIdenticalSegments: vi.fn(() => []), setEditingTarget: vi.fn(),
    selectSegmentById: vi.fn(async () => true), segmentsWithQaIssues: new Set<string>(),
    isBookmarked: vi.fn(() => false), toggleBookmark: vi.fn(),
    saveSegment: vi.fn(async () => true), isDirty: false,
  },
  ui: { openPropagationModal: vi.fn(), setCurrentView: vi.fn() },
  characters: { speakers: [] as unknown[], cards: [] as unknown[], selectCard: vi.fn(async () => undefined) },
}));
vi.mock('../../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }),
}));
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
beforeEach(() => {
  vi.clearAllMocks();
  state.editor.segmentsWithQaIssues.clear();
  state.editor.isDirty = false;
  state.characters.speakers = [];
  state.characters.cards = [];
});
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

describe('speaker chip', () => {
  const card = {
    id: 'card-1', project_id: 'project-a', revision: 2,
    data: { name: 'Ines Vela' },
    created_at: '2026-09-01T00:00:00Z', modified_at: '2026-09-01T00:00:00Z',
  };

  function linkedSegment(resname: string) {
    return { ...segment, metadata: { ...segment.metadata, resname } } as Segment;
  }

  it('shows the mapped card name and opens the card on click', async () => {
    state.characters.speakers = [{ project_id: 'project-a', speaker: 'INES', card_id: 'card-1', segment_count: 3 }];
    state.characters.cards = [card];
    const view = render(row({ segment: linkedSegment('INES, rooms/present.moon') }));

    const chip = view.getByRole('button', { name: 'Open character card: Ines Vela' });
    expect(chip.title).toBe('Open character card: Ines Vela');

    fireEvent.click(chip);
    await waitFor(() => expect(state.ui.setCurrentView).toHaveBeenCalledWith('characters'));
    expect(state.editor.saveSegment).toHaveBeenCalled();
    expect(state.characters.selectCard).toHaveBeenCalledWith('card-1');
    expect(onSelect).not.toHaveBeenCalled();
  });

  it('keeps an unsaved edit from being lost when the chip navigates away', async () => {
    state.characters.speakers = [{ project_id: 'project-a', speaker: 'INES', card_id: 'card-1', segment_count: 3 }];
    state.characters.cards = [card];
    state.editor.isDirty = true;
    const view = render(row({ segment: linkedSegment('INES, rooms/present.moon') }));

    fireEvent.click(view.getByRole('button', { name: 'Open character card: Ines Vela' }));
    await waitFor(() => expect(state.editor.saveSegment).toHaveBeenCalled());
    expect(state.ui.setCurrentView).not.toHaveBeenCalled();
    expect(state.characters.selectCard).not.toHaveBeenCalled();
  });

  it.each(['INES, rooms/present.moon', '{INES}, rooms/present.moon'])(
    'resolves the mapping through resname %s', async (resname) => {
      state.characters.speakers = [{ project_id: 'project-a', speaker: 'INES', card_id: 'card-1', segment_count: 3 }];
      state.characters.cards = [card];
      const view = render(row({ segment: linkedSegment(resname) }));

      const chip = await view.findByRole('button', { name: 'Open character card: Ines Vela' });
      fireEvent.click(chip);
      await waitFor(() => expect(state.characters.selectCard).toHaveBeenCalledWith('card-1'));
    },
  );

  it('shows the raw speaker tag without a click affordance when no card is linked', () => {
    const view = render(row({ segment: linkedSegment('NARRATOR, rooms/present.moon') }));

    const chip = view.getByTitle('No character card linked');
    expect(chip.textContent).toContain('NARRATOR');
    expect(view.queryByRole('button', { name: 'NARRATOR' })).toBeNull();
  });

  it('renders no chip for segments with no speaker tag', () => {
    const view = render(row());
    expect(view.queryByTitle('No character card linked')).toBeNull();
    expect(view.queryByTitle(/^Open character card/)).toBeNull();
  });
});
