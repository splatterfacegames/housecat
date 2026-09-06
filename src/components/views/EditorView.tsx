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

import { SegmentGrid } from '../editor/SegmentGrid';
import { SourcePanel } from '../editor/SourcePanel';
import { TargetEditor } from '../editor/TargetEditor';
import { PropagationDialog } from '../editor/PropagationDialog';
import { MarkPhaseBoundaryDialog } from '../editor/MarkPhaseBoundaryDialog';
import { JumpToSegmentDialog } from '../editor/JumpToSegmentDialog';
import { SearchSegmentDialog } from '../editor/SearchSegmentDialog';
import { BatchQaDialog } from '../qa/BatchQaDialog';
import { StatisticsDialog } from '../project/StatisticsDialog';
import { PreTranslationDialog } from '../project/PreTranslationDialog';
import { FindReplaceDialog } from '../editor/FindReplaceDialog';
import { AddGlossaryTermDialog } from '../glossary/AddGlossaryTermDialog';
import { SegmentHistoryPanel } from '../editor/SegmentHistoryPanel';

export function EditorView() {
  const { currentProject, currentFile } = useProjectStore();
  const currentProjectId = currentProject?.id;
  const currentFileId = currentFile?.id;
  const {
    currentSegment,
    segments,
    getIdenticalSegments,
  } = useEditorStore();
  const {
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
  const horizontalWorkbench = splitViewHorizontal && workspaceWidth >= 700;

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
              margin: '0 8px 8px',
              borderRadius: '8px',
              border: '1px solid var(--hc-border)',
              overflow: 'hidden',
              height: horizontalWorkbench ? 'clamp(180px, 36%, 340px)' : 'clamp(240px, 38%, 340px)',
              minHeight: horizontalWorkbench ? '180px' : '240px',
              flexShrink: 0,
            }}
          >
            <div
              style={{
                flex: horizontalWorkbench ? '0 0 40%' : '0 0 88px',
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
