/**
 * Editor View
 *
 * Google Blue themed main workspace.
 * Supports both light and dark modes.
 */

import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useTmStore } from '../../stores/tmStore';

import { SegmentGrid } from '../editor/SegmentGrid';
import { SourcePanel } from '../editor/SourcePanel';
import { TargetEditor } from '../editor/TargetEditor';

export function EditorView() {
  const { currentProject } = useProjectStore();
  const {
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
  const currentSegmentId = currentSegment?.id;
  const currentSegmentProjectId = currentSegment?.project_id;
  const currentSegmentFileId = currentSegment?.file_id;
  const currentSegmentSource = currentSegment?.source;
  const currentProjectSourceLang = currentProject?.source_lang;
  const currentProjectTargetLang = currentProject?.target_lang;
  const matchThreshold = currentProject?.settings.match_threshold ?? 75;
  const segmentContextStatus = segmentContextRequest?.status;
  const dockRef = useRef<HTMLDivElement>(null);
  const [dockSize, setDockSize] = useState({ width: 0, height: 0 });
  const hasSegments = segments.length > 0;

  useLayoutEffect(() => {
    const dock = dockRef.current;
    if (!dock) return;
    let observing = true;
    const measure = () => {
      if (!observing) return;
      const { width, height } = dock.getBoundingClientRect();
      setDockSize(previous => previous.width === width && previous.height === height
        ? previous : { width, height });
    };
    measure();
    const observer = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(measure);
    observer?.observe(dock);
    return () => { observing = false; observer?.disconnect(); };
  }, [hasSegments]);

  // Measure the dock, not the window: recovery notices and surrounding panels
  // also consume height. Keep the saved orientation, but stack narrow docks so
  // the target's controls have a usable line width.
  const horizontal = splitViewHorizontal && dockSize.width >= 720;
  const editorHeight = horizontal
    ? Math.round(Math.min(260, Math.max(208, dockSize.height * 0.32)))
    : Math.round(Math.min(320, Math.max(248, dockSize.height * 0.40)));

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
      ref={dockRef}
      data-editor-dock
      style={{
        height: '100%',
        display: 'flex',
        overflow: 'hidden',
        backgroundColor: 'var(--hc-bg)',
      }}
    >
      {/* Center Workspace */}
      <div
        data-editor-workspace
        style={{
          flex: 1,
          display: 'flex',
          flexDirection: 'column',
          minWidth: 0,
          minHeight: 0,
          // A genuinely small dock still has a reachable scroll route, while
          // the normal docked size divides space between the grid and editor.
          overflowY: 'auto',
        }}
      >

        {/* Top: Segment Grid (Main Focus) */}
        <div
          data-editor-grid
          style={{
            flex: '1 1 0',
            overflow: 'hidden',
            position: 'relative',
            zIndex: 0,
            // The grid is the primary surface; without a floor it was the only
            // flexible child and collapsed to its header row.
            minHeight: currentSegment ? '260px' : 0,
          }}
        >
          <SegmentGrid />
        </div>

        {/* Bottom: Active Segment Editor (Workbench) */}
        {currentSegment && (
          <div
            data-active-segment-editor
            style={{
              backgroundColor: 'var(--hc-bg-surface)',
              boxShadow: '0 -4px 6px -1px rgba(0, 0, 0, 0.1)',
              zIndex: 10,
              display: 'flex',
              flexDirection: horizontal ? 'row' : 'column',
              margin: '0 var(--hc-space-3) var(--hc-space-3)',
              borderRadius: '12px',
              border: '1px solid var(--hc-border)',
              overflow: 'hidden',
              // The grid gets the remaining height. Content length never grows
              // this card; long source and target text scroll inside their panes.
              // Below the combined floors, the workspace itself scrolls.
              flex: `0 0 ${editorHeight}px`,
              minHeight: 0,
            }}
          >
            <div
              style={{
                flex: horizontal ? '1 1 0' : '0 0 36%',
                overflow: 'hidden',
                minWidth: 0,
                minHeight: horizontal ? 0 : '88px',
                width: horizontal ? '50%' : undefined,
                borderRight: horizontal ? '1px solid var(--hc-border)' : undefined,
                borderBottom: horizontal ? undefined : '1px solid var(--hc-border)',
              }}
            >
              <SourcePanel segment={currentSegment} />
            </div>

            <div
              style={{
                // The target needs room for its header, editable body and
                // confirmation footer; do not let source content starve it.
                flex: '1 1 0',
                overflow: 'hidden',
                minWidth: 0,
                minHeight: horizontal ? 0 : '156px',
                width: horizontal ? '50%' : undefined,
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
