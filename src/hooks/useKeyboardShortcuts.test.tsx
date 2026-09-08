import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  currentResult: { translated_text: 'MT suggestion', provider: 'deepl' } as { translated_text: string; provider: string } | null,
  resultIdentity: 'request-a' as string | null,
  resultOwned: true,
  settingsModalOpen: false,
  commandPaletteOpen: false,
}));

const tmState = vi.hoisted(() => ({
  currentMatches: [{ tu: { id: 'tu-a', target: 'A target' } }],
  matchRequest: {
    projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1,
    token: 'tm-match-a', status: 'ready' as const,
  },
}));

const projectState = vi.hoisted(() => ({
  currentFile: { id: 'file-a', project_id: 'project-a' } as { id: string; project_id: string } | null,
}));

const mocks = vi.hoisted(() => ({
  insertMatch: vi.fn(),
  selectSegmentById: vi.fn(),
  goToMatchSource: vi.fn(),
  openStatisticsModal: vi.fn(),
  nextWithNote: vi.fn(),
  previousUntranslated: vi.fn(),
  saveSegment: vi.fn(),
  openNewProjectModal: vi.fn(),
  confirmSegment: vi.fn(),
  toggleCommandPalette: vi.fn(),
  noop: vi.fn(),
}));

const editorState = vi.hoisted(() => ({
  confirmSegment: mocks.confirmSegment,
  copySourceToTarget: mocks.noop,
  nextSegment: mocks.noop,
  previousSegment: mocks.noop,
  nextUntranslated: mocks.noop,
  nextTranslated: mocks.noop,
  previousUntranslated: mocks.previousUntranslated,
  nextWithNote: mocks.nextWithNote,
  previousWithNote: mocks.noop,
  nextUniqueSegment: mocks.noop,
  saveSegment: mocks.saveSegment,
  insertMatch: mocks.insertMatch,
  undo: mocks.noop,
  redo: mocks.noop,
  canUndo: () => false,
  canRedo: () => false,
  currentSegment: null as { id: string; project_id: string; file_id: string; source: string; target: string } | null,
  selectionGeneration: 1,
  selectionToken: '',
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
    openNewProjectModal: mocks.openNewProjectModal,
    openImportFileModal: mocks.noop,
    openCheckpointModal: mocks.noop,
    openPropagationModal: mocks.noop,
    openJumpToSegmentModal: mocks.noop,
    openSearchSegmentModal: mocks.noop,
    openBatchQaModal: mocks.noop,
    openStatisticsModal: mocks.openStatisticsModal,
    openPretranslateModal: mocks.noop,
    openFindReplaceModal: mocks.noop,
    openKeyboardShortcutsModal: mocks.noop,
    toggleLeftPanel: mocks.noop,
    toggleRightPanel: mocks.noop,
    setActiveRightPanel: mocks.noop,
    openConcordanceSearch: mocks.noop,
    openAddGlossaryTermModal: mocks.noop,
    commandPaletteOpen: false,
    toggleCommandPalette: mocks.toggleCommandPalette,
  }), {
    getState: () => ({ lastSearch: null, commandPaletteOpen: state.commandPaletteOpen, settingsModalOpen: state.settingsModalOpen }),
  }),
}));
vi.mock('../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({ currentProject: { id: 'project-a', source_lang: 'en', target_lang: 'ja', settings: { glossary_ids: [] } }, currentFile: projectState.currentFile }), {
    getState: () => ({ currentProject: { id: 'project-a', source_lang: 'en', target_lang: 'ja', settings: { glossary_ids: [] } }, currentFile: projectState.currentFile }),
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
  opaqueMtRequestIdentity: (identity: string) => `opaque-${identity}`,
  hasOwnedMtResultAtEvent: (
    result: { translated_text: string } | null,
    identity: string | null,
    owned: boolean,
    owner: Record<string, unknown> | null,
    current: Record<string, unknown> | null,
  ) => Boolean(result && identity && owned && owner && current && owner.requestIdentity === `opaque-${identity}` &&
    Object.keys(owner).every((key) => JSON.stringify(owner[key]) === JSON.stringify(current[key]))),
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
          requestIdentity: 'opaque-request-a',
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

function ModalHarness() {
  useKeyboardShortcuts();
  return <div role="dialog"><button type="button">Confirm</button></div>;
}

beforeEach(() => {
  vi.clearAllMocks();
  state.currentResult = { translated_text: 'MT suggestion', provider: 'deepl' };
  state.resultIdentity = 'request-a';
  state.resultOwned = true;
  state.settingsModalOpen = false;
  state.commandPaletteOpen = false;
  tmState.currentMatches = [{ tu: { id: 'tu-a', target: 'A target' } }];
  tmState.matchRequest = {
    projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1,
    token: 'tm-match-a', status: 'ready',
  };
  editorState.currentSegment = {
    id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: 'Source', target: '',
  };
  editorState.selectionGeneration = 1;
  editorState.selectionToken = '';
  projectState.currentFile = { id: 'file-a', project_id: 'project-a' };
  mocks.goToMatchSource.mockReset();
  mocks.goToMatchSource.mockReturnValue(null);
  mocks.openStatisticsModal.mockReset();
  mocks.nextWithNote.mockReset();
  mocks.previousUntranslated.mockReset();
  mocks.saveSegment.mockReset();
  mocks.openNewProjectModal.mockReset();
  mocks.confirmSegment.mockReset();
  mocks.toggleCommandPalette.mockReset();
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

it('does not run global commands on the native recovery surface while preserving browser copy', () => {
  render(<><Harness /><div data-native-recovery-surface><button type="button">Recovery control</button></div></>);
  const target = screen.getByRole('textbox', { name: 'target' });
  const recovery = screen.getByRole('button', { name: 'Recovery control' });

  fireEvent.keyDown(target, { key: 'k', ctrlKey: true });
  expect(mocks.toggleCommandPalette).toHaveBeenCalledOnce();
  mocks.toggleCommandPalette.mockClear();

  fireEvent.keyDown(recovery, { key: 'k', ctrlKey: true });
  expect(mocks.toggleCommandPalette).not.toHaveBeenCalled();

  const copy = new KeyboardEvent('keydown', { key: 'c', ctrlKey: true, bubbles: true, cancelable: true });
  recovery.dispatchEvent(copy);
  expect(copy.defaultPrevented).toBe(false);

  for (const shiftKey of [false, true]) {
    const tab = new KeyboardEvent('keydown', { key: 'Tab', shiftKey, bubbles: true, cancelable: true });
    recovery.dispatchEvent(tab);
    expect(tab.defaultPrevented).toBe(false);
  }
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

it('does not swallow Ctrl+M in API-key inputs or while a modal is open', () => {
  render(<Harness />);
  const input = document.createElement('input');
  input.type = 'password';
  document.body.appendChild(input);

  const inputEvent = new KeyboardEvent('keydown', { key: 'm', ctrlKey: true, bubbles: true, cancelable: true });
  input.dispatchEvent(inputEvent);
  expect(inputEvent.defaultPrevented).toBe(false);
  expect(mocks.insertMatch).not.toHaveBeenCalled();

  state.settingsModalOpen = true;
  const modalEvent = new KeyboardEvent('keydown', { key: 'm', ctrlKey: true, bubbles: true, cancelable: true });
  document.dispatchEvent(modalEvent);
  expect(modalEvent.defaultPrevented).toBe(false);
  expect(mocks.insertMatch).not.toHaveBeenCalled();
  state.settingsModalOpen = false;
  state.commandPaletteOpen = true;
  const paletteEvent = new KeyboardEvent('keydown', { key: 'm', ctrlKey: true, bubbles: true, cancelable: true });
  document.dispatchEvent(paletteEvent);
  expect(paletteEvent.defaultPrevented).toBe(false);
  expect(mocks.insertMatch).not.toHaveBeenCalled();
  input.remove();
});

it('does not insert when the live target text differs from the accepted owner', () => {
  render(<Harness />);
  const target = document.querySelector('textarea')!;
  editorState.currentSegment = {
    id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: 'Source', target: 'edited',
  };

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
  projectState.currentFile = null;
  mocks.goToMatchSource.mockReturnValue({ projectId: 'project-a', fileId: 'file-b', segmentId: 'segment-b' });

  fireEvent.keyDown(target, { key: 'M', ctrlKey: true, shiftKey: true });

  expect(mocks.selectSegmentById).toHaveBeenCalledWith('segment-b', {
    projectId: 'project-a', fileId: 'file-b', segmentId: 'segment-b',
  });
});

it('defers global confirm and tab ownership while a modal is mounted', () => {
  render(<ModalHarness />);
  const dialog = screen.getByRole('dialog');

  fireEvent.keyDown(dialog, { key: 'Enter', ctrlKey: true });
  const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
  dialog.dispatchEvent(tab);
  fireEvent.keyDown(document.body, { key: 'Enter', ctrlKey: true });

  expect(tab.defaultPrevented).toBe(false);
  expect(editorState.confirmSegment).not.toHaveBeenCalled();
});

it.each([
  { shiftKey: false, direction: 'forward' },
  { shiftKey: true, direction: 'backward' },
])('leaves ordinary $direction Tab traversal to the browser throughout the workspace', ({ shiftKey }) => {
  render(<><Harness /><button type="button">Grid action</button><div data-source-text tabIndex={0}>Source</div></>);
  const gridAction = screen.getByRole('button', { name: 'Grid action' });
  const target = screen.getByRole('textbox', { name: 'target' });
  gridAction.focus();

  const fromAction = new KeyboardEvent('keydown', { key: 'Tab', shiftKey, bubbles: true, cancelable: true });
  gridAction.dispatchEvent(fromAction);

  expect(fromAction.defaultPrevented).toBe(false);
  // Synthetic keyboard events do not run jsdom's browser focus algorithm. A
  // global focus toggle would still be observable here and must not run.
  expect(document.activeElement).toBe(gridAction);

  target.focus();
  const fromEditor = new KeyboardEvent('keydown', { key: 'Tab', shiftKey, bubbles: true, cancelable: true });
  target.dispatchEvent(fromEditor);
  expect(fromEditor.defaultPrevented).toBe(false);
  expect(document.activeElement).toBe(target);
});

it('retains the explicit modified editor focus command', () => {
  render(<><Harness /><button type="button">Grid action</button></>);
  const gridAction = screen.getByRole('button', { name: 'Grid action' });
  const target = screen.getByRole('textbox', { name: 'target' });
  gridAction.focus();

  const event = new KeyboardEvent('keydown', {
    key: 'e', ctrlKey: true, altKey: true, bubbles: true, cancelable: true,
  });
  gridAction.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(true);
  expect(document.activeElement).toBe(target);
});

it('leaves Enter with a focused workspace control instead of redirecting to the editor', () => {
  render(<><Harness /><button type="button">Grid action</button></>);
  const gridAction = screen.getByRole('button', { name: 'Grid action' });
  gridAction.focus();

  const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
  gridAction.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(false);
  expect(document.activeElement).toBe(gridAction);
});

it('dispatches specific modifier chords before generic shortcuts', () => {
  render(<Harness />);
  const target = document.querySelector('textarea')!;

  fireEvent.keyDown(target, { key: 's', ctrlKey: true, altKey: true });
  fireEvent.keyDown(target, { key: 'n', ctrlKey: true, altKey: true });
  fireEvent.keyDown(target, { key: 'ArrowUp', ctrlKey: true, altKey: true });

  expect(mocks.openStatisticsModal).toHaveBeenCalledTimes(1);
  expect(mocks.nextWithNote).toHaveBeenCalledTimes(1);
  expect(mocks.previousUntranslated).toHaveBeenCalledTimes(1);
  expect(mocks.saveSegment).not.toHaveBeenCalled();
  expect(mocks.openNewProjectModal).not.toHaveBeenCalled();
});

it.each([
  { key: 'Enter', ctrlKey: true, affected: 'confirm' },
  { key: 's', ctrlKey: true, affected: 'save' },
  { key: '1', ctrlKey: true, affected: 'tm' },
  { key: 'k', ctrlKey: true, affected: 'palette' },
])('leaves composing Ctrl+$key to the IME without preventing it or invoking $affected', ({ key, ctrlKey }) => {
  render(<Harness />);
  const target = screen.getByLabelText('target');
  const event = new KeyboardEvent('keydown', { key, ctrlKey, bubbles: true, cancelable: true, isComposing: true });
  target.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(false);
  expect(mocks.confirmSegment).not.toHaveBeenCalled();
  expect(mocks.saveSegment).not.toHaveBeenCalled();
  expect(mocks.insertMatch).not.toHaveBeenCalled();
  expect(mocks.toggleCommandPalette).not.toHaveBeenCalled();
});

it('leaves a legacy 229 event to the IME', () => {
  render(<Harness />);
  const target = screen.getByLabelText('target');
  const event = new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true, cancelable: true });
  Object.defineProperty(event, 'keyCode', { value: 229 });
  target.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(false);
  expect(mocks.confirmSegment).not.toHaveBeenCalled();
});

it.each([false, true])('leaves composing Tab traversal to the IME and browser (shift=%s)', (shiftKey) => {
  render(<Harness />);
  const target = screen.getByLabelText('target');
  fireEvent.compositionStart(target);
  const event = new KeyboardEvent('keydown', {
    key: 'Tab', shiftKey, bubbles: true, cancelable: true,
  });
  target.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(false);
  expect(mocks.confirmSegment).not.toHaveBeenCalled();
  expect(mocks.saveSegment).not.toHaveBeenCalled();
});

it('keeps false-flag keys with their composing target and restores one normal shortcut after compositionend', () => {
  render(<Harness />);
  const target = screen.getByLabelText('target');
  fireEvent.compositionStart(target);
  const composingSave = new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true });
  target.dispatchEvent(composingSave);

  expect(composingSave.defaultPrevented).toBe(false);
  expect(mocks.saveSegment).not.toHaveBeenCalled();

  fireEvent.compositionEnd(target);
  const ordinarySave = new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true });
  target.dispatchEvent(ordinarySave);

  expect(ordinarySave.defaultPrevented).toBe(true);
  expect(mocks.saveSegment).toHaveBeenCalledTimes(1);
});

it('clears composition ownership on focus departure so another input is not suppressed', () => {
  render(<Harness />);
  const target = screen.getByLabelText('target');
  const other = document.createElement('textarea');
  document.body.appendChild(other);
  fireEvent.compositionStart(target);
  fireEvent.focusOut(target);
  const event = new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true });
  other.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(true);
  expect(mocks.saveSegment).toHaveBeenCalledTimes(1);
  other.remove();
});

it('clears composition ownership when the hook is unmounted and remounted', () => {
  const view = render(<Harness />);
  const target = screen.getByLabelText('target');
  fireEvent.compositionStart(target);
  view.unmount();

  render(<Harness />);
  const replacement = screen.getByLabelText('target');
  const event = new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true });
  replacement.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(true);
  expect(mocks.saveSegment).toHaveBeenCalledTimes(1);
});
