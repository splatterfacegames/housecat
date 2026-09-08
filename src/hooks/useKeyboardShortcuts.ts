/**
 * Keyboard Shortcuts Hook
 * 
 * Global keyboard shortcuts for the application.
 */

import { useEffect, useCallback, useRef } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { useUIStore } from '../stores/uiStore';
import { isTmMatchOwnedBy, useTmStore } from '../stores/tmStore';
import { useProjectStore } from '../stores/projectStore';
import { hasOwnedMtResultAtEvent, opaqueMtRequestIdentity, useMtStore } from '../stores/mtStore';
import { useGlossaryStore } from '../stores/glossaryStore';
import { isComposing } from '../lib/composition';

export function useKeyboardShortcuts() {
  const compositionTargetRef = useRef<EventTarget | null>(null);
  const {
    confirmSegment,
    copySourceToTarget,
    nextSegment,
    previousSegment,
    nextUntranslated,
    nextTranslated,
    previousUntranslated,
    nextWithNote,
    previousWithNote,
    nextUniqueSegment,
    saveSegment,
    insertMatch,
    undo,
    redo,
    canUndo,
    canRedo,
    currentSegment,
    lockSegment,
    setEditingTarget,
    cycleCase,
    insertAllMissingTags,
    historyForward,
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
    toggleLeftPanel,
    toggleRightPanel,
    setActiveRightPanel,
    openConcordanceSearch,
    openAddGlossaryTermModal,
    toggleCommandPalette,
  } = useUIStore();
  
  const { currentMatches, goToMatchSource } = useTmStore();
  const { selectSegmentById } = useEditorStore();

  const ownedMatchesAtEvent = useCallback(() => {
    const latestEditor = typeof useEditorStore.getState === 'function'
      ? useEditorStore.getState()
      : { currentSegment, selectionGeneration: 0, selectionToken: '' };
    const latestTm = typeof useTmStore.getState === 'function'
      ? useTmStore.getState()
      : { currentMatches, matchRequest: null };
    const activeProject = useProjectStore.getState().currentProject;
    const activeFile = useProjectStore.getState().currentFile;
    const segment = latestEditor.currentSegment;
    if (!segment || !activeProject || activeProject.id !== segment.project_id || (activeFile && (activeFile.project_id !== activeProject.id || activeFile.id !== segment.file_id)) || !isTmMatchOwnedBy(latestTm.matchRequest, {
      projectId: segment.project_id,
      fileId: segment.file_id,
      segmentId: segment.id,
      selectionGeneration: latestEditor.selectionGeneration,
      selectionToken: latestEditor.selectionToken,
      requestToken: latestTm.matchRequest?.token,
    })) return [];
    return latestTm.currentMatches;
  }, [currentMatches, currentSegment]);

  const handleKeyDown = useCallback((e: KeyboardEvent) => {
    // The native IME owns candidate selection and commit. Chromium can report
    // false on an intervening keydown, so retain ownership only for the input
    // that emitted compositionstart; focus departure and unmount clear it.
    if (isComposing(e) || compositionTargetRef.current === e.target) return;

    // Frozen native recovery has its own small keyboard surface. Its owning
    // event boundary decides which browser gestures remain available; global
    // editor and palette commands must never act on those controls.
    const eventTarget = e.target instanceof Element ? e.target : null;
    if (eventTarget?.closest('[data-native-recovery-surface], [data-native-recovery-control], [data-native-recovery]')) return;

    const isMod = e.ctrlKey || e.metaKey;
    // Read overlay state at event time. A stale listener from a replaced tree
    // must not consume keystrokes belonging to a modal or command palette.
    const latestUiState = useUIStore.getState();
    const overlayOpen = latestUiState.commandPaletteOpen ||
      latestUiState.settingsModalOpen ||
      latestUiState.newProjectModalOpen ||
      latestUiState.importFileModalOpen ||
      latestUiState.exportFileModalOpen ||
      latestUiState.newTmModalOpen ||
      latestUiState.newGlossaryModalOpen ||
      latestUiState.addGlossaryTermModalOpen ||
      latestUiState.checkpointModalOpen ||
      latestUiState.propagationModalOpen ||
      latestUiState.jumpToSegmentModalOpen ||
      latestUiState.searchSegmentModalOpen ||
      latestUiState.batchQaModalOpen ||
      latestUiState.statisticsModalOpen ||
      latestUiState.pretranslateModalOpen ||
      latestUiState.findReplaceModalOpen ||
      latestUiState.keyboardShortcutsModalOpen;
    
    // Ignore shortcuts when typing in input fields (except for specific ones)
    const target = e.target as HTMLElement | null;
    const isInput = target?.tagName === 'INPUT' || target?.tagName === 'TEXTAREA';

    // A rendered modal or completion popup owns its entire keyboard surface.
    // Window listeners run after bubbling component handlers, so this guard
    // prevents a modal action (for example Add Glossary Term) from also
    // confirming the background segment or moving focus globally.
    if ((typeof target?.closest === 'function' && target.closest('[role="dialog"]')) || document.querySelector('[role="dialog"]') || document.querySelector('[data-autocomplete-open="true"]')) {
      return;
    }

    // Command palette: works everywhere, including while typing
    if (isMod && (e.key === 'k' || e.key === 'K')) {
      e.preventDefault();
      toggleCommandPalette();
      return;
    }

    // The palette owns the keyboard while it is open
    if (latestUiState.commandPaletteOpen || (overlayOpen && !(isMod && e.key.toLowerCase() === 'k'))) return;

    // Global shortcuts (work even in input fields)
    // More specific modifier chords must win over their generic letter
    // shortcuts (Ctrl+Alt+S is Statistics, not Save; Ctrl+Alt+N is Notes,
    // not New Project).
    if (isMod && e.altKey && e.key === 's') {
      e.preventDefault();
      openStatisticsModal();
      return;
    }

    if (isMod && e.altKey && e.key === 'n') {
      e.preventDefault();
      nextWithNote();
      return;
    }

    if (isMod && !e.shiftKey && !e.altKey && e.key === 's') {
      e.preventDefault();
      saveSegment();
      return;
    }

    // Shortcuts that work in input fields
    if (isInput) {
      // Ctrl/Cmd + Enter: Confirm segment
      if (isMod && e.key === 'Enter') {
        e.preventDefault();
        confirmSegment();
        return;
      }

      // Ctrl/Cmd + Alt + Up: Previous untranslated
      if (isMod && e.altKey && e.key === 'ArrowUp') {
        e.preventDefault();
        previousUntranslated();
        return;
      }

      // Ctrl/Cmd + Arrow keys for navigation
      if (isMod && e.key === 'ArrowDown') {
        e.preventDefault();
        if (e.shiftKey) {
          nextUntranslated();
        } else {
          nextSegment();
        }
        return;
      }

      if (isMod && e.key === 'ArrowUp') {
        e.preventDefault();
        previousSegment();
        return;
      }

      // Ctrl/Cmd + Shift + C: Copy source
      if (isMod && e.shiftKey && e.key === 'C') {
        e.preventDefault();
        copySourceToTarget();
        return;
      }

      // Ctrl/Cmd + Shift + R: Replace with source (copy + save)
      if (isMod && e.shiftKey && e.key === 'R') {
        e.preventDefault();
        copySourceToTarget();
        saveSegment();
        return;
      }

      // Ctrl/Cmd + U: Next untranslated (alternative shortcut)
      if (isMod && !e.shiftKey && e.key === 'u') {
        e.preventDefault();
        nextUntranslated();
        return;
      }

      // Ctrl/Cmd + Shift + U: Next translated segment
      if (isMod && e.shiftKey && e.key === 'U') {
        e.preventDefault();
        nextTranslated();
        return;
      }

      // Ctrl/Cmd + 1-9: Insert TM match
      if (isMod && e.key >= '1' && e.key <= '9') {
        e.preventDefault();
        const matchIndex = parseInt(e.key) - 1;
        const matches = ownedMatchesAtEvent();
        if (matches[matchIndex]) {
          insertMatch(matches[matchIndex].tu.target);
        }
        return;
      }

      // Ctrl/Cmd + Z: Undo (segment-level)
      if (isMod && !e.shiftKey && e.key === 'z') {
        if (canUndo()) {
          e.preventDefault();
          undo();
        }
        return;
      }

      // Ctrl/Cmd + Y or Ctrl/Cmd + Shift + Z: Redo (segment-level)
      if ((isMod && e.key === 'y') || (isMod && e.shiftKey && e.key === 'Z')) {
        if (canRedo()) {
          e.preventDefault();
          redo();
        }
        return;
      }

      // Ctrl/Cmd + Delete: Clear target
      if (isMod && e.key === 'Delete') {
        e.preventDefault();
        setEditingTarget('');
        return;
      }

      // Ctrl/Cmd + Shift + X: Remove translation (clear + save)
      if (isMod && e.shiftKey && e.key === 'X') {
        e.preventDefault();
        setEditingTarget('');
        saveSegment();
        return;
      }

      // Shift + F3: Cycle case (lower -> UPPER -> Title -> Sentence)
      if (e.shiftKey && e.key === 'F3') {
        e.preventDefault();
        cycleCase();
        return;
      }

      // Ctrl/Cmd + Shift + T: Insert all missing tags
      if (isMod && e.shiftKey && e.key === 'T') {
        e.preventDefault();
        insertAllMissingTags();
        return;
      }

      // Ctrl/Cmd + R: Replace with first TM match (insert + save)
      if (isMod && !e.shiftKey && e.key === 'r') {
        e.preventDefault();
        const matches = ownedMatchesAtEvent();
        if (matches[0]) {
          insertMatch(matches[0].tu.target);
          saveSegment();
        }
        return;
      }

      // Ctrl/Cmd + M: Insert MT suggestion
      if (isMod && !e.shiftKey && e.key === 'm') {
        // API-key and other modal inputs own this key. Only the editor target
        // textarea is eligible for the MT insertion command.
        if (target.tagName !== 'TEXTAREA' && !(target as HTMLElement).isContentEditable) return;
        // Read the store at event time. During a keyed replacement React may
        // run layout cleanup before the hook's passive listener cleanup, so a
        // closure from the old panel must not retain its ownership decision.
        const latestMtState = useMtStore.getState();
        const latestEditorState = useEditorStore.getState();
        const latestProjectState = useProjectStore.getState();
        const latestSegment = latestEditorState.currentSegment;
        const latestProject = latestProjectState.currentProject;
        const latestFile = latestProjectState.currentFile;
        const currentOwner = latestSegment && latestProject && latestFile &&
          latestFile.project_id === latestProject.id && latestFile.id === latestSegment.file_id
          ? {
              requestIdentity: latestMtState.resultIdentity ? opaqueMtRequestIdentity(latestMtState.resultIdentity) : '',
              projectId: latestProject.id,
              projectSourceLang: latestProject.source_lang,
              projectTargetLang: latestProject.target_lang,
              fileId: latestSegment.file_id,
              segmentId: latestSegment.id,
              segmentSource: latestSegment.source,
              segmentTarget: latestSegment.target,
              selectionGeneration: latestEditorState.selectionGeneration,
              selectionToken: latestEditorState.selectionToken,
              provider: latestMtState.provider,
              configurationRevision: latestMtState.configurationRevision,
              glossaryIds: [...(latestProject.settings.glossary_ids ?? [])],
              glossaryRevision: useGlossaryStore.getState().contentRevision,
            }
          : null;
        if (hasOwnedMtResultAtEvent(
          latestMtState.currentResult,
          latestMtState.resultIdentity,
          latestMtState.resultOwned,
          latestMtState.resultOwner,
          currentOwner,
        )) {
          e.preventDefault();
          insertMatch(latestMtState.currentResult.translated_text);
        }
        return;
      }

      // Ctrl/Cmd + Shift + M: Go to source of selected TM match
      if (isMod && e.shiftKey && e.key === 'M') {
        e.preventDefault();
        const sourceOwner = ownedMatchesAtEvent().length > 0 ? goToMatchSource() : null;
        if (sourceOwner) {
          const latestSegment = useEditorStore.getState().currentSegment;
          const activeProject = useProjectStore.getState().currentProject;
          const activeFile = useProjectStore.getState().currentFile;
          if (
            latestSegment &&
            activeProject &&
            sourceOwner.projectId === activeProject.id &&
            (!activeFile || (activeFile.project_id === activeProject.id && sourceOwner.fileId === activeFile.id))
          ) {
            void selectSegmentById(sourceOwner.segmentId, sourceOwner);
          }
        }
        // If no segment ID, the match is from external TM - no navigation possible
        return;
      }

      return;
    }

    // Shortcuts that only work outside input fields
    
    // Ctrl/Cmd + N: New project
    if (isMod && !e.shiftKey && !e.altKey && e.key === 'n') {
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
      nextUntranslated();
      return;
    }

    // Ctrl/Cmd + Shift + U: Next translated
    if (isMod && e.shiftKey && e.key === 'U') {
      e.preventDefault();
      nextTranslated();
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
        lockSegment(!currentSegment.locked);
      }
      return;
    }

    // Ctrl/Cmd + \: Toggle sidebar (changed from Ctrl+B)
    if (isMod && e.key === '\\') {
      e.preventDefault();
      toggleLeftPanel();
      return;
    }

    // Ctrl/Cmd + Alt + E: Focus editor
    if (isMod && e.altKey && e.key === 'e') {
      e.preventDefault();
      const editor = document.querySelector('textarea');
      editor?.focus();
      return;
    }

    // Ctrl/Cmd + Alt + P: Previous segment with note
    if (isMod && e.altKey && e.key === 'p') {
      e.preventDefault();
      previousWithNote();
      return;
    }

    // Ctrl/Cmd + Shift + K: Next unique segment
    if (isMod && e.shiftKey && e.key === 'K') {
      e.preventDefault();
      nextUniqueSegment();
      return;
    }

    // Ctrl/Cmd + Shift + N: History forward (next visited segment)
    if (isMod && e.shiftKey && e.key === 'N') {
      e.preventDefault();
      if (canHistoryForward()) {
        historyForward();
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
      toggleBookmark();
      return;
    }

    // Alt + B: Next bookmark
    if (e.altKey && !e.shiftKey && e.key === 'b') {
      e.preventDefault();
      nextBookmark();
      return;
    }

    // Shift + Alt + B: Previous bookmark
    if (e.altKey && e.shiftKey && e.key === 'B') {
      e.preventDefault();
      previousBookmark();
      return;
    }

    // Ctrl/Cmd + Shift + B: Toggle right panel
    if (isMod && e.shiftKey && e.key === 'B') {
      e.preventDefault();
      toggleRightPanel();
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

    // F7: Toggle right panel (QA focus)
    if (e.key === 'F7') {
      e.preventDefault();
      setActiveRightPanel('qa');
      toggleRightPanel();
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
      nextSegment();
      return;
    }

    if (e.key === 'ArrowUp') {
      previousSegment();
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
    confirmSegment,
    copySourceToTarget,
    nextSegment,
    previousSegment,
    nextUntranslated,
    nextTranslated,
    previousUntranslated,
    nextWithNote,
    previousWithNote,
    nextUniqueSegment,
    saveSegment,
    insertMatch,
    undo,
    redo,
    canUndo,
    canRedo,
    currentSegment,
    lockSegment,
    setEditingTarget,
    cycleCase,
    insertAllMissingTags,
    ownedMatchesAtEvent,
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
    toggleLeftPanel,
    toggleRightPanel,
    setActiveRightPanel,
    openConcordanceSearch,
    openAddGlossaryTermModal,
    historyForward,
    canHistoryForward,
    toggleBookmark,
    nextBookmark,
    previousBookmark,
    goToMatchSource,
    selectSegmentById,
    toggleCommandPalette,
  ]);

  useEffect(() => {
    const startComposition = (event: CompositionEvent) => {
      compositionTargetRef.current = event.target;
    };
    const endComposition = (event: CompositionEvent) => {
      if (compositionTargetRef.current === event.target) compositionTargetRef.current = null;
    };
    const clearCompositionOnFocusDeparture = (event: FocusEvent) => {
      if (compositionTargetRef.current === event.target) compositionTargetRef.current = null;
    };

    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('compositionstart', startComposition);
    window.addEventListener('compositionend', endComposition);
    window.addEventListener('focusout', clearCompositionOnFocusDeparture);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('compositionstart', startComposition);
      window.removeEventListener('compositionend', endComposition);
      window.removeEventListener('focusout', clearCompositionOnFocusDeparture);
      compositionTargetRef.current = null;
    };
  }, [handleKeyDown]);
}

// Export keyboard shortcut reference for help dialog
export const KEYBOARD_SHORTCUTS = [
  { keys: 'Ctrl/Cmd + K', action: 'Open the command palette' },
  { keys: 'Ctrl/Cmd + Enter', action: 'Confirm segment and move to next' },
  { keys: 'Ctrl/Cmd + S', action: 'Save current segment' },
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
  { keys: 'Ctrl/Cmd + \\', action: 'Toggle sidebar' },
  { keys: 'Ctrl/Cmd + B', action: 'Toggle bookmark on current segment' },
  { keys: 'Alt + B', action: 'Next bookmark' },
  { keys: 'Shift + Alt + B', action: 'Previous bookmark' },
  { keys: 'F1', action: 'TM panel' },
  { keys: 'F2', action: 'QA panel' },
  { keys: 'F3', action: 'Find next (or Glossary panel if no search)' },
  { keys: 'Ctrl/Cmd + F3', action: 'Open concordance search' },
  { keys: 'F4', action: 'MT panel' },
  { keys: 'F5', action: 'Notes panel' },
  { keys: 'F6', action: 'MT panel (alternative)' },
  { keys: 'F7', action: 'Toggle QA panel' },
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
  { keys: 'Ctrl/Cmd + Shift + N', action: 'History forward (next visited)' },
  { keys: 'Ctrl/Cmd + M', action: 'Insert MT suggestion' },
  { keys: 'Ctrl/Cmd + Shift + M', action: 'Go to source of selected TM match' },
  { keys: 'Tab', action: 'Toggle focus between source and target' },
  { keys: '?', action: 'Show keyboard shortcuts' },
];
