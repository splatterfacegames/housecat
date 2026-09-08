import { act, cleanup, render } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Segment } from '../../types';

const state = vi.hoisted(() => ({
  editor: {
    segments: [] as Segment[], filteredSegments: [] as Segment[], currentSegmentIndex: -1,
    selectSegment: vi.fn(), filterStatus: 'all', setFilterStatus: vi.fn(),
    filterMatchType: 'all', setFilterMatchType: vi.fn(), filterQaIssues: false,
    setFilterQaIssues: vi.fn(), qaLoading: false, loadQaResults: vi.fn(),
    segmentsWithQaIssues: new Set(), searchQuery: '', setSearchQuery: vi.fn(),
    batchPropagate: vi.fn(), undoLastPropagation: vi.fn(), confirmAllSegments: vi.fn(),
    clearAllTargets: vi.fn(), selectionOwnerToken: 'selection-a', pendingUndoOperation: null,
    lastPropagation: null,
  },
  terms: [],
}));
vi.mock('../../stores/editorStore', () => ({ useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }) }));
vi.mock('../../stores/projectStore', () => ({ useProjectStore: () => ({ currentProject: null, currentFile: null, getProjectSessionToken: () => 1 }) }));
vi.mock('../../hooks/useGlossaryHighlight', () => ({ useGlossaryHighlight: () => ({ terms: state.terms }) }));
vi.mock('../../lib/propagationUndo', () => ({ getPropagationUndoCandidate: () => null, invokePropagationUndo: vi.fn() }));
vi.mock('./SegmentRow', () => ({ SegmentRow: ({ segment, compactColumns }: { segment: Segment; compactColumns: boolean }) => <div data-natural-row={segment.id} data-compact-columns={compactColumns}>{segment.source}</div> }));

import { SegmentGrid } from './SegmentGrid';

const observers = new Set<RowObserver>();
class RowObserver {
  target: Element | null = null;
  constructor(readonly callback: ResizeObserverCallback) { observers.add(this); }
  observe(target: Element) { this.target = target; }
  disconnect() { this.target = null; observers.delete(this); }
}
let widths: Record<string, number>;
let heights: Record<string, number>;
let sizerHeight: number;
let scrollbarWidth: number;
function notify(predicate: (target: Element) => boolean = () => true) {
  act(() => { for (const observer of [...observers]) if (observer.target && predicate(observer.target)) observer.callback([], observer as unknown as ResizeObserver); });
}
function rowBox(container: HTMLElement, id: string) {
  return container.querySelector(`[data-natural-row="${id}"]`)!.parentElement!.parentElement!;
}
function expectOffsets(container: HTMLElement, ids: string[], expectedHeights: number[]) {
  let top = 0;
  ids.forEach((id, index) => {
    const row = rowBox(container, id);
    expect(parseFloat(row.style.top)).toBe(top);
    expect(parseFloat(row.style.height)).toBe(expectedHeights[index]);
    top += expectedHeights[index]!;
  });
}

beforeEach(() => {
  state.editor.segments = ['a', 'b', 'c'].map(id => ({ id, source: `Text ${id}`, target: '', status: 'draft' }) as Segment);
  state.editor.filteredSegments = state.editor.segments;
  widths = { first: 600, second: 900 };
  sizerHeight = 500;
  scrollbarWidth = 17;
  heights = { 'first:a': 65.5, 'first:b': 133.75, 'first:c': 65.5, 'second:a': 80, 'second:b': 90, 'second:c': 80 };
  vi.stubGlobal('ResizeObserver', RowObserver);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(600);
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(function (this: HTMLElement) {
    return this.style.overflow === 'auto' ? 600 - scrollbarWidth : 600;
  });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const scope = this.closest('[data-grid-scope]')?.getAttribute('data-grid-scope') ?? 'first';
    const id = this.firstElementChild?.getAttribute('data-natural-row');
    const height = id ? heights[`${scope}:${id}`]! : this.classList.contains('h-full') ? sizerHeight : 500;
    const width = widths[scope]!;
    return { width, height, x: 0, y: 0, top: 0, left: 0, bottom: height, right: width, toJSON: () => ({}) };
  });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); observers.clear(); });

it('keeps child measurements through the initial parent cache reset, including fractional row heights', () => {
  const view = render(<div data-grid-scope="first"><SegmentGrid /></div>);
  expectOffsets(view.container, ['a', 'b', 'c'], [65.5, 133.75, 65.5]);
});

it('applies measurements when AutoSizer reveals a previously zero-height list without a grid rerender', () => {
  sizerHeight = 0;
  const view = render(<div data-grid-scope="first"><SegmentGrid /></div>);
  expect(view.container.querySelector('[data-natural-row]')).toBeNull();
  sizerHeight = 500;
  notify(target => target.classList.contains('h-full'));
  expectOffsets(view.container, ['a', 'b', 'c'], [65.5, 133.75, 65.5]);
});

it('updates real react-window offsets after dock width and natural content height changes', () => {
  const view = render(<div data-grid-scope="first"><SegmentGrid /></div>);
  widths.first = 400;
  heights['first:a'] = 90;
  heights['first:b'] = 220;
  heights['first:c'] = 100;
  notify();
  expectOffsets(view.container, ['a', 'b', 'c'], [90, 220, 100]);
  // A font/glossary/content resize without replacing the segment array or dock.
  heights['first:a'] = 110;
  notify(target => target.firstElementChild?.getAttribute('data-natural-row') === 'a');
  expectOffsets(view.container, ['a', 'b', 'c'], [110, 220, 100]);
  widths.first = 900;
  heights['first:a'] = 60;
  heights['first:b'] = 70;
  heights['first:c'] = 60;
  notify();
  expectOffsets(view.container, ['a', 'b', 'c'], [60, 70, 60]);
});

it('selects matching compact header and row columns from dock width and tracks the list scrollbar gutter', () => {
  const view = render(<div data-grid-scope="first"><SegmentGrid /></div>);
  const header = view.container.querySelector<HTMLElement>('[data-segment-grid-header]')!;
  const cellWidth = (name: string) => header.querySelector<HTMLElement>(`[data-segment-column="${name}"]`)!.style.width;
  expect([cellWidth('id'), cellWidth('status'), cellWidth('match')]).toEqual(['84px', '32px', '48px']);
  expect(header.querySelector('abbr')?.title).toBe('Status');
  expect(header.style.borderLeftWidth).toBe('4px');
  expect(header.style.paddingRight).toBe('17px');
  expect(view.container.querySelector('[data-natural-row]')!.getAttribute('data-compact-columns')).toBe('true');
  widths.first = 900;
  scrollbarWidth = 0;
  notify();
  expect([cellWidth('id'), cellWidth('status'), cellWidth('match')]).toEqual(['112px', '48px', '80px']);
  expect(header.style.paddingRight).toBe('0px');
  expect(view.container.querySelector('[data-natural-row]')!.getAttribute('data-compact-columns')).toBe('false');
  expectOffsets(view.container, ['a', 'b', 'c'], [65.5, 133.75, 65.5]);
});

it('remeasures replacement and reordered rows before computing their new offsets', () => {
  const view = render(<div data-grid-scope="first"><SegmentGrid /></div>);
  state.editor.filteredSegments = [state.editor.segments[2]!, { ...state.editor.segments[0]!, source: 'Much longer replacement' }];
  heights['first:a'] = 180;
  view.rerender(<div data-grid-scope="first"><SegmentGrid /></div>);
  expectOffsets(view.container, ['c', 'a'], [65.5, 180]);
  expect(view.container.querySelector('[data-natural-row="b"]')).toBeNull();
});

it('keeps simultaneous grid measurements independent and disconnects all row observers', () => {
  const first = render(<div data-grid-scope="first"><SegmentGrid /></div>);
  const second = render(<div data-grid-scope="second"><SegmentGrid /></div>);
  expectOffsets(first.container, ['a', 'b', 'c'], [65.5, 133.75, 65.5]);
  expectOffsets(second.container, ['a', 'b', 'c'], [80, 90, 80]);
  heights['second:a'] = 120;
  notify(target => target.closest('[data-grid-scope="second"]') !== null);
  expectOffsets(first.container, ['a', 'b', 'c'], [65.5, 133.75, 65.5]);
  expectOffsets(second.container, ['a', 'b', 'c'], [120, 90, 80]);
  first.unmount();
  second.unmount();
  expect(observers.size).toBe(0);
});
