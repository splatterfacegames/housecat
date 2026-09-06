/**
 * Keyboard Shortcuts Hook
 * 
 * Global keyboard shortcuts for the application.
 */

import { useEffect, useCallback } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { useUIStore } from '../stores/uiStore';
import { useTmStore } from '../stores/tmStore';
import { useMtStore } from '../stores/mtStore';
import { useProjectStore } from '../stores/projectStore';
import { runEditorIntent, type EditorCommandContext } from '../lib/editorCommands';
import type { EditorIntent } from '../lib/editorSession';
import { canEditEditor, canSaveEditor } from '../lib/editorAuthority';
import { toast } from '../components/ui/Toast';

function runCommand(intent: EditorIntent, expected?: EditorCommandContext, saveAfter = false) {
  void (async () => {
    if (saveAfter && !canSaveEditor()) throw new Error('Use the editor window for commands that also save the draft.');
    await runEditorIntent(intent, expected);
    if (saveAfter && !await useEditorStore.getState().saveSegment()) throw new Error(useEditorStore.getState().error ?? 'The draft could not be saved.');
  })().catch(error => toast.error(error instanceof Error ? error.message : 'Editor command failed'));
}


function runLocal(action: () => unknown) {
  if (!canEditEditor()) { toast.error('Use the editor window for this command.'); return; }
  try {
    const result = action();
    if (result instanceof Promise) void result.catch(error => toast.error(error instanceof Error ? error.message : 'Editor command failed'));
  } catch (error) { toast.error(error instanceof Error ? error.message : 'Editor command failed'); }
}


export function useKeyboardShortcuts() {
  const {
    nextUntranslated,
    nextTranslated,
    previousUntranslated,
    nextWithNote,
    previousWithNote,
    nextUniqueSegment,
    saveSegment,
    undo,
    redo,
    canUndo,
    canRedo,
    currentSegment,
    lockSegment,
    setEditingTarget,
    cycleCase,
    insertAllMissingTags,
    historyBack,
    historyForward,
    canHistoryBack,
    canHistoryForward,
    toggleBookmark,
    nextBookmark,
    previousBookmark,
  } = useEditorStore();
  
  const {
    openSettingsModal,
    openNewProjectModal,
    openImportFileModal,
    openCheckpointModal,
    openPropagationModal,
    openJumpToSegmentModal,
    openSearchSegmentModal,
    openBatchQaModal,
    openStatisticsModal,
    openPretranslateModal,
    openFindReplaceModal,
    openKeyboardShortcutsModal,
    setActiveRightPanel,
    openConcordanceSearch,
    openAddGlossaryTermModal,
  } = useUIStore();
  
  const { currentMatches, matchesContext, goToMatchSource } = useTmStore();
  const { currentResult: mtResult, resultContext } = useMtStore();
  const { selectSegmentById } = useEditorStore();
  const { saveProjectFiles } = useProjectStore();

  const handleKeyDown = useCallback((e: KeyboardEvent) => {
    // Let the focused control own handled keys, and never interpret IME
    // composition keystrokes as application shortcuts.
    if (e.defaultPrevented || e.isComposing || e.keyCode === 229) return;

    const isMod = e.ctrlKey || e.metaKey;
    
    const target = e.target as HTMLElement;
    // A modal owns keystrokes from its controls; do not mutate the editor behind it.
    if (target.closest?.('[role="dialog"], [aria-modal="true"]')) return;
    // Ignore shortcuts when typing in input fields (except for specific ones)
    const isInput = target.tagName === 'INPUT' || target.tagName === 'TEXTAREA';

    if (isMod && e.key === 'Enter') {
      e.preventDefault();
      runCommand({ type: 'confirm' });
      return;
    }

    // Global shortcuts (work even in input fields)
    if (isMod && e.key === 's') {
      e.preventDefault();
      runLocal(async () => {
        if (!await saveSegment()) throw new Error(useEditorStore.getState().error ?? 'The draft could not be saved.');
        await saveProjectFiles();
        if (useProjectStore.getState().error) throw new Error(useProjectStore.getState().error!);
      });
      return;
    }

    // Ctrl/Cmd + Shift + C: Copy source
    if (isMod && e.shiftKey && e.key === 'C') {
      e.preventDefault();
      runCommand({ type: 'copy-source' });
      return;
    }

    // Ctrl/Cmd + 1-9: Insert TM match
    if (isMod && e.key >= '1' && e.key <= '9') {
      e.preventDefault();
      const matchIndex = parseInt(e.key) - 1;
      if (currentMatches[matchIndex]) {
        if (matchesContext) runCommand({ type: 'insert-text', text: currentMatches[matchIndex].tu.target }, matchesContext);
        else toast.error('Refresh the translation memory matches for this segment.');
      }
      return;
    }

    // Ctrl/Cmd + M: Insert MT suggestion
    if (isMod && !e.shiftKey && e.key === 'm') {
      e.preventDefault();
      if (mtResult) {
        if (resultContext) runCommand({ type: 'insert-text', text: mtResult.translated_text }, resultContext);
        else toast.error('Request a new translation for this segment.');
      }
      return;
    }

    // Shortcuts that work in input fields
    if (isInput) {
      // Ctrl/Cmd + Arrow keys for navigation
      if (isMod && e.key === 'ArrowDown') {
        e.preventDefault();
        if (e.shiftKey) {
          runLocal(nextUntranslated);
        } else {
          runCommand({ type: 'navigate', direction: 'next' });
        }
        return;
      }

      if (isMod && e.key === 'ArrowUp') {
        e.preventDefault();
        runCommand({ type: 'navigate', direction: 'previous' });
        return;
      }

      // Ctrl/Cmd + Shift + R: Replace with source (copy + save)
      if (isMod && e.shiftKey && e.key === 'R') {
        e.preventDefault();
        runCommand({ type: 'copy-source' }, undefined, true);
        return;
      }

      // Ctrl/Cmd + U: Next untranslated (alternative shortcut)
      if (isMod && !e.shiftKey && e.key === 'u') {
        e.preventDefault();
        runLocal(nextUntranslated);
        return;
      }

      // Ctrl/Cmd + Shift + U: Next translated segment
      if (isMod && e.shiftKey && e.key === 'U') {
        e.preventDefault();
        runLocal(nextTranslated);
        return;
      }

      // Ctrl/Cmd + Alt + Up: Previous untranslated
      if (isMod && e.altKey && e.key === 'ArrowUp') {
        e.preventDefault();
        runLocal(previousUntranslated);
        return;
      }

      // Ctrl/Cmd + Z: Undo (segment-level)
      if (isMod && !e.shiftKey && e.key === 'z') {
        if (canUndo()) {
          e.preventDefault();
          runLocal(undo);
        }
        return;
      }

      // Ctrl/Cmd + Y or Ctrl/Cmd + Shift + Z: Redo (segment-level)
      if ((isMod && e.key === 'y') || (isMod && e.shiftKey && e.key === 'Z')) {
        if (canRedo()) {
          e.preventDefault();
          runLocal(redo);
        }
        return;
      }

      // Ctrl/Cmd + Delete: Clear target
      if (isMod && e.key === 'Delete') {
        e.preventDefault();
        runLocal(() => setEditingTarget(''));
        return;
      }

      // Ctrl/Cmd + Shift + X: Remove translation (clear + save)
      if (isMod && e.shiftKey && e.key === 'X') {
        e.preventDefault();
        runLocal(() => setEditingTarget(''));
        runLocal(saveSegment);
        return;
      }

      // Shift + F3: Cycle case (lower -> UPPER -> Title -> Sentence)
      if (e.shiftKey && e.key === 'F3') {
        e.preventDefault();
        runLocal(cycleCase);
        return;
      }

      // Ctrl/Cmd + Shift + T: Insert all missing tags
      if (isMod && e.shiftKey && e.key === 'T') {
        e.preventDefault();
        runLocal(insertAllMissingTags);
        return;
      }

      // Ctrl/Cmd + R: Replace with first TM match (insert + save)
      if (isMod && !e.shiftKey && e.key === 'r') {
        e.preventDefault();
        if (currentMatches[0]) {
          if (matchesContext) runCommand({ type: 'insert-text', text: currentMatches[0].tu.target }, matchesContext, true);
          else toast.error('Refresh the translation memory matches for this segment.');
        }
        return;
      }

      // Ctrl/Cmd + Shift + M: Go to source of selected TM match
      if (isMod && e.shiftKey && e.key === 'M') {
        e.preventDefault();
        const segmentId = goToMatchSource();
        if (segmentId) {
          runLocal(() => selectSegmentById(segmentId));
        }
        // If no segment ID, the match is from external TM - no navigation possible
        return;
      }

      return;
    }

    // Shortcuts that only work outside input fields
    
    // Ctrl/Cmd + N: New project
    if (isMod && e.key === 'n') {
      e.preventDefault();
      openNewProjectModal();
      return;
    }

    // Ctrl/Cmd + I: Import file
    if (isMod && e.key === 'i') {
      e.preventDefault();
      openImportFileModal();
      return;
    }

    // Ctrl/Cmd + U: Next untranslated
    if (isMod && !e.shiftKey && e.key === 'u') {
      e.preventDefault();
      runLocal(nextUntranslated);
      return;
    }

    // Ctrl/Cmd + Shift + U: Next translated
    if (isMod && e.shiftKey && e.key === 'U') {
      e.preventDefault();
      runLocal(nextTranslated);
      return;
    }

    // Ctrl/Cmd + ,: Settings
    if (isMod && e.key === ',') {
      e.preventDefault();
      openSettingsModal();
      return;
    }

    // Ctrl/Cmd + Shift + S: Create checkpoint
    if (isMod && e.shiftKey && e.key === 'S') {
      e.preventDefault();
      openCheckpointModal();
      return;
    }

    // Ctrl/Cmd + Shift + P: Propagate translation
    if (isMod && e.shiftKey && e.key === 'P') {
      e.preventDefault();
      openPropagationModal();
      return;
    }

    // Ctrl/Cmd + Shift + V: Batch QA check (Check Issues)
    if (isMod && e.shiftKey && e.key === 'V') {
      e.preventDefault();
      openBatchQaModal();
      return;
    }

    // Ctrl/Cmd + Alt + S: Project statistics
    if (isMod && e.altKey && e.key === 's') {
      e.preventDefault();
      openStatisticsModal();
      return;
    }

    // Ctrl/Cmd + Alt + T: Pre-translate project
    if (isMod && e.altKey && e.key === 't') {
      e.preventDefault();
      openPretranslateModal();
      return;
    }

    // Ctrl/Cmd + J: Jump to segment
    if (isMod && e.key === 'j') {
      e.preventDefault();
      openJumpToSegmentModal();
      return;
    }

    // Ctrl/Cmd + F: Search segments
    if (isMod && e.key === 'f') {
      e.preventDefault();
      openSearchSegmentModal();
      return;
    }

    // Ctrl/Cmd + H: Find and replace
    if (isMod && e.key === 'h') {
      e.preventDefault();
      openFindReplaceModal();
      return;
    }

    // Ctrl/Cmd + L: Toggle segment lock
    if (isMod && e.key === 'l') {
      e.preventDefault();
      if (currentSegment) {
        runLocal(() => lockSegment(!currentSegment.locked));
      }
      return;
    }

    // Ctrl/Cmd + Alt + E: Focus editor
    if (isMod && e.altKey && e.key === 'e') {
      e.preventDefault();
      const editor = document.querySelector('textarea');
      editor?.focus();
      return;
    }

    // Ctrl/Cmd + Alt + N: Next segment with note
    if (isMod && e.altKey && e.key === 'n') {
      e.preventDefault();
      runLocal(nextWithNote);
      return;
    }

    // Ctrl/Cmd + Alt + P: Previous segment with note
    if (isMod && e.altKey && e.key === 'p') {
      e.preventDefault();
      runLocal(previousWithNote);
      return;
    }

    // Ctrl/Cmd + Shift + K: Next unique segment
    if (isMod && e.shiftKey && e.key === 'K') {
      e.preventDefault();
      runLocal(nextUniqueSegment);
      return;
    }

    // Ctrl/Cmd + Shift + P: History back (previous visited segment)
    if (isMod && e.shiftKey && e.key === 'P') {
      e.preventDefault();
      if (canHistoryBack()) {
        runLocal(historyBack);
      }
      return;
    }

    // Ctrl/Cmd + Shift + N: History forward (next visited segment)
    if (isMod && e.shiftKey && e.key === 'N') {
      e.preventDefault();
      if (canHistoryForward()) {
        runLocal(historyForward);
      }
      return;
    }

    // Ctrl/Cmd + Shift + G: Add glossary term
    if (isMod && e.shiftKey && e.key === 'G') {
      e.preventDefault();
      openAddGlossaryTermModal();
      return;
    }

    // Ctrl/Cmd + B: Toggle bookmark on current segment
    if (isMod && !e.shiftKey && e.key === 'b') {
      e.preventDefault();
      runLocal(toggleBookmark);
      return;
    }

    // Alt + B: Next bookmark
    if (e.altKey && !e.shiftKey && e.key === 'b') {
      e.preventDefault();
      runLocal(nextBookmark);
      return;
    }

    // Shift + Alt + B: Previous bookmark
    if (e.altKey && e.shiftKey && e.key === 'B') {
      e.preventDefault();
      runLocal(previousBookmark);
      return;
    }

    // Ctrl/Cmd + Shift + B: Reveal the current shared tool tab
    if (isMod && e.shiftKey && e.key === 'B') {
      e.preventDefault();
      setActiveRightPanel(useUIStore.getState().activeRightPanel);
      return;
    }

    // F1: TM panel
    if (e.key === 'F1') {
      e.preventDefault();
      setActiveRightPanel('tm');
      return;
    }

    // F2: QA panel
    if (e.key === 'F2') {
      e.preventDefault();
      setActiveRightPanel('qa');
      return;
    }

    // F3: Find next (repeat last search) or Glossary panel if no search
    if (e.key === 'F3' && !isMod) {
      e.preventDefault();
      // If there's a last search, open search dialog to continue searching
      // Otherwise, open glossary panel
      const lastSearch = useUIStore.getState().lastSearch;
      if (lastSearch && lastSearch.query) {
        openSearchSegmentModal();
      } else {
        setActiveRightPanel('glossary');
      }
      return;
    }

    // Ctrl/Cmd + F3: Open concordance search
    if (isMod && e.key === 'F3') {
      e.preventDefault();
      openConcordanceSearch();
      return;
    }

    // F4: MT panel
    if (e.key === 'F4') {
      e.preventDefault();
      setActiveRightPanel('mt');
      return;
    }

    // F5: Notes panel
    if (e.key === 'F5') {
      e.preventDefault();
      setActiveRightPanel('notes');
      return;
    }

    // F6: MT panel (alternative)
    if (e.key === 'F6') {
      e.preventDefault();
      setActiveRightPanel('mt');
      return;
    }

    // F7: Activate the shared QA tab
    if (e.key === 'F7') {
      e.preventDefault();
      setActiveRightPanel('qa');
      return;
    }

    // ?: Show keyboard shortcuts
    if (e.key === '?' && e.shiftKey) {
      e.preventDefault();
      openKeyboardShortcutsModal();
      return;
    }

    // Arrow keys for navigation (when not in input)
    if (e.key === 'ArrowDown') {
      runCommand({ type: 'navigate', direction: 'next' });
      return;
    }

    if (e.key === 'ArrowUp') {
      runCommand({ type: 'navigate', direction: 'previous' });
      return;
    }

    // Enter: Focus editor
    if (e.key === 'Enter') {
      const editor = document.querySelector('textarea');
      editor?.focus();
      return;
    }

    // Tab: Toggle focus between source panel and target editor
    if (e.key === 'Tab') {
      e.preventDefault();
      const editor = document.querySelector('textarea') as HTMLTextAreaElement | null;
      const sourceText = document.querySelector('[data-source-text]') as HTMLElement | null;
      
      if (document.activeElement === editor && sourceText) {
        // Focus source (select source text)
        const selection = window.getSelection();
        const range = document.createRange();
        range.selectNodeContents(sourceText);
        selection?.removeAllRanges();
        selection?.addRange(range);
        sourceText.focus();
      } else if (editor) {
        // Focus target editor
        editor.focus();
      }
      return;
    }
  }, [
    nextUntranslated,
    nextTranslated,
    previousUntranslated,
    nextWithNote,
    previousWithNote,
    nextUniqueSegment,
    saveSegment,
    undo,
    redo,
    canUndo,
    canRedo,
    currentSegment,
    lockSegment,
    setEditingTarget,
    cycleCase,
    insertAllMissingTags,
    currentMatches,
    matchesContext,
    resultContext,
    openSettingsModal,
    openNewProjectModal,
    openImportFileModal,
    openCheckpointModal,
    openPropagationModal,
    openJumpToSegmentModal,
    openSearchSegmentModal,
    openBatchQaModal,
    openStatisticsModal,
    openPretranslateModal,
    openFindReplaceModal,
    openKeyboardShortcutsModal,
    setActiveRightPanel,
    openConcordanceSearch,
    openAddGlossaryTermModal,
    historyBack,
    historyForward,
    canHistoryBack,
    canHistoryForward,
    toggleBookmark,
    nextBookmark,
    previousBookmark,
    mtResult,
    goToMatchSource,
    selectSegmentById,
    saveProjectFiles,
  ]);

  useEffect(() => {
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [handleKeyDown]);
}

// Export keyboard shortcut reference for help dialog
export const KEYBOARD_SHORTCUTS = [
  { keys: 'Ctrl/Cmd + Enter', action: 'Confirm segment and move to next' },
  { keys: 'Ctrl/Cmd + S', action: 'Save segment and write files to disk' },
  { keys: 'Ctrl/Cmd + Shift + C', action: 'Copy source to target' },
  { keys: 'Ctrl/Cmd + Shift + R', action: 'Replace with source (copy + save)' },
  { keys: 'Ctrl/Cmd + ↓', action: 'Next segment' },
  { keys: 'Ctrl/Cmd + ↑', action: 'Previous segment' },
  { keys: 'Ctrl/Cmd + Shift + ↓', action: 'Next untranslated segment' },
  { keys: 'Ctrl/Cmd + U', action: 'Next untranslated segment (alternative)' },
  { keys: 'Ctrl/Cmd + Shift + U', action: 'Next translated segment' },
  { keys: 'Ctrl/Cmd + Alt + ↑', action: 'Previous untranslated segment' },
  { keys: 'Ctrl/Cmd + 1-9', action: 'Insert TM match' },
  { keys: 'Ctrl/Cmd + R', action: 'Replace with first TM match' },
  { keys: 'Ctrl/Cmd + N', action: 'New project' },
  { keys: 'Ctrl/Cmd + I', action: 'Import file' },
  { keys: 'Ctrl/Cmd + ,', action: 'Open settings' },
  { keys: 'Ctrl/Cmd + B', action: 'Toggle bookmark on current segment' },
  { keys: 'Alt + B', action: 'Next bookmark' },
  { keys: 'Shift + Alt + B', action: 'Previous bookmark' },
  { keys: 'Ctrl/Cmd + Shift + B', action: 'Show current tool panel' },
  { keys: 'F1', action: 'TM panel' },
  { keys: 'F2', action: 'QA panel' },
  { keys: 'F3', action: 'Find next (or Glossary panel if no search)' },
  { keys: 'Ctrl/Cmd + F3', action: 'Open concordance search' },
  { keys: 'F4', action: 'MT panel' },
  { keys: 'F5', action: 'Notes panel' },
  { keys: 'F6', action: 'MT panel (alternative)' },
  { keys: 'F7', action: 'QA panel' },
  { keys: 'Ctrl/Cmd + Shift + P', action: 'Propagate translation' },
  { keys: 'Ctrl/Cmd + J', action: 'Jump to segment by number' },
  { keys: 'Ctrl/Cmd + F', action: 'Search segments (with regex support)' },
  { keys: 'F8', action: 'Insert next missing tag' },
  { keys: 'Shift + F8', action: 'Insert all missing tags' },
  { keys: 'Ctrl/Cmd + T', action: 'Insert next missing tag (alternative)' },
  { keys: 'Ctrl/Cmd + Shift + T', action: 'Insert all missing tags' },
  { keys: 'Ctrl/Cmd + Z', action: 'Undo (segment-level)' },
  { keys: 'Ctrl/Cmd + Y', action: 'Redo (segment-level)' },
  { keys: 'Ctrl/Cmd + Shift + Z', action: 'Redo (alternative)' },
  { keys: 'Ctrl/Cmd + Delete', action: 'Clear target' },
  { keys: 'Ctrl/Cmd + Shift + X', action: 'Remove translation (clear + save)' },
  { keys: 'Shift + F3', action: 'Cycle case (lower/UPPER/Title/Sentence)' },
  { keys: 'Ctrl/Cmd + L', action: 'Toggle segment lock' },
  { keys: 'Ctrl/Cmd + Shift + V', action: 'Check issues (batch QA)' },
  { keys: 'Ctrl/Cmd + Alt + S', action: 'Project statistics' },
  { keys: 'Ctrl/Cmd + Alt + T', action: 'Pre-translate project' },
  { keys: 'Ctrl/Cmd + H', action: 'Find and replace' },
  { keys: 'Ctrl/Cmd + Alt + E', action: 'Focus editor' },
  { keys: 'Ctrl/Cmd + Alt + N', action: 'Next segment with note' },
  { keys: 'Ctrl/Cmd + Alt + P', action: 'Previous segment with note' },
  { keys: 'Ctrl/Cmd + Shift + K', action: 'Next unique segment' },
  { keys: 'Ctrl/Cmd + Shift + G', action: 'Add glossary term' },
  { keys: 'Ctrl/Cmd + Shift + I', action: 'Insert source at cursor' },
  { keys: 'Ctrl/Cmd + I', action: 'Insert TM match at cursor' },
  { keys: 'Ctrl/Cmd + Shift + A', action: 'Select source text' },
  { keys: 'Ctrl/Cmd + Shift + P', action: 'History back (previous visited)' },
  { keys: 'Ctrl/Cmd + Shift + N', action: 'History forward (next visited)' },
  { keys: 'Ctrl/Cmd + M', action: 'Insert MT suggestion' },
  { keys: 'Ctrl/Cmd + Shift + M', action: 'Go to source of selected TM match' },
  { keys: 'Tab', action: 'Toggle focus between source and target' },
  { keys: '?', action: 'Show keyboard shortcuts' },
];
