import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  currentResult: { translated_text: 'MT suggestion', provider: 'deepl' } as { translated_text: string; provider: string } | null,
  resultIdentity: 'request-a' as string | null,
  resultOwned: true,
}));

const tmState = vi.hoisted(() => ({
  currentMatches: [{ tu: { id: 'tu-a', target: 'A target' } }],
  matchRequest: {
    projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1,
    token: 'tm-match-a', status: 'ready' as const,
  },
}));

const mocks = vi.hoisted(() => ({
  insertMatch: vi.fn(),
  selectSegmentById: vi.fn(),
  goToMatchSource: vi.fn(),
  noop: vi.fn(),
}));

const editorState = vi.hoisted(() => ({
  confirmSegment: mocks.noop,
  copySourceToTarget: mocks.noop,
  nextSegment: mocks.noop,
  previousSegment: mocks.noop,
  nextUntranslated: mocks.noop,
  nextTranslated: mocks.noop,
  previousUntranslated: mocks.noop,
  nextWithNote: mocks.noop,
  previousWithNote: mocks.noop,
  nextUniqueSegment: mocks.noop,
  saveSegment: mocks.noop,
  insertMatch: mocks.insertMatch,
  undo: mocks.noop,
  redo: mocks.noop,
  canUndo: () => false,
  canRedo: () => false,
  currentSegment: null as { id: string; project_id: string; file_id: string; source: string; target: string } | null,
  selectionGeneration: 1,
  lockSegment: mocks.noop,
  setEditingTarget: mocks.noop,
  cycleCase: mocks.noop,
  insertAllMissingTags: mocks.noop,
  historyBack: mocks.noop,
  historyForward: mocks.noop,
  canHistoryBack: () => false,
  canHistoryForward: () => false,
  toggleBookmark: mocks.noop,
  nextBookmark: mocks.noop,
  previousBookmark: mocks.noop,
  selectSegmentById: mocks.selectSegmentById,
}));

vi.mock('../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => editorState, { getState: () => editorState }),
}));
vi.mock('../stores/uiStore', () => ({
  useUIStore: Object.assign(() => ({
    openSettingsModal: mocks.noop,
    openNewProjectModal: mocks.noop,
    openImportFileModal: mocks.noop,
    openCheckpointModal: mocks.noop,
    openPropagationModal: mocks.noop,
    openJumpToSegmentModal: mocks.noop,
    openSearchSegmentModal: mocks.noop,
    openBatchQaModal: mocks.noop,
    openStatisticsModal: mocks.noop,
    openPretranslateModal: mocks.noop,
    openFindReplaceModal: mocks.noop,
    openKeyboardShortcutsModal: mocks.noop,
    toggleLeftPanel: mocks.noop,
    toggleRightPanel: mocks.noop,
    setActiveRightPanel: mocks.noop,
    openConcordanceSearch: mocks.noop,
    openAddGlossaryTermModal: mocks.noop,
    commandPaletteOpen: false,
    toggleCommandPalette: mocks.noop,
  }), {
    getState: () => ({ lastSearch: null }),
  }),
}));
vi.mock('../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({ currentProject: { id: 'project-a', source_lang: 'en', target_lang: 'ja', settings: { glossary_ids: [] } }, currentFile: null }), {
    getState: () => ({ currentProject: { id: 'project-a', source_lang: 'en', target_lang: 'ja', settings: { glossary_ids: [] } }, currentFile: null }),
  }),
}));
vi.mock('../stores/tmStore', () => ({
  useTmStore: Object.assign(() => ({ currentMatches: tmState.currentMatches, goToMatchSource: mocks.goToMatchSource }), {
    getState: () => tmState,
  }),
  isTmMatchOwnedBy: (request: typeof tmState.matchRequest, owner: { projectId: string; fileId: string; segmentId: string; selectionGeneration: number; requestToken?: string | null }) =>
    Boolean(request && request.status === 'ready' && typeof owner.requestToken === 'string' && request.token === owner.requestToken && request.projectId === owner.projectId && request.fileId === owner.fileId && request.segmentId === owner.segmentId && request.selectionGeneration === owner.selectionGeneration),
}));
vi.mock('../stores/mtStore', () => ({
  hasOwnedMtResultAtEvent: (
    result: { translated_text: string } | null,
    identity: string | null,
    owned: boolean,
    owner: { segmentId: string; selectionGeneration: number } | null,
    current: { segmentId: string; selectionGeneration: number } | null,
  ) => Boolean(result && identity && owned && owner && current &&
    owner.segmentId === current.segmentId && owner.selectionGeneration === current.selectionGeneration),
  useMtStore: Object.assign(
    () => ({
      currentResult: state.currentResult,
      resultIdentity: state.resultIdentity,
      resultOwned: state.resultOwned,
    }),
    {
      getState: () => ({
        currentResult: state.currentResult,
        resultIdentity: state.resultIdentity,
        resultOwned: state.resultOwned,
        provider: 'deepl',
        configurationRevision: 0,
        resultOwner: {
          requestIdentity: 'request-a',
          projectId: 'project-a', projectSourceLang: 'en', projectTargetLang: 'ja',
          fileId: 'file-a', segmentId: 'segment-a', segmentSource: 'Source', segmentTarget: '',
          selectionGeneration: 1, selectionToken: '', provider: 'deepl',
          configurationRevision: 0, glossaryIds: [], glossaryRevision: 0,
        },
      }),
    }
  ),
}));

import { useKeyboardShortcuts } from './useKeyboardShortcuts';

function Harness() {
  useKeyboardShortcuts();
  return <textarea aria-label="target" />;
}

beforeEach(() => {
  vi.clearAllMocks();
  state.currentResult = { translated_text: 'MT suggestion', provider: 'deepl' };
  state.resultIdentity = 'request-a';
  state.resultOwned = true;
  tmState.currentMatches = [{ tu: { id: 'tu-a', target: 'A target' } }];
  tmState.matchRequest = {
    projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1,
    token: 'tm-match-a', status: 'ready',
  };
  editorState.currentSegment = {
    id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: 'Source', target: '',
  };
  editorState.selectionGeneration = 1;
  mocks.goToMatchSource.mockReset();
  mocks.goToMatchSource.mockReturnValue(null);
});

afterEach(cleanup);

it('does not let the global MT shortcut insert after result ownership changes', () => {
  const { rerender } = render(<Harness />);
  const target = document.querySelector('textarea')!;

  fireEvent.keyDown(target, { key: 'm', ctrlKey: true });
  expect(mocks.insertMatch).toHaveBeenCalledTimes(1);

  state.resultIdentity = 'request-b';
  state.resultOwned = false;
  rerender(<Harness />);
  fireEvent.keyDown(target, { key: 'm', ctrlKey: true });

  expect(mocks.insertMatch).toHaveBeenCalledTimes(1);
});

it('does not insert a result after the live selection changes synchronously', () => {
  render(<Harness />);
  const target = document.querySelector('textarea')!;

  editorState.currentSegment = {
    id: 'segment-b', project_id: 'project-a', file_id: 'file-b', source: 'Other', target: '',
  };
  editorState.selectionGeneration = 2;

  fireEvent.keyDown(target, { key: 'm', ctrlKey: true });

  expect(mocks.insertMatch).not.toHaveBeenCalled();
});

it('does not insert or save a TM result after the current segment ownership changes', () => {
  render(<Harness />);
  const target = document.querySelector('textarea')!;

  fireEvent.keyDown(target, { key: 'r', ctrlKey: true });
  expect(mocks.insertMatch).toHaveBeenCalledWith('A target');
  expect(editorState.saveSegment).toHaveBeenCalledTimes(1);

  vi.clearAllMocks();
  tmState.matchRequest = {
    projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-b', selectionGeneration: 2,
    token: 'tm-match-b', status: 'ready',
  };
  tmState.currentMatches = [];
  editorState.currentSegment = {
    id: 'segment-b', project_id: 'project-a', file_id: 'file-a', source: 'Other', target: '',
  };
  editorState.selectionGeneration = 2;
  fireEvent.keyDown(target, { key: 'r', ctrlKey: true });

  expect(mocks.insertMatch).not.toHaveBeenCalled();
  expect(editorState.saveSegment).not.toHaveBeenCalled();
});

it('navigates to a proven cross-file TM source in project-wide scope', () => {
  render(<Harness />);
  const target = document.querySelector('textarea')!;
  mocks.goToMatchSource.mockReturnValue({ projectId: 'project-a', fileId: 'file-b', segmentId: 'segment-b' });

  fireEvent.keyDown(target, { key: 'M', ctrlKey: true, shiftKey: true });

  expect(mocks.selectSegmentById).toHaveBeenCalledWith('segment-b', {
    projectId: 'project-a', fileId: 'file-b', segmentId: 'segment-b',
  });
});
