import type { ActionPresentation, MenuDefinition } from '@jethac/tools-frontend-stack/ui';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { runEditorIntent } from '../../lib/editorCommands';
import { runLogout } from '../../lib/sessionCommands';
import { windowCommands } from '../../lib/windowCommands';
import { editorToolPanelId } from './editorToolPanels';
import type { EditorIntent } from '../../lib/editorSession';
import { toast } from '../ui/Toast';
import { getPropagationUndoCandidate, invokePropagationUndo } from '../../lib/propagationUndo';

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
  const propagationUndo = getPropagationUndoCandidate();
  const needsProject = currentProject ? undefined : 'Open a project first';
  const availability = (reason: string | undefined) => reason ? { disabled: true, disabledReason: reason } : {};
  const editorCommands: { id: string; label: string; intent: EditorIntent }[] = [
    { id: 'copy-source', label: 'Copy source to target', intent: { type: 'copy-source' } },
    { id: 'confirm', label: 'Confirm segment', intent: { type: 'confirm' } },
    { id: 'next-segment', label: 'Next segment', intent: { type: 'navigate', direction: 'next' } },
    { id: 'previous-segment', label: 'Previous segment', intent: { type: 'navigate', direction: 'previous' } },
  ];
  // Editor actions with no intent of their own; they act on the current
  // segment through the store, and are only offered when there is one.
  const editor = useEditorStore.getState();
  const needsSegment = editor.currentSegment ? undefined : 'Select a segment first';
  const segmentCommands: { id: string; label: string; aliases?: string[]; run: () => void }[] = [
    { id: 'segment-save', label: 'Save segment', run: () => void useEditorStore.getState().saveSegment() },
    { id: 'segment-insert-tags', label: 'Insert all missing tags', aliases: ['placeholders', 'markup'],
      run: () => useEditorStore.getState().insertAllMissingTags() },
    { id: 'segment-bookmark', label: 'Toggle bookmark on segment', aliases: ['flag', 'marked'],
      run: () => useEditorStore.getState().toggleBookmark() },
    { id: 'segment-lock', label: editor.currentSegment?.locked ? 'Unlock segment' : 'Lock segment',
      run: () => void useEditorStore.getState().lockSegment(!useEditorStore.getState().currentSegment?.locked) },
    { id: 'segment-glossary-term', label: 'Add glossary term…', aliases: ['terminology', 'new term'],
      run: () => useUIStore.getState().openAddGlossaryTermModal() },
  ];
  // Navigation that moves the selection rather than changing the view.
  const navigationCommands: { id: string; label: string; aliases?: string[]; run: () => void }[] = [
    { id: 'jump-to-segment', label: 'Jump to segment…', aliases: ['goto', 'line', 'number'],
      run: () => useUIStore.getState().openJumpToSegmentModal() },
    { id: 'next-untranslated', label: 'Next untranslated segment',
      run: () => void useEditorStore.getState().nextUntranslated() },
    { id: 'next-bookmark', label: 'Next bookmark', aliases: ['flag', 'marked'],
      run: () => void useEditorStore.getState().nextBookmark() },
  ];
  // Project-wide operations and the batch tools.
  const projectCommands: { id: string; label: string; aliases?: string[]; run: () => void }[] = [
    { id: 'statistics', label: 'Project statistics', aliases: ['word count', 'progress', 'report'],
      run: () => useUIStore.getState().openStatisticsModal() },
    { id: 'checkpoint', label: 'Create checkpoint…', aliases: ['commit', 'snapshot', 'save version'],
      run: () => useUIStore.getState().openCheckpointModal() },
    { id: 'new-tm', label: 'New translation memory…', aliases: ['create tm'],
      run: () => useUIStore.getState().openNewTmModal() },
    { id: 'new-glossary', label: 'New glossary…', aliases: ['create termbase'],
      run: () => useUIStore.getState().openNewGlossaryModal() },
    { id: 'close-project', label: 'Close project', aliases: ['leave', 'home', 'switch project'],
      run: () => void useProjectStore.getState().closeProject() },
  ];
  const toolCommands: { id: string; label: string; aliases?: string[]; run: () => void }[] = [
    { id: 'search-segments', label: 'Search segments…', aliases: ['find', 'filter'],
      run: () => useUIStore.getState().openSearchSegmentModal() },
    { id: 'find-replace', label: 'Find and replace…', aliases: ['substitute'],
      run: () => useUIStore.getState().openFindReplaceModal() },
    { id: 'concordance', label: 'Concordance search', aliases: ['tm search', 'lookup'],
      run: () => useUIStore.getState().openConcordanceSearch() },
    { id: 'pretranslate', label: 'Pre-translate project…', aliases: ['batch', 'tm leverage'],
      run: () => useUIStore.getState().openPretranslateModal() },
    { id: 'batch-qa', label: 'Run batch QA…', aliases: ['quality', 'check', 'verify'],
      run: () => useUIStore.getState().openBatchQaModal() },
    { id: 'propagation', label: 'Propagate repetitions…', aliases: ['duplicates', 'identical'],
      run: () => useUIStore.getState().openPropagationModal() },
  ];
  const viewCommands: { id: string; label: string; aliases?: string[]; run: () => void }[] = [
    { id: 'toggle-sidebar', label: 'Toggle sidebar', aliases: ['files', 'left panel'],
      run: () => useUIStore.getState().toggleLeftPanel() },
    { id: 'toggle-right-panel', label: 'Toggle right panel', aliases: ['matches', 'assistance'],
      run: () => useUIStore.getState().toggleRightPanel() },
    { id: 'split-orientation', label: 'Toggle split view orientation',
      aliases: ['horizontal', 'vertical', 'layout'],
      run: () => useUIStore.getState().toggleSplitViewOrientation() },
  ];
  const nativeWindowActions = windowCommands.actions([
    { id: 'detach-workspace', panelId: 'housecat.workspace', label: 'Move editor to a new window' },
    { id: 'detach-tm', panelId: editorToolPanelId('tm'), label: 'Move TM matches to a new window' },
  ]);
  /** A project-scoped action that reads its authority again at invocation. */
  const projectScoped = (
    group: string,
    entries: { id: string; label: string; aliases?: string[]; run: () => void }[],
    extraReason?: string,
  ): ActionPresentation[] => entries.map(({ id, label, aliases, run }) => ({
    id, label, group, ...(aliases ? { aliases } : {}),
    ...availability(needsProject ?? extraReason),
    onInvoke: () => { if (useProjectStore.getState().currentProject) run(); },
  }));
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
    { id: 'undo-propagation', label: propagationUndo?.label ?? 'Undo propagation',
      aliases: ['undo last propagation', 'restore repetitions', 'retry undo'], group: 'Editor',
      ...availability(needsProject ?? (propagationUndo ? undefined : 'No propagation is available to undo in this editor')),
      onInvoke: async () => {
        if (!propagationUndo) return;
        const attempt = await invokePropagationUndo(propagationUndo);
        if (attempt.kind === 'stale') return;
        const options = { dedupeKey: 'persistent-propagation-undo' };
        if (attempt.kind === 'applied') toast.success(attempt.message, options);
        else if (attempt.kind === 'rejected' || attempt.kind === 'not_applied') toast.error(attempt.message, options);
        else toast.warning(attempt.message, options);
      } },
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
    ...projectScoped('Navigate', navigationCommands),
    ...projectScoped('Editor', segmentCommands, needsSegment),
    ...projectScoped('Project', projectCommands),
    ...projectScoped('Tools', toolCommands),
    ...projectScoped('View', viewCommands),
    ...nativeWindowActions.map(action => ({
      ...action,
      aliases: ['detach', 'separate', 'window'],
      ...availability(needsProject ?? action.disabledReason),
      onInvoke: async () => {
        if (!useProjectStore.getState().currentProject) return;
        try { await action.onInvoke(); } catch (error) { reportActionError(error); }
      },
    })),
    { id: 'shortcuts', label: 'Keyboard shortcuts', aliases: ['help', 'keys'], group: 'Help', onInvoke: ui.openKeyboardShortcutsModal },
    { id: 'account', label: 'Account settings', group: 'Account', onInvoke: ui.openSettingsModal },
    { id: 'logout', label: 'Log out', group: 'Account', onInvoke: runLogout },
  ];
  // Menu, palette and sidebar invokers may discard the returned promise.
  return actions.map(action => ({ ...action, onInvoke: async () => {
    try { await action.onInvoke(); } catch (error) { reportActionError(error); }
  } }));
}

const items = (...ids: string[]) => ids.map(id => ({ id, actionId: id }));
export const housecatMenus: readonly MenuDefinition[] = [
  { id: 'file', label: 'File', items: items('new', 'import', 'export', 'new-tm', 'new-glossary',
      'statistics', 'checkpoint', 'close-project') },
  { id: 'navigate', label: 'Navigate', items: items(...views.map(([id]) => id),
      'jump-to-segment', 'next-untranslated', 'next-bookmark') },
  { id: 'editor', label: 'Editor', items: items('copy-source', 'confirm', 'previous-segment', 'next-segment',
      'segment-save', 'segment-insert-tags', 'segment-bookmark', 'segment-lock', 'segment-glossary-term', 'undo-propagation') },
  { id: 'tools', label: 'Tools', items: items('search-segments', 'find-replace', 'concordance',
      'pretranslate', 'batch-qa', 'propagation') },
  { id: 'view', label: 'View', items: items('toggle-sidebar', 'toggle-right-panel', 'split-orientation') },
  { id: 'window', label: 'Window', items: items('detach-workspace', 'detach-tm', 'window.return-to-main') },
  { id: 'panels', label: 'Panels', items: items('panel-tm', 'panel-qa', 'panel-glossary', 'panel-mt', 'panel-notes', 'panel-chat') },
  { id: 'application', label: 'Application', items: items('settings') },
  { id: 'account', label: 'Account', items: items('account', 'logout') },
  { id: 'help', label: 'Help', items: items('shortcuts') },
];
