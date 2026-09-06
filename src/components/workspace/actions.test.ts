import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createHousecatActions, housecatMenus } from './actions';
import { useUIStore } from '../../stores/uiStore';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import type { Project } from '../../types';

describe('HouseCat action catalog', () => {
  beforeEach(() => {
    useProjectStore.setState({ currentProject: null, currentFile: null });
    useUIStore.setState({ currentView: 'editor', importFileModalOpen: false, exportFileModalOpen: false });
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
});
