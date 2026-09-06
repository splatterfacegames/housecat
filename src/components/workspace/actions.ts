import type { ActionPresentation, MenuDefinition } from '@jethac/tools-frontend-stack/ui';
import { useAuthStore } from '../../stores/authStore';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { runEditorIntent } from '../../lib/editorCommands';
import type { EditorIntent } from '../../lib/editorSession';
import { toast } from '../ui/Toast';

const reportActionError = (error: unknown) => toast.error(error instanceof Error ? error.message : 'The command could not be completed.');

/** File clicks use the same owner route as detached tool commands. */
export async function selectEditorFile(fileId: string): Promise<boolean> {
  try {
    await runEditorIntent({ type: 'select-file', fileId });
    return true;
  } catch (error) {
    reportActionError(error);
    return false;
  }
}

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
  const editorCommands: { id: string; label: string; intent: EditorIntent }[] = [
    { id: 'copy-source', label: 'Copy source to target', intent: { type: 'copy-source' } },
    { id: 'confirm', label: 'Confirm segment', intent: { type: 'confirm' } },
    { id: 'next-segment', label: 'Next segment', intent: { type: 'navigate', direction: 'next' } },
    { id: 'previous-segment', label: 'Previous segment', intent: { type: 'navigate', direction: 'previous' } },
  ];
  const actions: ActionPresentation[] = [
    { id: 'new', label: 'New project', aliases: ['create'], group: 'File', onInvoke: ui.openNewProjectModal },
    { id: 'settings', label: 'Settings', aliases: ['preferences', 'theme'], group: 'Application', onInvoke: ui.openSettingsModal },
    { id: 'import', label: 'Import file', group: 'File', ...availability(needsProject), onInvoke: () => {
      if (useProjectStore.getState().currentProject) ui.openImportFileModal();
    } },
    { id: 'export', label: 'Export current file', group: 'File', ...availability(needsProject ?? (currentFile ? undefined : 'Select a file first')), onInvoke: () => {
      const state = useProjectStore.getState();
      if (state.currentProject && state.currentFile) ui.openExportFileModal(state.currentFile.id, state.currentFile.filename);
    } },
    ...editorCommands.map(({ id, label, intent }): ActionPresentation => ({ id, label, group: 'Editor', ...availability(needsProject), onInvoke: () => runEditorIntent(intent) })),
    ...(['tm', 'qa', 'glossary', 'mt', 'notes', 'chat'] as const).map(panel => ({
      id: `panel-${panel}`, label: `Show ${panel === 'tm' ? 'translation memory' : panel === 'mt' ? 'machine translation' : panel === 'qa' ? 'quality checks' : panel} panel`,
      group: 'Panels', ...availability(needsProject), onInvoke: () => { if (useProjectStore.getState().currentProject) useUIStore.getState().setActiveRightPanel(panel); },
    })),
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
  // Menu, palette and sidebar invokers may discard the returned promise.
  return actions.map(action => ({ ...action, onInvoke: async () => {
    try { await action.onInvoke(); } catch (error) { reportActionError(error); }
  } }));
}

const items = (...ids: string[]) => ids.map(id => ({ id, actionId: id }));
export const housecatMenus: readonly MenuDefinition[] = [
  { id: 'file', label: 'File', items: items('new', 'import', 'export') },
  { id: 'navigate', label: 'Navigate', items: items(...views.map(([id]) => id)) },
  { id: 'editor', label: 'Editor', items: items('copy-source', 'confirm', 'previous-segment', 'next-segment') },
  { id: 'panels', label: 'Panels', items: items('panel-tm', 'panel-qa', 'panel-glossary', 'panel-mt', 'panel-notes', 'panel-chat') },
  { id: 'application', label: 'Application', items: items('settings') },
  { id: 'account', label: 'Account', items: items('account', 'logout') },
  { id: 'help', label: 'Help', items: items('shortcuts') },
];
