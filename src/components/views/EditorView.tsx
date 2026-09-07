/**
 * Editor View
 *
 * Google Blue themed main workspace.
 * Supports both light and dark modes.
 */

import { useEffect, useLayoutEffect, useMemo } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useTmStore } from '../../stores/tmStore';

import { SegmentGrid } from '../editor/SegmentGrid';
import { SourcePanel } from '../editor/SourcePanel';
import { TargetEditor } from '../editor/TargetEditor';

export function EditorView() {
  const { currentProject, currentFile } = useProjectStore();
  const {
    loadSegments,
    loadProjectSegments,
    currentSegment,
    selectionToken,
    segmentContext,
    segmentContextRequest,
    selectionGeneration,
    segments,
  } = useEditorStore();
  const { splitViewHorizontal } = useUIStore();
  const { findMatches, clearMatches } = useTmStore();
  const tmIdsKey = (currentProject?.settings.tm_ids || []).join('\u001f');
  const tmIds = useMemo(() => currentProject?.settings.tm_ids || [], [currentProject?.settings.tm_ids]);
  const currentProjectId = currentProject?.id;
  const currentFileId = currentFile?.id;
  const currentSegmentId = currentSegment?.id;
  const currentSegmentProjectId = currentSegment?.project_id;
  const currentSegmentFileId = currentSegment?.file_id;
  const currentSegmentSource = currentSegment?.source;
  const currentProjectSourceLang = currentProject?.source_lang;
  const currentProjectTargetLang = currentProject?.target_lang;
  const matchThreshold = currentProject?.settings.match_threshold ?? 75;
  const segmentContextStatus = segmentContextRequest?.status;

  // Keyed on ids: the project object is replaced whenever its stats refresh,
  // and reloading segments here would reset the selection mid-edit.
  useEffect(() => {
    if (currentFileId) {
      loadSegments(currentFileId);
    } else if (currentProjectId) {
      loadProjectSegments(currentProjectId);
    }
  }, [currentFileId, currentProjectId, loadSegments, loadProjectSegments]);

  // Invalidate the prior ready result before the settings-driven lookup can
  // paint. This prevents a same-segment settings change from briefly making
  // the old TM result actionable.
  useLayoutEffect(() => {
    if (currentSegmentId && currentSegmentSource && currentProjectId && currentProjectSourceLang && currentProjectTargetLang && segmentContextStatus !== 'pending') {
      findMatches(
        currentSegmentSource,
        currentProjectSourceLang,
        currentProjectTargetLang,
        tmIds,
        currentProjectId,
        segmentContext?.previous?.source,
        segmentContext?.next?.source,
        matchThreshold,
        {
          notification: 'silent',
          operation: 'tm-match-refresh',
          context: { segmentId: currentSegmentId },
        },
        {
          projectId: currentProjectId,
          fileId: currentSegmentFileId!,
          segmentId: currentSegmentId,
          selectionGeneration,
          selectionToken,
          matchThreshold,
        }
      );
    } else {
      clearMatches();
    }
  }, [currentSegmentId, currentSegmentProjectId, currentSegmentFileId, currentSegmentSource, currentProjectId, currentProjectSourceLang, currentProjectTargetLang, matchThreshold, tmIdsKey, tmIds, segmentContext, segmentContextStatus, selectionGeneration, selectionToken, findMatches, clearMatches]);

  if (segments.length === 0) {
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
          // Docked, this view gets less height than it did as a whole window.
          // When filters, grid and editor cannot all meet their minimums, the
          // column scrolls rather than crushing whichever is flexible.
          overflowY: 'auto',
        }}
      >

        {/* Top: Segment Grid (Main Focus) */}
        <div
          style={{
            flex: 1,
            overflow: 'hidden',
            position: 'relative',
            zIndex: 0,
            // The grid is the primary surface; without a floor it was the only
            // flexible child and collapsed to its header row.
            minHeight: '180px',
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
              margin: '0 var(--hc-space-3) var(--hc-space-3)',
              borderRadius: '12px',
              border: '1px solid var(--hc-border)',
              overflow: 'hidden',
              // Sized by its content, not by a share of a height it may not
              // have. A percentage clipped whichever child lost the argument -
              // first the translation, then the action row under it - because
              // the card was asked to fit into less than its parts need. The
              // column scrolls instead.
              flex: '0 0 auto',
              minHeight: 'min-content',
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

    </div>
  );
}
