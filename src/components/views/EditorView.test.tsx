import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Segment } from '../../types';

const state = vi.hoisted(() => ({
  editor: {
    segments: [] as Segment[], currentSegment: null as Segment | null,
    editingTarget: 'Unsaved translation', isDirty: true,
    selectionToken: 'selection-a', selectionGeneration: 1, redoStack: [],
    confirmSegment: vi.fn(), copySourceToTarget: vi.fn(), insertMatch: vi.fn(),
    nextSegment: vi.fn(), previousSegment: vi.fn(), pushHistory: vi.fn(),
    lockSegment: vi.fn(), setEditingTarget: vi.fn(),
  },
  project: { id: 'project-a', source_lang: 'en', target_lang: 'fr', settings: { tm_ids: [], glossary_ids: [] } },
  tm: { currentMatches: [], matchRequest: null, findMatches: vi.fn(), clearMatches: vi.fn() },
  ui: { splitViewHorizontal: false },
}));

vi.mock('../../stores/editorStore', () => ({ useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }) }));
vi.mock('../../stores/projectStore', () => ({ useProjectStore: Object.assign(() => ({ currentProject: state.project }), { getState: () => ({ currentProject: state.project, currentFile: null }) }) }));
vi.mock('../../stores/tmStore', () => ({ useTmStore: Object.assign(() => state.tm, { getState: () => state.tm }), isTmMatchOwnedBy: () => false }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => state.ui }));
vi.mock('../../lib/api', () => ({ glossaryApi: { findMatchingTerms: vi.fn().mockResolvedValue([]) } }));
vi.mock('../editor/SegmentGrid', () => ({ SegmentGrid: () => <div>Segment list</div> }));

import { EditorView } from './EditorView';

let dockSize = { width: 590, height: 534 };
const observers = new Set<DockObserver>();
class DockObserver {
  target: Element | null = null;
  constructor(readonly callback: ResizeObserverCallback) { observers.add(this); }
  observe(target: Element) { this.target = target; }
  disconnect() { this.target = null; observers.delete(this); }
}
function resize(width: number, height: number) {
  dockSize = { width, height };
  act(() => { for (const observer of [...observers]) observer.callback([], observer as unknown as ResizeObserver); });
}
const segment = { id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: 'Two words', target: 'Saved translation', status: 'draft', segment_number: 0, metadata: {} } as Segment;

beforeEach(() => {
  vi.clearAllMocks();
  state.editor.segments = [segment];
  state.editor.currentSegment = segment;
  state.editor.editingTarget = 'Unsaved translation';
  state.ui.splitViewHorizontal = false;
  dockSize = { width: 590, height: 534 };
  vi.stubGlobal('ResizeObserver', DockObserver);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return { x: 0, y: 0, top: 0, left: 0, bottom: dockSize.height, right: dockSize.width, ...dockSize, toJSON: () => ({}) };
  });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); observers.clear(); });

it('allocates a readable bounded editor from actual dock height, leaving the grid the remainder', () => {
  const view = render(<EditorView />);
  const editor = view.container.querySelector<HTMLElement>('[data-active-segment-editor]')!;
  const grid = view.container.querySelector<HTMLElement>('[data-editor-grid]')!;
  expect(editor.style.flexBasis).toBe('248px');
  expect(grid.style.flexGrow).toBe('1');
  expect(grid.style.minHeight).toBe('260px');
  expect(534 - parseFloat(editor.style.flexBasis) - 12).toBeGreaterThan(260);
  resize(965, 666);
  expect(editor.style.flexBasis).toBe('266px');
  expect(666 - parseFloat(editor.style.flexBasis) - 12).toBeGreaterThan(380);
  resize(965, 1400);
  expect(editor.style.flexBasis).toBe('320px');
  resize(590, 300);
  expect(editor.style.flexBasis).toBe('248px');
  expect(view.container.querySelector<HTMLElement>('[data-editor-workspace]')!.style.overflowY).toBe('auto');
  expect(view.getByRole('button', { name: /Confirm/ })).toBeTruthy();
});

it('keeps the live draft, selection, focus, and IME ownership while resizing and changing pane arrangement', () => {
  state.ui.splitViewHorizontal = true;
  const view = render(<EditorView />);
  const editor = view.container.querySelector<HTMLElement>('[data-active-segment-editor]')!;
  const textarea = view.getByPlaceholderText('Enter translation...') as HTMLTextAreaElement;
  textarea.focus();
  textarea.setSelectionRange(2, 7);
  fireEvent.compositionStart(textarea);
  expect(editor.style.flexDirection).toBe('column');
  resize(965, 666);
  expect(editor.style.flexDirection).toBe('row');
  expect(editor.style.flexBasis).toBe('213px');
  resize(590, 534);
  expect(editor.style.flexDirection).toBe('column');
  expect(state.ui.splitViewHorizontal).toBe(true);
  expect(view.getByPlaceholderText('Enter translation...')).toBe(textarea);
  expect(document.activeElement).toBe(textarea);
  expect(textarea.value).toBe('Unsaved translation');
  expect([textarea.selectionStart, textarea.selectionEnd]).toEqual([2, 7]);
  expect(fireEvent.keyDown(textarea, { key: 'l', ctrlKey: true, cancelable: true })).toBe(true);
  expect(state.editor.lockSegment).not.toHaveBeenCalled();
  expect(state.editor.setEditingTarget).not.toHaveBeenCalled();
  expect(state.editor.pushHistory).not.toHaveBeenCalled();
  expect(state.editor.confirmSegment).not.toHaveBeenCalled();
  expect(state.tm.findMatches).toHaveBeenCalledTimes(1);
  fireEvent.compositionEnd(textarea);
  fireEvent.keyDown(textarea, { key: 'l', ctrlKey: true });
  expect(state.editor.lockSegment).toHaveBeenCalledTimes(1);
});

it('contains long text without increasing allocation and keeps confirmation outside the scrolling text body', () => {
  state.editor.currentSegment = { ...segment, source: 'Long source text. '.repeat(300) };
  state.editor.editingTarget = 'Long unsaved translation. '.repeat(300);
  const view = render(<EditorView />);
  const textarea = view.getByPlaceholderText('Enter translation...') as HTMLTextAreaElement;
  const source = view.container.querySelector<HTMLElement>('[data-source-text]')!;
  const confirm = view.getByRole('button', { name: /Confirm/ });
  expect(view.container.querySelector<HTMLElement>('[data-active-segment-editor]')!.style.flexBasis).toBe('248px');
  expect(source.parentElement!.style.overflowY).toBe('auto');
  expect(textarea.parentElement!.contains(confirm)).toBe(false);
  expect(textarea.parentElement!.parentElement!.style.overflowY).toBe('auto');
  expect(textarea.style.fontSize).toBe('16px');
  expect(source.style.fontSize).toBe('16px');
});

it('starts observing when an empty workspace loads and releases the observer on unmount', () => {
  state.editor.segments = [];
  const view = render(<EditorView />);
  expect(observers.size).toBe(0);
  state.editor.segments = [segment];
  view.rerender(<EditorView />);
  expect(observers.size).toBe(1);
  state.editor.currentSegment = null;
  view.rerender(<EditorView />);
  expect(view.container.querySelector('[data-active-segment-editor]')).toBeNull();
  expect(view.container.querySelector<HTMLElement>('[data-editor-grid]')!.style.minHeight).toBe('0');
  view.unmount();
  expect(observers.size).toBe(0);
});
