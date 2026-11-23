import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Segment } from '../../types';

const state = vi.hoisted(() => ({
  editor: {
    editingTarget: '',
    editingTargetPresent: false,
    isDirty: false,
    confirmSegment: vi.fn(),
    copySourceToTarget: vi.fn(),
    insertMatch: vi.fn(),
    nextSegment: vi.fn(),
    previousSegment: vi.fn(),
    pushHistory: vi.fn(),
    lockSegment: vi.fn(),
    setEditingTarget: vi.fn(),
    markTargetIntentionallyEmpty: vi.fn(),
    clearTargetToUntranslated: vi.fn(),
    selectionToken: 'selection-a',
    redoStack: [],
    currentSegment: { id: 'segment-a', project_id: 'project-a', file_id: 'file-a' },
  },
  tm: { currentMatches: [], matchRequest: null },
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
  id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: 'Source', target: '', target_present: false, status: 'draft', segment_number: 0,
} as Segment;

beforeEach(() => {
  state.editor.editingTarget = '';
  state.editor.editingTargetPresent = false;
  state.editor.isDirty = false;
  state.editor.markTargetIntentionallyEmpty.mockReset();
  state.editor.clearTargetToUntranslated.mockReset();
});
afterEach(cleanup);

it('exposes "Mark as intentionally empty" and "Clear to untranslated" as two distinct store actions', () => {
  render(<TargetEditor segment={segment} />);
  fireEvent.click(screen.getByRole('button', { name: 'Mark as intentionally empty' }));
  expect(state.editor.markTargetIntentionallyEmpty).toHaveBeenCalledTimes(1);
  expect(state.editor.clearTargetToUntranslated).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Clear to untranslated' }));
  expect(state.editor.clearTargetToUntranslated).toHaveBeenCalledTimes(1);
  expect(state.editor.markTargetIntentionallyEmpty).toHaveBeenCalledTimes(1);
});

it('shows the present-empty state distinctly from an untranslated one', () => {
  state.editor.editingTargetPresent = true;
  const { rerender } = render(<TargetEditor segment={{ ...segment, target_present: true }} />);
  expect(screen.getByText('Intentionally empty')).toBeTruthy();
  state.editor.editingTargetPresent = false;
  rerender(<TargetEditor segment={segment} />);
  expect(screen.queryByText('Intentionally empty')).toBeNull();
  state.editor.editingTargetPresent = true;
  state.editor.editingTarget = 'text';
  rerender(<TargetEditor segment={{ ...segment, target: 'text', target_present: true }} />);
  expect(screen.queryByText('Intentionally empty')).toBeNull();
});

it('disables both presence actions on a locked segment', () => {
  render(<TargetEditor segment={{ ...segment, locked: true }} />);
  expect((screen.getByRole('button', { name: 'Mark as intentionally empty' }) as HTMLButtonElement).disabled).toBe(true);
  expect((screen.getByRole('button', { name: 'Clear to untranslated' }) as HTMLButtonElement).disabled).toBe(true);
});
