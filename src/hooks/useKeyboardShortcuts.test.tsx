import { fireEvent, render } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  currentResult: { translated_text: 'MT suggestion', provider: 'deepl' } as { translated_text: string; provider: string } | null,
  resultIdentity: 'request-a' as string | null,
  resultOwned: true,
}));

const mocks = vi.hoisted(() => ({
  insertMatch: vi.fn(),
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
  currentSegment: null,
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
}));

vi.mock('../stores/editorStore', () => ({
  useEditorStore: () => editorState,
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
vi.mock('../stores/tmStore', () => ({
  useTmStore: () => ({ currentMatches: [], goToMatchSource: () => null }),
}));
vi.mock('../stores/mtStore', () => ({
  hasOwnedMtResult: (result: { translated_text: string } | null, identity: string | null, owned: boolean) =>
    Boolean(result && identity && owned),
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
});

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
