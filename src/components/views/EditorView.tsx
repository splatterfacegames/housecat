/**
 * Editor View
 *
 * Google Blue themed main workspace.
 * Supports both light and dark modes.
 */

import { useEffect, useRef, useState } from 'react';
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
import { NotesPanel } from '../notes/NotesPanel';
import { AddGlossaryTermDialog } from '../glossary/AddGlossaryTermDialog';
import { SegmentHistoryPanel } from '../editor/SegmentHistoryPanel';
import { LLMChatPanel } from '../chat/LLMChatPanel';
import { EditorTools } from '../editor/RightPanelToolbar';

export function EditorView() {
  const { currentProject, currentFile } = useProjectStore();
  const currentProjectId = currentProject?.id;
  const currentFileId = currentFile?.id;
  const {
    loadSegments,
    loadProjectSegments,
    currentSegment,
    segmentContext,
    segments,
    getIdenticalSegments,
  } = useEditorStore();
  const {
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
    addGlossaryTermModalOpen,
    closeAddGlossaryTermModal,
  } = useUIStore();
  const { findMatches, clearMatches } = useTmStore();
  const setVoiceProjectId = useVoiceStore((s) => s.setProjectId);

  const workspaceRef = useRef<HTMLDivElement>(null);
  const [workspaceWidth, setWorkspaceWidth] = useState(0);
  const hasSegments = segments.length > 0;
  useEffect(() => {
    const workspace = workspaceRef.current;
    if (!workspace) return;
    const measure = () => setWorkspaceWidth(workspace.getBoundingClientRect().width);
    const observer = new ResizeObserver(measure);
    observer.observe(workspace);
    measure();
    return () => observer.disconnect();
  }, [currentFileId, currentProjectId, hasSegments]);
  // Reserve 640px for text before docking a 280px tool panel plus its 44px rail.
  const compactTools = workspaceWidth < 980;
  const horizontalWorkbench = splitViewHorizontal && workspaceWidth >= (compactTools ? 700 : 980);

  useEffect(() => {
    if (currentFileId) {
      loadSegments(currentFileId);
    } else if (currentProjectId) {
      loadProjectSegments(currentProjectId);
    }
  }, [currentFileId, currentProjectId, loadSegments, loadProjectSegments]);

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

  if (!hasSegments) {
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
            Import a file to start translating
          </p>
        </div>
      </div>
    );
  }

  return (
    <div
      ref={workspaceRef}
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
          minHeight: 0,
          overflowY: 'auto',
        }}
      >

        {/* Top: Segment Grid (Main Focus) */}
        <div
          style={{
            flex: '1 0 240px',
            minHeight: '240px',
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
              flexDirection: horizontalWorkbench ? 'row' : 'column',
              margin: '0 12px 12px',
              borderRadius: '12px',
              border: '1px solid var(--hc-border)',
              overflow: 'hidden',
              height: 'clamp(340px, 44%, 420px)',
              minHeight: '340px',
              flexShrink: 0,
            }}
          >
            <div
              style={{
                flex: horizontalWorkbench ? '0 0 40%' : '0 0 104px',
                overflow: 'hidden',
                minHeight: 0,
                width: horizontalWorkbench ? '40%' : undefined,
                borderRight: horizontalWorkbench ? '1px solid var(--hc-border)' : undefined,
                borderBottom: horizontalWorkbench ? undefined : '1px solid var(--hc-border)',
              }}
            >
              <SourcePanel segment={currentSegment} />
            </div>

            <div
              style={{
                flex: 1,
                overflow: 'hidden',
                minHeight: 0,
                width: horizontalWorkbench ? '60%' : undefined,
              }}
            >
              <TargetEditor segment={currentSegment} />
            </div>
          </div>
        )}
      </div>

      <EditorTools compact={compactTools} width={rightPanelWidth}>
        {renderRightPanel()}
      </EditorTools>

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
