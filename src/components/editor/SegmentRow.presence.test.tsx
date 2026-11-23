import { cleanup, render } from '@testing-library/react';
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

const base = {
  id: 'segment-a', project_id: 'project-a', file_id: 'file-a', segment_number: 9,
  source: 'Short source', status: 'draft', locked: false,
  metadata: { original_id: null }, match_info: null,
} as unknown as Segment;

function targetCell(segment: Segment): HTMLElement {
  const view = render(<SegmentRow segment={segment} index={0} displayIndex={1} isSelected={false} onSelect={() => {}} />);
  return view.container.querySelector<HTMLElement>('[data-segment-column="target"]')!;
}

beforeEach(() => { vi.clearAllMocks(); });
afterEach(cleanup);

it('renders a present-empty target as an explicit "(empty)" marker', () => {
  const cell = targetCell({ ...base, target: '', target_present: true });
  expect(cell.textContent).toBe('(empty)');
  expect(cell.querySelector('[data-target-presence="present-empty"]')).not.toBeNull();
});

it('renders an absent target as the untranslated prompt, not as empty', () => {
  const cell = targetCell({ ...base, target: '', target_present: false });
  expect(cell.textContent).toBe('Click to translate...');
  expect(cell.textContent).not.toContain('(empty)');
});

it('renders a present target as its text', () => {
  const cell = targetCell({ ...base, target: 'Translated', target_present: true });
  expect(cell.textContent).toBe('Translated');
});
