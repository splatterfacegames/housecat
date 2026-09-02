import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  editor: {
    currentSegment: { id: 'segment-a', project_id: 'project-a', file_id: 'file-a' },
    selectionGeneration: 1,
  },
  tm: {
    currentMatches: [{ tu: { id: 'tu-a', source: 'Hello', target: 'Bonjour' }, match_percentage: 100 }],
    matchRequest: { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1, token: 'request-a', status: 'ready' as 'ready' | 'pending' },
  },
  project: { id: 'project-a', settings: { glossary_ids: [] as string[] } },
}));

vi.mock('../../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }),
}));
vi.mock('../../stores/tmStore', () => ({
  useTmStore: Object.assign(() => state.tm, { getState: () => state.tm }),
  isTmMatchOwnedBy: (request: typeof state.tm.matchRequest, owner: { projectId: string; fileId: string; segmentId: string; selectionGeneration: number; requestToken: string | null }) =>
    Boolean(request && owner && request.status === 'ready' && request.token === owner.requestToken && request.projectId === owner.projectId && request.fileId === owner.fileId && request.segmentId === owner.segmentId && request.selectionGeneration === owner.selectionGeneration),
}));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({ currentProject: state.project }), {
    getState: () => ({ currentProject: state.project }),
  }),
}));
vi.mock('../../lib/api', () => ({ glossaryApi: { findMatchingTerms: vi.fn().mockResolvedValue([]) } }));

import { AutoComplete } from './AutoComplete';

beforeEach(() => {
  state.editor.currentSegment = { id: 'segment-a', project_id: 'project-a', file_id: 'file-a' };
  state.editor.selectionGeneration = 1;
  state.tm.currentMatches = [{ tu: { id: 'tu-a', source: 'Hello', target: 'Bonjour' }, match_percentage: 100 }];
  state.tm.matchRequest = { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1, token: 'request-a', status: 'ready' };
});

afterEach(cleanup);

it('does not select an autocomplete item after the segment request ownership changes', () => {
  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);

  state.editor.currentSegment = { id: 'segment-b', project_id: 'project-a', file_id: 'file-b' };
  state.editor.selectionGeneration = 2;
  state.tm.currentMatches = [];
  state.tm.matchRequest = { projectId: 'project-a', fileId: 'file-b', segmentId: 'segment-b', selectionGeneration: 2, token: 'request-b', status: 'pending' };
  fireEvent.keyDown(window, { key: 'Enter' });

  expect(onSelect).not.toHaveBeenCalled();
});

it('uses the current authorized target when the same TM unit is refreshed', () => {
  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
  state.tm.currentMatches = [{ tu: { id: 'tu-a', source: 'Hello', target: 'Bonjour refreshed' }, match_percentage: 100 }];

  fireEvent.click(document.querySelector('[data-index="0"]')!);

  expect(onSelect).toHaveBeenCalledWith('Bonjour refreshed', expect.objectContaining({ matchId: 'tu-a' }));
});

it('rejects a stale translation-history item when the same segment starts a new TM request', () => {
  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
  state.tm.matchRequest = { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1, token: 'request-b', status: 'ready' };

  fireEvent.keyDown(window, { key: 'Enter' });

  expect(onSelect).not.toHaveBeenCalled();
});
