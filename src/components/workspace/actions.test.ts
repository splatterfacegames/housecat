import type { WindowHostSession } from '@jethac/tools-frontend-stack/host';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createHousecatActions, housecatMenus, selectEditorFile } from './actions';
import { registerEditorIntentDispatcher } from '../../lib/editorCommands';
import { registerLogoutDispatcher } from '../../lib/sessionCommands';
import { registerWindowCommands } from '../../lib/windowCommands';
import { useAuthStore } from '../../stores/authStore';
import { toast } from '../ui/Toast';
import { useUIStore } from '../../stores/uiStore';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import type { Project } from '../../types';
import * as propagationUndo from '../../lib/propagationUndo';

describe('persistent propagation undo action', () => {
  it('passes the presentation candidate unchanged and reports an uncertain result honestly', async () => {
    const candidate = { label: 'Retry propagation undo', operationId: 'original' } as propagationUndo.PropagationUndoCandidate;
    const candidateSpy = vi.spyOn(propagationUndo, 'getPropagationUndoCandidate').mockReturnValue(candidate);
    const invoke = vi.spyOn(propagationUndo, 'invokePropagationUndo').mockResolvedValue({
      kind: 'uncertain', message: 'Retry the same undo operation.',
    });
    const warning = vi.spyOn(toast, 'warning').mockImplementation(() => undefined as never);
    const success = vi.spyOn(toast, 'success').mockImplementation(() => undefined as never);
    try {
      useProjectStore.setState({ currentProject: { id: 'project' } as Project });
      const action = createHousecatActions().find(value => value.id === 'undo-propagation')!;
      expect(action.label).toBe('Retry propagation undo');
      candidateSpy.mockReturnValue({ ...candidate, operationId: 'newer' });
      await action.onInvoke();
      expect(invoke).toHaveBeenCalledWith(candidate);
      expect(warning).toHaveBeenCalledWith('Retry the same undo operation.', { dedupeKey: 'persistent-propagation-undo' });
      expect(success).not.toHaveBeenCalled();
    } finally { candidateSpy.mockRestore(); invoke.mockRestore(); warning.mockRestore(); success.mockRestore(); }
  });

  it('emits no feedback for a stale candidate', async () => {
    const candidateSpy = vi.spyOn(propagationUndo, 'getPropagationUndoCandidate').mockReturnValue({
      label: 'Undo propagation',
    } as propagationUndo.PropagationUndoCandidate);
    const invoke = vi.spyOn(propagationUndo, 'invokePropagationUndo').mockResolvedValue({ kind: 'stale' });
    const warning = vi.spyOn(toast, 'warning').mockImplementation(() => undefined as never);
    const success = vi.spyOn(toast, 'success').mockImplementation(() => undefined as never);
    const error = vi.spyOn(toast, 'error').mockImplementation(() => undefined as never);
    try {
      await createHousecatActions().find(value => value.id === 'undo-propagation')!.onInvoke();
      expect(warning).not.toHaveBeenCalled();
      expect(success).not.toHaveBeenCalled();
      expect(error).not.toHaveBeenCalled();
    } finally { candidateSpy.mockRestore(); invoke.mockRestore(); warning.mockRestore(); success.mockRestore(); error.mockRestore(); }
  });
});

describe('HouseCat action catalog', () => {
  beforeEach(() => {
    useProjectStore.setState({ currentProject: null, currentFile: null });
    useUIStore.setState({ currentView: 'editor', importFileModalOpen: false, exportFileModalOpen: false });
  });

  it('offers everything the hand-built palette offered', () => {
    // The shared shell replaced a palette with its own command registry. That
    // registry was the larger of the two, so this is the list Cmd/Ctrl+K would
    // otherwise have quietly lost — every id here answers to a command the
    // deleted useCommands.ts had.
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    useEditorStore.setState({ currentSegment: { id: 's1', locked: false } as never });
    const ids = new Set(createHousecatActions().map(action => action.id));
    for (const id of [
      'jump-to-segment', 'next-untranslated', 'next-bookmark',
      'segment-save', 'segment-insert-tags', 'segment-bookmark', 'segment-lock',
      'segment-glossary-term',
      'statistics', 'checkpoint', 'new-tm', 'new-glossary', 'close-project',
      'search-segments', 'find-replace', 'concordance', 'pretranslate',
      'batch-qa', 'propagation',
      'toggle-sidebar', 'toggle-right-panel', 'split-orientation',
      // Detach has no keyboard route through the dock itself.
      'detach-workspace', 'detach-tm',
    ]) {
      expect(ids, `${id} is missing from the action catalog`).toContain(id);
    }
  });

  it('withholds segment commands until a segment is selected', () => {
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    useEditorStore.setState({ currentSegment: null });
    const actions = createHousecatActions();
    expect(actions.find(action => action.id === 'segment-save')?.disabledReason)
      .toBe('Select a segment first');
    // A project-scoped command is unaffected by the absence of a segment.
    expect(actions.find(action => action.id === 'concordance')?.disabledReason).toBeUndefined();
  });

  it('names every menu item after an action that exists', () => {
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    useEditorStore.setState({ currentSegment: { id: 's1', locked: false } as never });
    const ids = new Set(createHousecatActions().map(action => action.id));
    for (const menu of housecatMenus) {
      for (const item of menu.items) {
        expect(ids, `${menu.id} names a missing action`).toContain(item.id);
      }
    }
  });

  it('explains that separate windows need the desktop application', async () => {
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    const actions = createHousecatActions();
    const detach = actions.find(action => action.id === 'detach-workspace');
    expect(detach?.disabledReason).toBe('Separate windows require the desktop application');
    // Invoking it anyway must not throw past the caller.
    await detach?.onInvoke();
  });

  it('detaches through the registered native dispatcher', async () => {
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    const detachPanel = vi.fn().mockResolvedValue(undefined);
    const stop = registerTestWindow(detachPanel);
    try {
      const detach = createHousecatActions().find(action => action.id === 'detach-workspace');
      expect(detach?.disabledReason).toBeUndefined();
      await detach?.onInvoke();
      expect(detachPanel).toHaveBeenCalledWith('housecat.workspace');
    } finally {
      stop();
    }
  });

  it('surfaces a refused detach rather than throwing past the caller', async () => {
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    const stop = registerTestWindow(() =>
      Promise.reject(new Error('Save the current draft before moving panels')));
    const error = vi.spyOn(toast, 'error').mockImplementation(() => undefined as never);
    try {
      await createHousecatActions().find(action => action.id === 'detach-workspace')?.onInvoke();
      expect(error).toHaveBeenCalledWith('Save the current draft before moving panels');
    } finally {
      stop();
    }
  });

  it('explains unavailable actions and guards even a stale invocation', async () => {
    const actions = createHousecatActions();
    expect(actions.find(action => action.id === 'import')?.disabledReason).toBe('Open a project first');
    expect(actions.find(action => action.id === 'export')?.disabledReason).toBe('Open a project first');
    await actions.find(action => action.id === 'import')?.onInvoke();
    expect(useUIStore.getState().importFileModalOpen).toBe(false);
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    const openActions = createHousecatActions();
    expect(openActions.find(action => action.id === 'export')?.disabledReason).toBe('Select a file first');
    useProjectStore.setState({ currentProject: null });
    await openActions.find(action => action.id === 'import')?.onInvoke();
    expect(useUIStore.getState().importFileModalOpen).toBe(false);
  });

  it('retains the editor after failed saves and waits before navigating', async () => {
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    const save = vi.spyOn(useEditorStore.getState(), 'saveSegment').mockResolvedValue(false);
    await createHousecatActions().find(action => action.id === 'tm')?.onInvoke();
    expect(useUIStore.getState().currentView).toBe('editor');
    let finish!: (saved: boolean) => void;
    save.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const navigation = createHousecatActions().find(action => action.id === 'tm')?.onInvoke();
    expect(useUIStore.getState().currentView).toBe('editor');
    finish(true);
    await navigation;
    expect(useUIStore.getState().currentView).toBe('tm');
    save.mockRestore();
  });

  it('resolves every menu entry to the same complete palette catalog', () => {
    const actions = createHousecatActions();
    const ids = actions.map(action => action.id);
    expect(ids).toEqual(expect.arrayContaining(['new', 'settings', 'import', 'export', 'editor', 'context', 'tm', 'glossary', 'characters', 'voice', 'prompts', 'git', 'project-settings', 'shortcuts', 'account', 'logout']));
    for (const menu of housecatMenus) for (const item of menu.items) {
      if ('actionId' in item) expect(ids).toContain(item.actionId);
    }
  });

  it('routes editor menu commands and file selection through the active owner', async () => {
    useProjectStore.setState({ currentProject: { id: 'project' } as Project });
    const dispatch = vi.fn().mockResolvedValue(undefined);
    const remove = registerEditorIntentDispatcher(dispatch);
    try {
      const actions = createHousecatActions();
      for (const id of ['copy-source', 'confirm', 'next-segment', 'previous-segment']) {
        await actions.find(action => action.id === id)?.onInvoke();
      }
      await selectEditorFile('file-2');
      expect(dispatch.mock.calls.map(call => call[0])).toEqual([
        { type: 'copy-source' }, { type: 'confirm' }, { type: 'navigate', direction: 'next' },
        { type: 'navigate', direction: 'previous' }, { type: 'select-file', fileId: 'file-2' },
      ]);
    } finally { remove(); }
  });
});

it('keeps account authentication when the menu logout cannot release detached windows', async () => {
  const report = vi.spyOn(toast, 'error').mockReturnValue('logout-error');
  const logout = vi.spyOn(useAuthStore.getState(), 'logout').mockImplementation(() => {});
  const save = vi.spyOn(useEditorStore.getState(), 'saveSegment').mockResolvedValue(true);
  useEditorStore.setState({ isDirty: false });
  const release = vi.fn(async () => { throw new Error('children remain'); });
  const remove = registerLogoutDispatcher(release);
  try {
    await createHousecatActions().find(action => action.id === 'logout')!.onInvoke();
    expect(release).toHaveBeenCalledOnce(); expect(logout).not.toHaveBeenCalled();
    expect(report).toHaveBeenCalledWith('children remain');
  } finally { remove(); logout.mockRestore(); save.mockRestore(); report.mockRestore(); }
});

function registerTestWindow(detachPanel: (id: string) => Promise<void>) {
  const host = { identity: { secondary: false }, ownedPanelIds: ['housecat.workspace'], detachPanel } as unknown as WindowHostSession;
  return registerWindowCommands({ getHost: () => host, isReady: () => true, isBusy: () => false });
}
