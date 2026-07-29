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
import { useVoiceStore } from '../../stores/voiceStore';

import { SegmentGrid } from '../editor/SegmentGrid';
import { SourcePanel } from '../editor/SourcePanel';
import { TargetEditor } from '../editor/TargetEditor';
import { TMPanel } from '../tm/TMPanel';
import { QAPanel } from '../qa/QAPanel';
import { GlossaryPanel } from '../glossary/GlossaryPanel';
import { MTPanel } from '../mt/MTPanel';
import { PropagationDialog } from '../editor/PropagationDialog';
import { MarkPhaseBoundaryDialog } from '../editor/MarkPhaseBoundaryDialog';
import { JumpToSegmentDialog } from '../editor/JumpToSegmentDialog';
import { SearchSegmentDialog } from '../editor/SearchSegmentDialog';
import { BatchQaDialog } from '../qa/BatchQaDialog';
import { StatisticsDialog } from '../project/StatisticsDialog';
import { PreTranslationDialog } from '../project/PreTranslationDialog';
import { FindReplaceDialog } from '../editor/FindReplaceDialog';
import { KeyboardShortcutsDialog } from '../help/KeyboardShortcutsDialog';
import { NotesPanel } from '../notes/NotesPanel';
import { AddGlossaryTermDialog } from '../glossary/AddGlossaryTermDialog';
import { SegmentHistoryPanel } from '../editor/SegmentHistoryPanel';
import { LLMChatPanel } from '../chat/LLMChatPanel';
import { RightPanelToolbar } from '../editor/RightPanelToolbar';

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
    phaseBoundaryModalOpen,
    closePhaseBoundaryModal,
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
  const setVoiceProjectId = useVoiceStore((s) => s.setProjectId);

  useEffect(() => {
    if (currentFile) {
      loadSegments(currentFile.id);
    } else if (currentProject) {
      loadProjectSegments(currentProject.id);
    }
  }, [currentFile, currentProject, loadSegments, loadProjectSegments]);

  // The grid needs the character library and the project's phase boundaries in
  // order to draw speaker chips and divider rows at all. Loading it here rather
  // than in the Voice view means the editor never shows a segment attributed to
  // a character it cannot name.
  useEffect(() => {
    setVoiceProjectId(currentProject?.id ?? null);
  }, [currentProject?.id, setVoiceProjectId]);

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
  }, [currentSegment, currentProject, segmentContext, findMatches, clearMatches]);

  const renderRightPanel = () => {
    switch (activeRightPanel) {
      case 'tm': return <TMPanel />;
      case 'qa': return <QAPanel />;
      case 'glossary': return <GlossaryPanel />;
      case 'mt': return <MTPanel />;
      case 'notes': return <NotesPanel />;
      case 'chat': return <LLMChatPanel />;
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
                minHeight: 0,
                width: splitViewHorizontal ? '50%' : undefined,
                borderRight: splitViewHorizontal ? '1px solid var(--hc-border)' : undefined,
                borderBottom: splitViewHorizontal ? undefined : '1px solid var(--hc-border)',
              }}
            >
              <SourcePanel segment={currentSegment} />
            </div>

            <div
              style={{
                flex: 1,
                overflow: 'hidden',
                minHeight: 0,
                width: splitViewHorizontal ? '50%' : undefined,
              }}
            >
              <TargetEditor segment={currentSegment} />
            </div>
          </div>
        )}
      </div>

      {/* Right Sidebar (Tools) */}
      <div
        style={{
          display: 'flex',
          flexDirection: 'row',
          zIndex: 20,
        }}
      >
        {rightPanelOpen && (
          <div
            style={{
              backgroundColor: 'var(--hc-bg-surface)',
              display: 'flex',
              flexDirection: 'column',
              boxShadow: '-4px 0 6px -1px rgba(0, 0, 0, 0.1)',
              margin: '16px 0 16px 0',
              borderRadius: '12px',
              border: '1px solid var(--hc-border)',
              overflow: 'hidden',
              width: rightPanelWidth,
            }}
          >
            {renderRightPanel()}
          </div>
        )}
        <RightPanelToolbar />
      </div>

      {/* Propagation Dialog */}
      <PropagationDialog
        isOpen={propagationModalOpen}
        onClose={closePropagationModal}
        sourceSegment={currentSegment}
        identicalSegments={currentSegment ? getIdenticalSegments(currentSegment.id) : []}
      />

      {/* Mark Phase Boundary Dialog — anchored to the current segment */}
      <MarkPhaseBoundaryDialog
        isOpen={phaseBoundaryModalOpen}
        onClose={closePhaseBoundaryModal}
        segment={currentSegment}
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

      {/* Segment History Panel */}
      <SegmentHistoryPanel />
    </div>
  );
}
