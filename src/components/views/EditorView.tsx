/**
 * Editor View
 * 
 * Google Blue themed main workspace.
 * Supports both light and dark modes.
 */

import { useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useTmStore } from '../../stores/tmStore';

import { SegmentGrid } from '../editor/SegmentGrid';
import { SourcePanel } from '../editor/SourcePanel';
import { TargetEditor } from '../editor/TargetEditor';
import { TMPanel } from '../tm/TMPanel';
import { QAPanel } from '../qa/QAPanel';
import { GlossaryPanel } from '../glossary/GlossaryPanel';
import { MTPanel } from '../mt/MTPanel';
import { PropagationDialog } from '../editor/PropagationDialog';
import { JumpToSegmentDialog } from '../editor/JumpToSegmentDialog';
import { SearchSegmentDialog } from '../editor/SearchSegmentDialog';
import { BatchQaDialog } from '../qa/BatchQaDialog';
import { StatisticsDialog } from '../project/StatisticsDialog';
import { PreTranslationDialog } from '../project/PreTranslationDialog';
import { FindReplaceDialog } from '../editor/FindReplaceDialog';
import { KeyboardShortcutsDialog } from '../help/KeyboardShortcutsDialog';
import { NotesPanel } from '../notes/NotesPanel';
import { AddGlossaryTermDialog } from '../glossary/AddGlossaryTermDialog';

export function EditorView() {
  const { currentProject, currentFile } = useProjectStore();
  const { 
    loadSegments, 
    loadProjectSegments,
    currentSegment,
    segmentContext,
    filteredSegments,
    getIdenticalSegments,
  } = useEditorStore();
  const { 
    rightPanelOpen, 
    rightPanelWidth, 
    activeRightPanel,
    splitViewHorizontal,
    propagationModalOpen,
    closePropagationModal,
    jumpToSegmentModalOpen,
    closeJumpToSegmentModal,
    searchSegmentModalOpen,
    closeSearchSegmentModal,
    batchQaModalOpen,
    closeBatchQaModal,
    statisticsModalOpen,
    closeStatisticsModal,
    pretranslateModalOpen,
    closePretranslateModal,
    findReplaceModalOpen,
    closeFindReplaceModal,
    keyboardShortcutsModalOpen,
    closeKeyboardShortcutsModal,
    addGlossaryTermModalOpen,
    closeAddGlossaryTermModal,
  } = useUIStore();
  const { findMatches, clearMatches } = useTmStore();

  useEffect(() => {
    if (currentFile) {
      loadSegments(currentFile.id);
    } else if (currentProject) {
      loadProjectSegments(currentProject.id);
    }
  }, [currentFile, currentProject, loadSegments, loadProjectSegments]);

  useEffect(() => {
    if (currentSegment && currentProject) {
      const tmIds = currentProject.settings.tm_ids || [];
      findMatches(
        currentSegment.source,
        currentProject.source_lang,
        currentProject.target_lang,
        tmIds,
        currentProject.id,
        segmentContext?.previous?.source,
        segmentContext?.next?.source
      );
    } else {
      clearMatches();
    }
  }, [currentSegment?.id, currentProject, segmentContext, findMatches, clearMatches]);

  const renderRightPanel = () => {
    switch (activeRightPanel) {
      case 'tm': return <TMPanel />;
      case 'qa': return <QAPanel />;
      case 'glossary': return <GlossaryPanel />;
      case 'mt': return <MTPanel />;
      case 'notes': return <NotesPanel />;
      default: return <TMPanel />;
    }
  };

  if (filteredSegments.length === 0) {
    return (
      <div className="h-full flex items-center justify-center text-surface-700 dark:text-surface-500 bg-surface-100 dark:bg-surface-800">
        <div className="text-center">
          <p className="text-xl font-medium text-surface-800 dark:text-surface-300">No segments found</p>
          <p className="text-base mt-2">Check your filters or import a file</p>
        </div>
      </div>
    );
  }

  return (
    <div className="h-full flex overflow-hidden bg-surface-100 dark:bg-surface-800">
      {/* Center Workspace */}
      <div className="flex-1 flex flex-col min-w-0">
        
        {/* Top: Segment Grid (Main Focus) */}
        <div className="flex-1 overflow-hidden relative z-0">
          <SegmentGrid />
        </div>

        {/* Bottom: Active Segment Editor (Workbench) */}
        {currentSegment && (
          <div 
            className={`bg-surface dark:bg-surface-900 shadow-lg z-10 flex m-4 mt-0 rounded-xl border border-surface-400 dark:border-surface-600 overflow-hidden ${
              splitViewHorizontal ? 'flex-row' : 'flex-col'
            }`}
            style={{ height: '35%', minHeight: '200px' }}
          >
            <div className={`flex-1 overflow-hidden ${splitViewHorizontal ? 'w-1/2 border-r border-surface-300 dark:border-surface-600' : 'h-1/2 border-b border-surface-300 dark:border-surface-600'}`}>
               <div className="h-9 px-4 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600 flex items-center text-sm font-medium text-surface-800 dark:text-surface-300">
                 Source
               </div>
               <div className="h-[calc(100%-2.25rem)] overflow-auto p-4">
                 <SourcePanel segment={currentSegment} context={segmentContext} />
               </div>
            </div>

            <div className={`flex-1 overflow-hidden ${splitViewHorizontal ? 'w-1/2' : 'h-1/2'}`}>
               <div className="h-9 px-4 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600 flex items-center justify-between text-sm font-medium text-surface-800 dark:text-surface-300">
                 <span>Target</span>
                 <span className="text-primary dark:text-primary-300 text-xs bg-primary-100 dark:bg-primary-800 px-2.5 py-0.5 rounded-full font-semibold">Editing</span>
               </div>
               <div className="h-[calc(100%-2.25rem)] overflow-auto p-4 bg-surface dark:bg-surface-900">
                 <TargetEditor segment={currentSegment} />
               </div>
            </div>
          </div>
        )}
      </div>

      {/* Right Sidebar (Tools) */}
      {rightPanelOpen && (
        <div 
          className="bg-surface dark:bg-surface-900 flex flex-col z-20 shadow-lg m-4 ml-0 rounded-xl border border-surface-400 dark:border-surface-600 overflow-hidden"
          style={{ width: rightPanelWidth }}
        >
          {renderRightPanel()}
        </div>
      )}

      {/* Propagation Dialog */}
      <PropagationDialog
        isOpen={propagationModalOpen}
        onClose={closePropagationModal}
        sourceSegment={currentSegment}
        identicalSegments={currentSegment ? getIdenticalSegments(currentSegment.id) : []}
      />

      {/* Jump to Segment Dialog */}
      <JumpToSegmentDialog
        isOpen={jumpToSegmentModalOpen}
        onClose={closeJumpToSegmentModal}
      />

      {/* Search Segment Dialog */}
      <SearchSegmentDialog
        isOpen={searchSegmentModalOpen}
        onClose={closeSearchSegmentModal}
      />

      {/* Batch QA Dialog */}
      <BatchQaDialog
        isOpen={batchQaModalOpen}
        onClose={closeBatchQaModal}
      />

      {/* Statistics Dialog */}
      <StatisticsDialog
        isOpen={statisticsModalOpen}
        onClose={closeStatisticsModal}
      />

      {/* Pre-Translation Dialog */}
      <PreTranslationDialog
        isOpen={pretranslateModalOpen}
        onClose={closePretranslateModal}
      />

      {/* Find and Replace Dialog */}
      <FindReplaceDialog
        isOpen={findReplaceModalOpen}
        onClose={closeFindReplaceModal}
      />

      {/* Keyboard Shortcuts Dialog */}
      <KeyboardShortcutsDialog
        isOpen={keyboardShortcutsModalOpen}
        onClose={closeKeyboardShortcutsModal}
      />

      {/* Add Glossary Term Dialog */}
      <AddGlossaryTermDialog
        isOpen={addGlossaryTermModalOpen}
        onClose={closeAddGlossaryTermModal}
      />
    </div>
  );
}
