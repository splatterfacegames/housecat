import type { ActionPresentation, MenuDefinition } from '@jethac/tools-frontend-stack/ui';
import { useAuthStore } from '../../stores/authStore';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';

const views = [
  ['editor', 'Translation editor'], ['context', 'Project context'],
  ['tm', 'Translation memories'], ['glossary', 'Glossaries'],
  ['characters', 'Character cards'], ['voice', 'Voice'], ['prompts', 'Prompts'],
  ['git', 'Version control'], ['project-settings', 'Project settings'],
] as const;

// Read authority again at invocation: a menu may outlive its project context.
export function createHousecatActions({ currentProject, currentFile } = useProjectStore.getState()): ActionPresentation[] {
  const ui = useUIStore.getState();
  const needsProject = currentProject ? undefined : 'Open a project first';
  const availability = (reason: string | undefined) => reason ? { disabled: true, disabledReason: reason } : {};
  return [
    { id: 'new', label: 'New project', aliases: ['create'], group: 'File', onInvoke: ui.openNewProjectModal },
    { id: 'settings', label: 'Settings', aliases: ['preferences', 'theme'], group: 'Application', onInvoke: ui.openSettingsModal },
    { id: 'import', label: 'Import file', group: 'File', ...availability(needsProject), onInvoke: () => {
      if (useProjectStore.getState().currentProject) ui.openImportFileModal();
    } },
    { id: 'export', label: 'Export current file', group: 'File', ...availability(needsProject ?? (currentFile ? undefined : 'Select a file first')), onInvoke: () => {
      const state = useProjectStore.getState();
      if (state.currentProject && state.currentFile) ui.openExportFileModal(state.currentFile.id, state.currentFile.filename);
    } },
    ...views.map(([view, label]): ActionPresentation => ({
      id: view, label, aliases: ['go', 'navigate', 'open'], group: 'Navigate', ...availability(needsProject),
      onInvoke: async () => {
        const projectId = useProjectStore.getState().currentProject?.id;
        if (!projectId || useUIStore.getState().currentView === view) return;
        if (!await useEditorStore.getState().saveSegment()) return;
        // New keystrokes during the pending save must also remain in the editor.
        if (useEditorStore.getState().isDirty || useProjectStore.getState().currentProject?.id !== projectId) return;
        useUIStore.getState().setCurrentView(view);
      },
    })),
    { id: 'shortcuts', label: 'Keyboard shortcuts', aliases: ['help', 'keys'], group: 'Help', onInvoke: ui.openKeyboardShortcutsModal },
    { id: 'account', label: 'Account settings', group: 'Account', onInvoke: ui.openSettingsModal },
    { id: 'logout', label: 'Log out', group: 'Account', onInvoke: async () => {
      if (await useEditorStore.getState().saveSegment() && !useEditorStore.getState().isDirty) await useAuthStore.getState().logout();
    } },
  ];
}

const items = (...ids: string[]) => ids.map(id => ({ id, actionId: id }));
export const housecatMenus: readonly MenuDefinition[] = [
  { id: 'file', label: 'File', items: items('new', 'import', 'export') },
  { id: 'navigate', label: 'Navigate', items: items(...views.map(([id]) => id)) },
  { id: 'application', label: 'Application', items: items('settings') },
  { id: 'account', label: 'Account', items: items('account', 'logout') },
  { id: 'help', label: 'Help', items: items('shortcuts') },
];
