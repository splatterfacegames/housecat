import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ReactNode } from 'react';
import { SegmentGrid } from './SegmentGrid';
import { useEditorStore } from '../../stores/editorStore';
import type { Segment } from '../../types';

vi.mock('./AutoSizer', () => ({ default: ({ children }: { children: (size: { width: number; height: number }) => ReactNode }) => children({ width: 440, height: 600 }) }));
vi.mock('./SegmentRow', () => ({ SegmentRow: ({ segment }: { segment: Segment }) => <div data-testid={segment.id}>{segment.target}</div> }));
let rowHeight = 124;
let observers: Array<() => void> = [];
beforeEach(() => {
  rowHeight = 124;
  observers = [];
  vi.stubGlobal('ResizeObserver', class {
    constructor(callback: () => void) { observers.push(callback); }
    observe() {}
    disconnect() {}
  });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return { height: this.firstElementChild?.getAttribute('data-testid') === 'first' ? rowHeight : 64 } as DOMRect;
  });
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  const first = { id: 'first', source: 'Welcome', target: 'Welcome home. Native save checked.', status: 'draft', metadata: {} } as Segment;
  const second = { ...first, id: 'second' };
  useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegmentIndex: -1 });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

function secondRowTop() {
  return screen.getByTestId('second').parentElement!.parentElement!.style.top;
}

it('keeps measured multiline row heights when the segment list resets', () => {
  render(<SegmentGrid />);
  expect(secondRowTop()).toBe('124px');
});

it('moves following rows when wrapping or font metrics change without a segment edit', () => {
  render(<SegmentGrid />);
  act(() => { rowHeight = 196; observers.forEach(notify => notify()); });
  expect(secondRowTop()).toBe('196px');
  act(() => { rowHeight = 80; observers.forEach(notify => notify()); });
  expect(secondRowTop()).toBe('80px');
});
