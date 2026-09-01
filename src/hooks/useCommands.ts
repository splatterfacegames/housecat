/**
 * Command registry for the command palette.
 *
 * Every entry is an action a user can already perform through a menu, panel or
 * keyboard shortcut; the palette is a single searchable surface over them.
 * Commands whose context is missing (no project open, no segment selected) are
 * left out of the registry rather than shown as dead entries.
 */

import { useMemo } from 'react';
import { useUIStore } from '../stores/uiStore';
import { useProjectStore } from '../stores/projectStore';
import { useEditorStore } from '../stores/editorStore';
import { useSettingsStore } from '../stores/settingsStore';

export type CommandGroup =
  | 'Navigation'
  | 'Project'
  | 'Translation'
  | 'Tools'
  | 'View'
  | 'Help';

/** Order groups appear in when the query is empty. */
export const COMMAND_GROUP_ORDER: CommandGroup[] = [
  'Navigation',
  'Project',
  'Translation',
  'Tools',
  'View',
  'Help',
];

export interface Command {
  /** Stable id, used for recent-command tracking. */
  id: string;
  title: string;
  group: CommandGroup;
  /** Extra search terms (synonyms, related jargon). */
  keywords?: string[];
  /** Display-only shortcut hint, e.g. "Ctrl+S". */
  shortcut?: string;
  run: () => void | Promise<void>;
}

/**
 * Build the command list for the current application state.
 */
export function useCommands(): Command[] {
  const ui = useUIStore();
  const { currentProject, currentFile, closeProject } = useProjectStore();
  const editor = useEditorStore();
  const persistTheme = useSettingsStore((s) => s.setTheme);
  const theme = ui.theme;

  const hasProject = currentProject !== null;
  const hasSegment = editor.currentSegment !== null;

  return useMemo(() => {
    const commands: Command[] = [];
    const add = (command: Command) => commands.push(command);

    // ---- Navigation -----------------------------------------------------
    if (hasProject) {
      add({
        id: 'view.editor',
        title: 'Go to Editor',
        group: 'Navigation',
        keywords: ['translate', 'grid', 'segments'],
        run: () => ui.setCurrentView('editor'),
      });
      add({
        id: 'view.tm',
        title: 'Go to Translation Memory',
        group: 'Navigation',
        keywords: ['tm', 'memory', 'corpus'],
        run: () => ui.setCurrentView('tm'),
      });
      add({
        id: 'view.glossary',
        title: 'Go to Glossary',
        group: 'Navigation',
        keywords: ['terminology', 'terms', 'termbase'],
        run: () => ui.setCurrentView('glossary'),
      });
      add({
        id: 'view.characters',
        title: 'Go to Characters',
        group: 'Navigation',
        keywords: ['character', 'cards', 'sillytavern', 'voice', 'speakers', 'rework'],
        run: () => ui.setCurrentView('characters'),
      });
      add({
        id: 'view.git',
        title: 'Go to Version Control',
        group: 'Navigation',
        keywords: ['git', 'commit', 'changes', 'history'],
        run: () => ui.setCurrentView('git'),
      });
      add({
        id: 'view.project-settings',
        title: 'Go to Project Settings',
        group: 'Navigation',
        keywords: ['configuration', 'languages'],
        run: () => ui.setCurrentView('project-settings'),
      });
      add({
        id: 'nav.jump-to-segment',
        title: 'Jump to Segment…',
        group: 'Navigation',
        shortcut: 'Ctrl+J',
        keywords: ['goto', 'line', 'number'],
        run: ui.openJumpToSegmentModal,
      });
      add({
        id: 'nav.next-untranslated',
        title: 'Next Untranslated Segment',
        group: 'Navigation',
        shortcut: 'Ctrl+↓',
        run: () => void editor.nextUntranslated(),
      });
      add({
        id: 'nav.next-segment',
        title: 'Next Segment',
        group: 'Navigation',
        run: () => void editor.nextSegment(),
      });
      add({
        id: 'nav.previous-segment',
        title: 'Previous Segment',
        group: 'Navigation',
        run: () => void editor.previousSegment(),
      });
      add({
        id: 'nav.next-bookmark',
        title: 'Next Bookmark',
        group: 'Navigation',
        keywords: ['flag', 'marked'],
        run: () => void editor.nextBookmark(),
      });
    }

    // ---- Project --------------------------------------------------------
    add({
      id: 'project.new',
      title: 'New Project…',
      group: 'Project',
      shortcut: 'Ctrl+N',
      keywords: ['create'],
      run: ui.openNewProjectModal,
    });
    if (hasProject) {
      add({
        id: 'project.import-file',
        title: 'Import File…',
        group: 'Project',
        shortcut: 'Ctrl+I',
        keywords: ['add', 'open', 'xliff', 'lua', 'xlsx'],
        run: ui.openImportFileModal,
      });
      if (currentFile) {
        add({
          id: 'project.export-file',
          title: `Export "${currentFile.filename}"…`,
          group: 'Project',
          keywords: ['save as', 'write', 'deliver'],
          run: () => ui.openExportFileModal(currentFile.id, currentFile.filename),
        });
      }
      add({
        id: 'project.statistics',
        title: 'Project Statistics',
        group: 'Project',
        keywords: ['word count', 'progress', 'report'],
        run: ui.openStatisticsModal,
      });
      add({
        id: 'project.checkpoint',
        title: 'Create Checkpoint…',
        group: 'Project',
        shortcut: 'Ctrl+Shift+S',
        keywords: ['commit', 'snapshot', 'save version'],
        run: ui.openCheckpointModal,
      });
      add({
        id: 'project.close',
        title: 'Close Project (back to all projects)',
        group: 'Project',
        keywords: ['leave', 'projects list', 'home', 'switch project'],
        run: closeProject,
      });
      add({
        id: 'project.new-tm',
        title: 'New Translation Memory…',
        group: 'Project',
        keywords: ['create tm'],
        run: ui.openNewTmModal,
      });
      add({
        id: 'project.new-glossary',
        title: 'New Glossary…',
        group: 'Project',
        keywords: ['create termbase'],
        run: ui.openNewGlossaryModal,
      });
    }

    // ---- Translation ----------------------------------------------------
    if (hasSegment) {
      add({
        id: 'segment.save',
        title: 'Save Segment',
        group: 'Translation',
        shortcut: 'Ctrl+S',
        run: () => void editor.saveSegment(),
      });
      add({
        id: 'segment.confirm',
        title: 'Confirm Segment and Move On',
        group: 'Translation',
        shortcut: 'Ctrl+Enter',
        keywords: ['approve', 'translated'],
        run: () => void editor.confirmSegment(),
      });
      add({
        id: 'segment.copy-source',
        title: 'Copy Source to Target',
        group: 'Translation',
        shortcut: 'Ctrl+Shift+C',
        run: editor.copySourceToTarget,
      });
      add({
        id: 'segment.insert-tags',
        title: 'Insert All Missing Tags',
        group: 'Translation',
        keywords: ['placeholders', 'markup'],
        run: editor.insertAllMissingTags,
      });
      add({
        id: 'segment.toggle-bookmark',
        title: 'Toggle Bookmark on Segment',
        group: 'Translation',
        shortcut: 'Ctrl+B',
        run: () => editor.toggleBookmark(),
      });
      add({
        id: 'segment.lock',
        title: editor.currentSegment?.locked ? 'Unlock Segment' : 'Lock Segment',
        group: 'Translation',
        run: () => void editor.lockSegment(!editor.currentSegment?.locked),
      });
      add({
        id: 'segment.add-glossary-term',
        title: 'Add Glossary Term…',
        group: 'Translation',
        keywords: ['terminology', 'new term'],
        run: ui.openAddGlossaryTermModal,
      });
    }

    // ---- Tools ----------------------------------------------------------
    if (hasProject) {
      add({
        id: 'tools.search-segments',
        title: 'Search Segments…',
        group: 'Tools',
        shortcut: 'Ctrl+F',
        keywords: ['find', 'filter'],
        run: ui.openSearchSegmentModal,
      });
      add({
        id: 'tools.find-replace',
        title: 'Find and Replace…',
        group: 'Tools',
        shortcut: 'Ctrl+H',
        run: ui.openFindReplaceModal,
      });
      add({
        id: 'tools.concordance',
        title: 'Concordance Search',
        group: 'Tools',
        keywords: ['tm search', 'lookup'],
        run: ui.openConcordanceSearch,
      });
      add({
        id: 'tools.pretranslate',
        title: 'Pre-translate Project…',
        group: 'Tools',
        shortcut: 'Ctrl+Alt+T',
        keywords: ['batch', 'tm leverage', 'machine translation'],
        run: ui.openPretranslateModal,
      });
      add({
        id: 'tools.batch-qa',
        title: 'Run Batch QA…',
        group: 'Tools',
        shortcut: 'Ctrl+Shift+V',
        keywords: ['quality', 'check', 'verify'],
        run: ui.openBatchQaModal,
      });
      add({
        id: 'tools.propagation',
        title: 'Propagate Repetitions…',
        group: 'Tools',
        keywords: ['duplicates', 'identical'],
        run: ui.openPropagationModal,
      });
    }

    // ---- View -----------------------------------------------------------
    if (hasProject) {
      add({
        id: 'view.toggle-left-panel',
        title: 'Toggle Sidebar',
        group: 'View',
        shortcut: 'Ctrl+\\',
        keywords: ['files', 'left panel'],
        run: ui.toggleLeftPanel,
      });
      add({
        id: 'view.toggle-right-panel',
        title: 'Toggle Right Panel',
        group: 'View',
        keywords: ['matches', 'assistance'],
        run: ui.toggleRightPanel,
      });
      add({
        id: 'view.panel-tm',
        title: 'Show TM Matches Panel',
        group: 'View',
        shortcut: 'F2',
        run: () => ui.setActiveRightPanel('tm'),
      });
      add({
        id: 'view.panel-glossary',
        title: 'Show Glossary Panel',
        group: 'View',
        shortcut: 'F3',
        run: () => ui.setActiveRightPanel('glossary'),
      });
      add({
        id: 'view.panel-qa',
        title: 'Show QA Panel',
        group: 'View',
        shortcut: 'F4',
        run: () => ui.setActiveRightPanel('qa'),
      });
      add({
        id: 'view.panel-mt',
        title: 'Show Machine Translation Panel',
        group: 'View',
        shortcut: 'F5',
        keywords: ['mt', 'ollama', 'deepl'],
        run: () => ui.setActiveRightPanel('mt'),
      });
      add({
        id: 'view.panel-notes',
        title: 'Show Notes Panel',
        group: 'View',
        shortcut: 'F6',
        keywords: ['comments'],
        run: () => ui.setActiveRightPanel('notes'),
      });
      add({
        id: 'view.split-orientation',
        title: 'Toggle Split View Orientation',
        group: 'View',
        keywords: ['horizontal', 'vertical', 'layout'],
        run: ui.toggleSplitViewOrientation,
      });
    }
    add({
      id: 'view.theme',
      title: theme === 'dark' ? 'Switch to Light Theme' : 'Switch to Dark Theme',
      group: 'View',
      keywords: ['dark mode', 'light mode', 'appearance'],
      run: () => {
        const next = theme === 'dark' ? 'light' : 'dark';
        ui.setTheme(next);
        void persistTheme(next);
      },
    });

    // ---- Help -----------------------------------------------------------
    add({
      id: 'app.settings',
      title: 'Open Settings',
      group: 'Help',
      shortcut: 'Ctrl+,',
      keywords: ['preferences', 'options', 'mt providers'],
      run: ui.openSettingsModal,
    });
    add({
      id: 'app.shortcuts',
      title: 'Keyboard Shortcuts',
      group: 'Help',
      shortcut: '?',
      keywords: ['keys', 'bindings', 'help'],
      run: ui.openKeyboardShortcutsModal,
    });

    return commands;
  }, [ui, editor, currentFile, closeProject, hasProject, hasSegment, theme, persistTheme]);
}
