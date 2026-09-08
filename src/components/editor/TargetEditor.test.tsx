import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Segment } from '../../types';

const state = vi.hoisted(() => ({
  editor: {
    editingTarget: '',
    isDirty: false,
    confirmSegment: vi.fn(),
    copySourceToTarget: vi.fn(),
    insertMatch: vi.fn(),
    nextSegment: vi.fn(),
    previousSegment: vi.fn(),
    pushHistory: vi.fn(),
    lockSegment: vi.fn(),
    setEditingTarget: vi.fn(),
    selectionToken: 'selection-a',
    redoStack: [],
    currentSegment: { id: 'segment-a', project_id: 'project-a', file_id: 'file-a' },
  },
  tm: { currentMatches: [{ tu: { id: 'tu-a', target: 'pressure relief valve' }, match_percentage: 100 }], matchRequest: { token: 'request-a' } },
  project: { id: 'project-a', settings: { glossary_ids: [] as string[] } },
}));

vi.mock('../../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }),
}));
vi.mock('../../stores/tmStore', () => ({
  useTmStore: Object.assign(() => state.tm, { getState: () => state.tm }),
  isTmMatchOwnedBy: () => true,
}));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({ currentProject: state.project }), { getState: () => ({ currentProject: state.project, currentFile: null }) }),
}));
vi.mock('../../lib/api', () => ({ glossaryApi: { findMatchingTerms: vi.fn().mockResolvedValue([]) } }));

import { TargetEditor } from './TargetEditor';

const segment = {
  id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: '<1>設定</1>', target: '', status: 'draft', segment_number: 0,
} as Segment;

beforeEach(() => {
  state.editor.editingTarget = '';
  state.editor.isDirty = false;
  state.editor.redoStack = [];
  state.editor.selectionToken = 'selection-a';
  state.editor.currentSegment = { id: 'segment-a', project_id: 'project-a', file_id: 'file-a' };
  [
    state.editor.confirmSegment,
    state.editor.copySourceToTarget,
    state.editor.insertMatch,
    state.editor.nextSegment,
    state.editor.previousSegment,
    state.editor.pushHistory,
    state.editor.lockSegment,
    state.editor.setEditingTarget,
  ].forEach(spy => spy.mockReset());
});

afterEach(cleanup);

it('leaves composing target-editor shortcuts to the IME', () => {
  const { getByPlaceholderText } = render(<TargetEditor segment={segment} />);
  const textarea = getByPlaceholderText('Enter translation...');

  fireEvent.compositionStart(textarea);
  const f8 = fireEvent.keyDown(textarea, { key: 'F8', cancelable: true });
  const lock = fireEvent.keyDown(textarea, { key: 'l', ctrlKey: true, cancelable: true });
  const completion = fireEvent.keyDown(textarea, { key: ' ', ctrlKey: true, cancelable: true });

  expect(f8).toBe(true);
  expect(lock).toBe(true);
  expect(completion).toBe(true);
  expect(state.editor.setEditingTarget).not.toHaveBeenCalled();
  expect(state.editor.lockSegment).not.toHaveBeenCalled();
  expect(document.querySelector('[data-autocomplete-open="true"]')).toBeNull();
});

it('guards legacy composition keyCode 229 before target-editor shortcuts', () => {
  const { getByPlaceholderText } = render(<TargetEditor segment={segment} />);
  const textarea = getByPlaceholderText('Enter translation...');
  const event = new KeyboardEvent('keydown', { key: 'l', ctrlKey: true, bubbles: true, cancelable: true });
  Object.defineProperty(event, 'keyCode', { value: 229 });
  textarea.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(false);
  expect(state.editor.lockSegment).not.toHaveBeenCalled();
});

it('releases autocomplete acceptance after compositionend', async () => {
  const view = render(<TargetEditor segment={segment} />);
  const textarea = view.getByPlaceholderText('Enter translation...');
  fireEvent.compositionStart(textarea);
  fireEvent.keyDown(textarea, { key: ' ', ctrlKey: true });
  expect(document.querySelector('[data-autocomplete-open="true"]')).toBeNull();
  fireEvent.compositionEnd(textarea);
  fireEvent.keyDown(textarea, { key: ' ', ctrlKey: true });
  await waitFor(() => expect(document.querySelector('[data-autocomplete-open="true"]')).not.toBeNull());
  const accept = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
  window.dispatchEvent(accept);

  expect(accept.defaultPrevented).toBe(true);
  expect(state.editor.setEditingTarget).toHaveBeenCalledTimes(1);
});

it('releases local shortcuts after composition loses and regains textarea focus', () => {
  const view = render(<TargetEditor segment={segment} />);
  const textarea = view.getByPlaceholderText('Enter translation...');
  fireEvent.compositionStart(textarea);
  fireEvent.blur(textarea);
  fireEvent.focus(textarea);
  const ordinaryLock = fireEvent.keyDown(textarea, { key: 'l', ctrlKey: true, cancelable: true });

  expect(ordinaryLock).toBe(false);
  expect(state.editor.lockSegment).toHaveBeenCalledTimes(1);
});

it('resets active composition ownership when a selection replacement reuses the editor', () => {
  const view = render(<TargetEditor segment={segment} />);
  fireEvent.compositionStart(view.getByPlaceholderText('Enter translation...'));

  const nextSegment = { ...segment, id: 'segment-b' };
  state.editor.currentSegment = { id: 'segment-b', project_id: 'project-a', file_id: 'file-a' };
  view.rerender(<TargetEditor segment={nextSegment} />);
  fireEvent.keyDown(view.getByPlaceholderText('Enter translation...'), { key: 'l', ctrlKey: true });

  expect(state.editor.lockSegment).toHaveBeenCalledTimes(1);
});

it('resets active composition ownership when the same segment receives a new selection token', () => {
  const view = render(<TargetEditor segment={segment} />);
  fireEvent.compositionStart(view.getByPlaceholderText('Enter translation...'));
  state.editor.selectionToken = 'selection-b';
  view.rerender(<TargetEditor segment={segment} />);
  fireEvent.keyDown(view.getByPlaceholderText('Enter translation...'), { key: 'l', ctrlKey: true });

  expect(state.editor.lockSegment).toHaveBeenCalledTimes(1);
});

it('keeps icon-only segment navigation discoverable and connected to its actions', () => {
  const view = render(<TargetEditor segment={segment} />);
  const previous = view.getByRole('button', { name: 'Previous segment' });
  const next = view.getByRole('button', { name: 'Next segment' });

  fireEvent.click(previous);
  fireEvent.click(next);

  expect(state.editor.previousSegment).toHaveBeenCalledTimes(1);
  expect(state.editor.nextSegment).toHaveBeenCalledTimes(1);
});
