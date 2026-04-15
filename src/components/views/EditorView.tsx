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
      <div
        style={{
          height: '100%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--hc-text-subtle)',
          backgroundColor: 'var(--hc-bg)',
        }}
      >
        <div style={{ textAlign: 'center' }}>
          <p
            style={{
              fontSize: '20px',
              fontWeight: 500,
              color: 'var(--hc-text)',
            }}
          >
            No segments found
          </p>
          <p style={{ fontSize: '16px', marginTop: '8px' }}>
            Check your filters or import a file
          </p>
        </div>
      </div>
    );
  }

  return (
    <div
      style={{
        height: '100%',
        display: 'flex',
        overflow: 'hidden',
        backgroundColor: 'var(--hc-bg)',
      }}
    >
      {/* Center Workspace */}
      <div
        style={{
          flex: 1,
          display: 'flex',
          flexDirection: 'column',
          minWidth: 0,
        }}
      >

        {/* Top: Segment Grid (Main Focus) */}
        <div
          style={{
            flex: 1,
            overflow: 'hidden',
            position: 'relative',
            zIndex: 0,
          }}
        >
          <SegmentGrid />
        </div>

        {/* Bottom: Active Segment Editor (Workbench) */}
        {currentSegment && (
          <div
            style={{
              backgroundColor: 'var(--hc-bg-surface)',
              boxShadow: '0 -4px 6px -1px rgba(0, 0, 0, 0.1)',
              zIndex: 10,
              display: 'flex',
              flexDirection: splitViewHorizontal ? 'row' : 'column',
              margin: '0 16px 16px 16px',
              borderRadius: '12px',
              border: '1px solid var(--hc-border)',
              overflow: 'hidden',
              height: '35%',
              minHeight: '200px',
            }}
          >
            <div
              style={{
                flex: 1,
                overflow: 'hidden',
                width: splitViewHorizontal ? '50%' : undefined,
                height: splitViewHorizontal ? undefined : '50%',
                borderRight: splitViewHorizontal ? '1px solid var(--hc-border)' : undefined,
                borderBottom: splitViewHorizontal ? undefined : '1px solid var(--hc-border)',
              }}
            >
               <div
                 style={{
                   height: '36px',
                   padding: '0 16px',
                   backgroundColor: 'var(--hc-bg-subtle)',
                   borderBottom: '1px solid var(--hc-border)',
                   display: 'flex',
                   alignItems: 'center',
                   fontSize: '14px',
                   fontWeight: 500,
                   color: 'var(--hc-text)',
                 }}
               >
                 Source
               </div>
               <div
                 style={{
                   height: 'calc(100% - 36px)',
                   overflow: 'auto',
                   padding: '16px',
                 }}
               >
                 <SourcePanel segment={currentSegment} context={segmentContext} />
               </div>
            </div>

            <div
              style={{
                flex: 1,
                overflow: 'hidden',
                width: splitViewHorizontal ? '50%' : undefined,
                height: splitViewHorizontal ? undefined : '50%',
              }}
            >
               <div
                 style={{
                   height: '36px',
                   padding: '0 16px',
                   backgroundColor: 'var(--hc-bg-subtle)',
                   borderBottom: '1px solid var(--hc-border)',
                   display: 'flex',
                   alignItems: 'center',
                   justifyContent: 'space-between',
                   fontSize: '14px',
                   fontWeight: 500,
                   color: 'var(--hc-text)',
                 }}
               >
                 <span>Target</span>
                 <span
                   style={{
                     color: 'var(--hc-primary)',
                     fontSize: '12px',
                     backgroundColor: 'var(--hc-primary-subtle)',
                     padding: '2px 10px',
                     borderRadius: '9999px',
                     fontWeight: 600,
                   }}
                 >
                   Editing
                 </span>
               </div>
               <div
                 style={{
                   height: 'calc(100% - 36px)',
                   overflow: 'auto',
                   padding: '16px',
                   backgroundColor: 'var(--hc-bg-surface)',
                 }}
               >
                 <TargetEditor segment={currentSegment} />
               </div>
            </div>
          </div>
        )}
      </div>

      {/* Right Sidebar (Tools) */}
      {rightPanelOpen && (
        <div
          style={{
            backgroundColor: 'var(--hc-bg-surface)',
            display: 'flex',
            flexDirection: 'column',
            zIndex: 20,
            boxShadow: '-4px 0 6px -1px rgba(0, 0, 0, 0.1)',
            margin: '16px 16px 16px 0',
            borderRadius: '12px',
            border: '1px solid var(--hc-border)',
            overflow: 'hidden',
            width: rightPanelWidth,
          }}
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
