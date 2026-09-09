/**
 * Segment Grid Component
 *
 * Material Design 3 styled translation segment grid with virtual scrolling
 * for large file support (1000+ segments).
 *
 * Uses react-window for efficient rendering of large lists.
 */

import { useRef, useCallback, useEffect, useLayoutEffect, useMemo, useState } from 'react';
import { VariableSizeList as List, type ListChildComponentProps } from 'react-window';
import AutoSizer from './AutoSizer';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useGlossaryHighlight } from '../../hooks/useGlossaryHighlight';
import { SegmentRow } from './SegmentRow';
import { COMPACT_SEGMENT_GRID_WIDTH, SEGMENT_GRID_COLUMNS } from './segmentGridLayout';
import type { Segment, GlossaryEntry } from '../../types';
import { getPropagationUndoCandidate, invokePropagationUndo } from '../../lib/propagationUndo';

// MUI Icons

import { toast } from '../ui/Toast';
import { Undo2, GitFork as CallSplitOutlinedIcon, CircleCheck as CheckCircleOutlineOutlinedIcon, Trash2 as DeleteOutlineOutlinedIcon, ListFilter as FilterListOutlinedIcon, TriangleAlert as ReportProblemOutlinedIcon, SearchX as SearchOffOutlinedIcon, Search as SearchOutlinedIcon } from 'lucide-react';

// Estimated row height (for initial render, before measurement)
const ESTIMATED_ROW_HEIGHT = 72;
// Minimum row height
const MIN_ROW_HEIGHT = 56;

interface RowData {
  segments: Segment[];
  currentSegmentIndex: number;
  selectSegment: (index: number) => void;
  measureRow: (index: number, height: number) => void;
  glossaryTerms: GlossaryEntry[];
  compactColumns: boolean;
}

/**
 * Virtual row renderer for react-window
 */
function VirtualRow({ index, style, data }: ListChildComponentProps<RowData>) {
  const { segments, currentSegmentIndex, selectSegment, measureRow, glossaryTerms, compactColumns } = data;
  const segment = segments[index];
  const rowRef = useRef<HTMLDivElement>(null);
  const isSelected = index === currentSegmentIndex;

  // Observe the natural content box, not react-window's allocated wrapper.
  // Wrapping, fonts, and glossary decoration can change height without a new
  // segment object. Disconnect callbacks also cannot measure a replaced row.
  useLayoutEffect(() => {
    const row = rowRef.current;
    if (!row || !segment) return;
    let observing = true;
    const measure = () => {
      if (!observing) return;
      const height = row.getBoundingClientRect().height;
      if (height > 0) {
        measureRow(index, height);
      }
    };
    measure();
    const observer = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(measure);
    observer?.observe(row);
    return () => { observing = false; observer?.disconnect(); };
  }, [index, measureRow, segment, isSelected, glossaryTerms, compactColumns]);

  if (!segment) return null;

  return (
    <div style={style}>
      <div ref={rowRef}>
        <SegmentRow
          segment={segment}
          index={index}
          displayIndex={index + 1}
          isSelected={isSelected}
          onSelect={() => selectSegment(index)}
          glossaryTerms={isSelected ? glossaryTerms : undefined}
          compactColumns={compactColumns}
        />
      </div>
    </div>
  );
}

export function SegmentGrid() {
  const gridRef = useRef<HTMLDivElement>(null);
  const [availableWidth, setAvailableWidth] = useState(0);
  const {
    segments,
    filteredSegments,
    currentSegmentIndex,
    selectSegment,
    filterStatus,
    setFilterStatus,
    filterMatchType,
    setFilterMatchType,
    filterQaIssues,
    setFilterQaIssues,
    qaLoading,
    loadQaResults,
    segmentsWithQaIssues,
    searchQuery,
    setSearchQuery,
    batchPropagate,
    undoLastPropagation,
    confirmAllSegments,
    clearAllTargets,
    selectionOwnerToken,
    pendingUndoOperation,
  } = useEditorStore();

  useEffect(() => {
    const element = gridRef.current;
    if (!element || typeof ResizeObserver === 'undefined') return;
    const measure = () => setAvailableWidth(element.getBoundingClientRect().width);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const compactToolbar = availableWidth > 0 && availableWidth < 900;
  const narrowToolbar = availableWidth > 0 && availableWidth < 700;
  const compactColumns = availableWidth > 0 && availableWidth < COMPACT_SEGMENT_GRID_WIDTH;
  const columns = SEGMENT_GRID_COLUMNS[compactColumns ? 'compact' : 'wide'];
  const [listOuter, setListOuter] = useState<HTMLDivElement | null>(null);
  const [listScrollbarWidth, setListScrollbarWidth] = useState(0);
  useLayoutEffect(() => {
    if (!listOuter) { setListScrollbarWidth(0); return; }
    let observing = true;
    const measure = () => {
      if (observing) setListScrollbarWidth(Math.max(0, listOuter.offsetWidth - listOuter.clientWidth));
    };
    measure();
    const observer = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(measure);
    observer?.observe(listOuter);
    return () => { observing = false; observer?.disconnect(); };
  }, [listOuter]);

  // Calculate segment stats
  const stats = {
    total: segments.length,
    translated: segments.filter(s => s.target && s.target.trim() !== '').length,
    reviewed: segments.filter(s => s.status === 'reviewed' || s.status === 'approved').length,
  };
  const progressPercent = stats.total > 0 ? Math.round((stats.translated / stats.total) * 100) : 0;

  const [isPropagating, setIsPropagating] = useState(false);
  const [isConfirming, setIsConfirming] = useState(false);
  const [isClearing, setIsClearing] = useState(false);
  const [isUndoing, setIsUndoing] = useState(false);
  const undoInFlightRef = useRef(false);
  const confirmInFlightRef = useRef(false);
  const clearInFlightRef = useRef(false);
  const undoOperationRef = useRef(0);
  const batchOperationRef = useRef(0);
  const batchInFlightRef = useRef(false);
  const confirmOperationRef = useRef(0);
  const clearOperationRef = useRef(0);
  // All aggregate actions mutate the same target domain; any new one
  // supersedes older aggregate UI publications.
  const aggregateConflictRef = useRef(0);
  useEffect(() => () => {
    batchOperationRef.current++;
    undoOperationRef.current++;
    aggregateConflictRef.current++;
  }, []);
  const { currentProject, currentFile, getProjectSessionToken } = useProjectStore();
  const undoCandidate = getPropagationUndoCandidate();
  const undoDisabled = !undoCandidate || isUndoing || isPropagating || isConfirming || isClearing;
  const aggregatesBlockedByUndo = isUndoing || Boolean(pendingUndoOperation);

  const beginAggregate = (operationRef: { current: number }) => {
    const operationToken = ++operationRef.current;
    const conflictToken = ++aggregateConflictRef.current;
    return {
      operationToken,
      projectId: currentProject?.id ?? null,
      fileId: currentFile?.id ?? null,
      sessionToken: getProjectSessionToken(),
      selectionOwnerToken,
      conflictToken,
    };
  };
  const ownsAggregate = (owner: ReturnType<typeof beginAggregate>, operationRef: { current: number }) => {
    const projectState = useProjectStore.getState();
    const editorState = useEditorStore.getState();
    return owner.operationToken === operationRef.current &&
      owner.conflictToken === aggregateConflictRef.current &&
      owner.projectId !== null &&
      projectState.currentProject?.id === owner.projectId &&
      projectState.getProjectSessionToken() === owner.sessionToken &&
      (owner.fileId === null ? projectState.currentFile === null : projectState.currentFile?.id === owner.fileId) &&
      editorState.selectionOwnerToken === owner.selectionOwnerToken;
  };

  // Handle batch propagation
  const handleBatchPropagate = async () => {
    if (batchInFlightRef.current || undoInFlightRef.current || useEditorStore.getState().pendingUndoOperation) return;
    batchInFlightRef.current = true;
    const owner = beginAggregate(batchOperationRef);
    setIsPropagating(true);
    try {
      const result = await batchPropagate();
      if (!ownsAggregate(owner, batchOperationRef)) return;
      const options = { dedupeKey: 'segment-batch-propagation' };
      switch (result.outcome.kind) {
        case 'applied':
          // A recipient the receipt reports unchanged was kept by the backend
          // (a protected present-empty line); it did not fail.
          toast.success(`Propagated ${result.propagated} segment${result.propagated !== 1 ? 's' : ''}` +
            (result.kept ? `; ${result.kept} kept` : ''), {
            ...options,
            title: 'Batch Propagation Complete',
            duration: 8000,
            ...(result.propagated > 0 && result.operationId ? { action: {
              label: 'Undo',
              onClick: () => {
                if (!ownsAggregate(owner, batchOperationRef) ||
                  useEditorStore.getState().lastPropagation?.operationId !== result.operationId) return;
                void undoLastPropagation(result).catch(error => {
                  console.error('Grid propagation undo failed:', error);
                  if (ownsAggregate(owner, batchOperationRef) &&
                    useEditorStore.getState().lastPropagation?.operationId === result.operationId) {
                    toast.error('The undo result could not be confirmed. Review the editor before retrying.', {
                      dedupeKey: 'segment-batch-propagation-undo',
                    });
                  }
                });
              },
            } } : {}),
          });
          break;
        case 'conflict':
          toast.warning('Segments changed before propagation. No targets were changed by this operation.', {
            ...options, title: 'Batch Propagation Conflict',
          });
          break;
        case 'rejected':
          toast.error(result.outcome.message, { ...options, title: 'Batch Propagation Rejected' });
          break;
        case 'uncertain':
          toast.warning('The result could not be confirmed. Retry to recover the same operation.', {
            ...options,
            title: 'Propagation Result Unconfirmed',
            duration: 0,
            action: {
              label: 'Retry',
              onClick: () => {
                if (!ownsAggregate(owner, batchOperationRef) ||
                  useEditorStore.getState().pendingGridPropagationOperation?.request?.operation_id !== result.operationId) return;
                void handleBatchPropagate();
              },
            },
          });
          break;
        case 'not_dispatched':
          toast.warning(result.outcome.message, { ...options, title: 'Propagation Not Started' });
          break;
        case 'no_targets':
          toast.info('No segments to propagate', { ...options, title: 'Batch Propagation' });
          break;
      }
    } catch (err) {
      console.error('Batch propagation result unavailable:', err);
      if (!ownsAggregate(owner, batchOperationRef)) return;
      toast.error('Could not confirm the propagation result. Review the editor before retrying.', {
        dedupeKey: 'segment-batch-propagation',
      });
    } finally {
      batchInFlightRef.current = false;
      if (owner.operationToken === batchOperationRef.current) setIsPropagating(false);
    }
  };

  const handlePropagationUndo = async () => {
    if (!undoCandidate || undoInFlightRef.current || batchInFlightRef.current ||
      confirmInFlightRef.current || clearInFlightRef.current) return;
    const owner = beginAggregate(undoOperationRef);
    undoInFlightRef.current = true;
    setIsUndoing(true);
    try {
      const result = await invokePropagationUndo(undoCandidate);
      if (!ownsAggregate(owner, undoOperationRef) || result.kind === 'stale') return;
      const options = { dedupeKey: 'segment-persistent-propagation-undo' };
      if (result.kind === 'applied') toast.success(result.message, options);
      else if (result.kind === 'not_applied' || result.kind === 'rejected') toast.error(result.message, options);
      else toast.warning(result.message, options);
    } finally {
      undoInFlightRef.current = false;
      if (owner.operationToken === undoOperationRef.current) setIsUndoing(false);
    }
  };

  // Handle confirm all
  const handleConfirmAll = async () => {
    if (undoInFlightRef.current || confirmInFlightRef.current || useEditorStore.getState().pendingUndoOperation) return;
    confirmInFlightRef.current = true;
    const owner = beginAggregate(confirmOperationRef);
    setIsConfirming(true);
    try {
      const result = await confirmAllSegments();
      if (!ownsAggregate(owner, confirmOperationRef)) return;
      if (result.failed > 0 && result.confirmed > 0) {
        toast.warning(`Confirmed ${result.confirmed} segment${result.confirmed !== 1 ? 's' : ''}; ${result.failed} failed`, {
          title: 'Batch Confirm Partially Completed',
          dedupeKey: 'segment-batch-confirm',
        });
      } else if (result.failed > 0) {
        toast.error(`Batch confirm failed for ${result.failed} segment${result.failed !== 1 ? 's' : ''}`, {
          dedupeKey: 'segment-batch-confirm',
        });
      } else if (result.confirmed > 0) {
        toast.success(`Confirmed ${result.confirmed} segment${result.confirmed !== 1 ? 's' : ''}`, {
          title: 'Batch Confirm Complete',
          dedupeKey: 'segment-batch-confirm',
        });
      } else {
        toast.info('No segments to confirm', {
          title: 'Batch Confirm',
          dedupeKey: 'segment-batch-confirm',
        });
      }
    } catch (err) {
      console.error('Batch confirm failed:', err);
      if (!ownsAggregate(owner, confirmOperationRef)) return;
      toast.error('Batch confirm failed', { dedupeKey: 'segment-batch-confirm' });
    } finally {
      confirmInFlightRef.current = false;
      setIsConfirming(false);
    }
  };

  // Handle clear all targets
  const handleClearAll = async () => {
    if (undoInFlightRef.current || clearInFlightRef.current || useEditorStore.getState().pendingUndoOperation) return;
    if (!window.confirm('Are you sure you want to clear ALL translations? This cannot be undone.')) {
      return;
    }

    clearInFlightRef.current = true;
    const owner = beginAggregate(clearOperationRef);
    setIsClearing(true);
    try {
      const result = await clearAllTargets();
      if (!ownsAggregate(owner, clearOperationRef)) return;
      if (result.failed > 0 && result.cleared > 0) {
        toast.warning(`Cleared ${result.cleared} segment${result.cleared !== 1 ? 's' : ''}; ${result.failed} failed`, {
          title: 'Clear Partially Completed',
          dedupeKey: 'segment-batch-clear',
        });
      } else if (result.failed > 0) {
        toast.error(`Clear all failed for ${result.failed} segment${result.failed !== 1 ? 's' : ''}`, {
          dedupeKey: 'segment-batch-clear',
        });
      } else if (result.cleared > 0) {
        toast.success(`Cleared ${result.cleared} segment${result.cleared !== 1 ? 's' : ''}`, {
          title: 'Clear Complete',
          dedupeKey: 'segment-batch-clear',
        });
      } else {
        toast.info('No segments to clear', {
          title: 'Clear All',
          dedupeKey: 'segment-batch-clear',
        });
      }
    } catch (err) {
      console.error('Clear all failed:', err);
      if (!ownsAggregate(owner, clearOperationRef)) return;
      toast.error('Clear all failed', { dedupeKey: 'segment-batch-clear' });
    } finally {
      clearInFlightRef.current = false;
      setIsClearing(false);
    }
  };

  // Get the current segment for glossary lookup
  const currentSegment = currentSegmentIndex >= 0 ? filteredSegments[currentSegmentIndex] : null;

  // Fetch glossary terms for the selected segment
  const { terms: glossaryTerms } = useGlossaryHighlight(
    currentSegment?.source,
    currentProject?.settings?.glossary_ids,
    { enabled: !!currentSegment && !!currentProject?.settings?.glossary_ids?.length }
  );

  const listRef = useRef<List<RowData>>(null);
  const attachList = useCallback((list: List<RowData> | null) => {
    listRef.current = list;
    // AutoSizer can mount the list later, without rerendering this component.
    // Child layout measurements precede ref attachment in that commit.
    list?.resetAfterIndex(0);
  }, []);
  // A new width or ordered segment set starts a new, instance-local cache
  // before children measure. Clearing it in a parent effect discarded the
  // measurements that child effects had just recorded.
  const rowHeightCache = useMemo(() => ({
    segments: filteredSegments,
    width: availableWidth,
    heights: new Map<string, number>(),
  }), [filteredSegments, availableWidth]).heights;

  // Get row height from cache or use estimate
  const getRowHeight = useCallback((index: number): number => {
    const segment = filteredSegments[index];
    if (!segment) return ESTIMATED_ROW_HEIGHT;

    const cached = rowHeightCache.get(segment.id);
    if (cached) return Math.max(cached, MIN_ROW_HEIGHT);

    // Estimate based on content length
    const sourceLength = segment.source?.length ?? 0;
    const targetLength = segment.target?.length ?? 0;
    const maxLength = Math.max(sourceLength, targetLength);

    // Rough estimate: ~50 chars per line, ~24px per line
    const estimatedLines = Math.ceil(maxLength / 50);
    return Math.max(MIN_ROW_HEIGHT, 40 + estimatedLines * 24);
  }, [filteredSegments, rowHeightCache]);

  // Measure and cache row height
  const measureRow = useCallback((index: number, height: number) => {
    const segment = filteredSegments[index];
    if (!segment) return;

    const cachedHeight = rowHeightCache.get(segment.id);
    if (cachedHeight !== height) {
      rowHeightCache.set(segment.id, height);
      // Reset list cache to re-render with new heights
      listRef.current?.resetAfterIndex(index);
    }
  }, [filteredSegments, rowHeightCache]);

  // Scroll to selected segment when it changes
  useEffect(() => {
    if (currentSegmentIndex >= 0 && listRef.current) {
      listRef.current.scrollToItem(currentSegmentIndex, 'smart');
    }
  }, [currentSegmentIndex]);

  // Reset react-window's offsets after children populate the new cache; do
  // not erase those measurements. Unmounted rows retain estimates until seen.
  useLayoutEffect(() => {
    listRef.current?.resetAfterIndex(0);
  }, [rowHeightCache]);

  const statuses = [
    { value: 'all', label: 'All Segments' },
    { value: 'untranslated', label: 'Untranslated' },
    { value: 'draft', label: 'Draft' },
    { value: 'translated', label: 'Translated' },
    { value: 'reviewed', label: 'Reviewed' },
    { value: 'approved', label: 'Approved' },
  ] as const;

  const matchTypes = [
    { value: 'all', label: 'All Matches' },
    { value: 'has_match', label: 'Has Match' },
    { value: 'no_match', label: 'No Match' },
    { value: 'exact', label: '100%+ Exact' },
    { value: 'fuzzy', label: 'Fuzzy' },
    { value: 'mt', label: 'MT' },
  ] as const;

  // Data to pass to row renderer
  const itemData: RowData = {
    segments: filteredSegments,
    currentSegmentIndex,
    selectSegment,
    measureRow,
    glossaryTerms,
    compactColumns,
  };

  return (
    <div
      ref={gridRef}
      style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        backgroundColor: 'var(--hc-bg)',
        padding: 'var(--hc-space-3)',
        minHeight: 0,
      }}
    >
      {/* Toolbar / Filter Bar. No card chrome of its own: it sits inside a
          panel that already provides a surface and a border. */}
      <div
        style={{
          display: 'flex',
          alignItems: narrowToolbar ? 'stretch' : 'center',
          justifyContent: 'space-between',
          flexDirection: narrowToolbar ? 'column' : undefined,
          paddingBottom: 'var(--hc-space-2)',
          marginBottom: 'var(--hc-space-2)',
          borderBottom: '1px solid var(--hc-border)',
          flexWrap: 'wrap',
          gap: 'var(--hc-space-2)',
          minWidth: 0,
          flexShrink: 0,
        }}
      >

        {/* Left: Filters */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--hc-space-2)', flexWrap: 'wrap', minWidth: 0, flex: narrowToolbar ? '0 0 auto' : '1 1 0', width: narrowToolbar ? '100%' : undefined }}>
          <FilterListOutlinedIcon size={20} style={{ color: 'var(--hc-primary)' }} />
          <select
            value={filterStatus}
            onChange={(e) => setFilterStatus(e.target.value as typeof filterStatus)}
            style={{
              backgroundColor: 'var(--hc-bg-subtle)',
              border: '1px solid var(--hc-border)',
              color: 'var(--hc-text)',
              fontSize: 'var(--hc-text-sm)',
              borderRadius: 'var(--hc-radius-full)',
              padding: 'var(--hc-space-1) var(--hc-space-2)',
              outline: 'none',
              cursor: 'pointer',
            }}
          >
            {statuses.map((status) => (
              <option key={status.value} value={status.value}>
                {status.label}
              </option>
            ))}
          </select>
          <select
            value={filterMatchType}
            onChange={(e) => setFilterMatchType(e.target.value as typeof filterMatchType)}
            style={{
              backgroundColor: 'var(--hc-bg-subtle)',
              border: '1px solid var(--hc-border)',
              color: 'var(--hc-text)',
              fontSize: 'var(--hc-text-sm)',
              borderRadius: 'var(--hc-radius-full)',
              padding: 'var(--hc-space-1) var(--hc-space-2)',
              outline: 'none',
              cursor: 'pointer',
            }}
          >
            {matchTypes.map((matchType) => (
              <option key={matchType.value} value={matchType.value}>
                {matchType.label}
              </option>
            ))}
          </select>

          {/* QA Filter Toggle */}
          <button
            onClick={() => {
              if (!filterQaIssues && currentProject?.id) {
                // The filter reads the freshly loaded issue set, so wait for it
                void loadQaResults(currentProject.id).then((loaded) => {
                  if (loaded) setFilterQaIssues(true);
                });
                return;
              }
              setFilterQaIssues(!filterQaIssues);
            }}
            disabled={qaLoading}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--hc-space-1)',
              padding: 'var(--hc-space-1) var(--hc-space-2)',
              fontSize: 'var(--hc-text-sm)',
              borderRadius: 'var(--hc-radius-full)',
              border: filterQaIssues ? '1px solid #f59e0b' : '1px solid var(--hc-border)',
              transition: 'all 0.15s',
              backgroundColor: filterQaIssues ? 'rgba(245, 158, 11, 0.15)' : 'var(--hc-bg-subtle)',
              color: filterQaIssues ? '#f59e0b' : 'var(--hc-text-subtle)',
              fontWeight: filterQaIssues ? 500 : 400,
              cursor: qaLoading ? 'wait' : 'pointer',
              opacity: qaLoading ? 0.5 : 1,
            }}
            title={filterQaIssues ? 'Show all segments' : 'Show only segments with QA issues'}
          >
            <ReportProblemOutlinedIcon size={18} />
            {qaLoading ? 'Checking...' : filterQaIssues ? `QA Issues (${segmentsWithQaIssues.size})` : segmentsWithQaIssues.size > 0 ? `QA (${segmentsWithQaIssues.size})` : 'QA'}
          </button>

          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--hc-space-2)',
              marginLeft: 'var(--hc-space-1)',
              borderLeft: '1px solid var(--hc-border)',
              paddingLeft: 'var(--hc-space-2)',
            }}
          >
            <span
              style={{
                fontSize: 'var(--hc-text-sm)',
                color: 'var(--hc-text-subtle)',
                whiteSpace: 'nowrap',
              }}
            >
              {filteredSegments.length} segments
            </span>
            {stats.total > 0 && (compactToolbar ? (
              <span
                style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-subtle)',
                  fontWeight: 500,
                  whiteSpace: 'nowrap',
                }}
                title={`${progressPercent}% translated`}
              >
                {stats.translated}/{stats.total}
              </span>
            ) : (
              <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                <div
                  style={{
                    width: '80px',
                    height: '6px',
                    backgroundColor: 'var(--hc-bg-subtle)',
                    borderRadius: 'var(--hc-radius-full)',
                    overflow: 'hidden',
                  }}
                >
                  <div
                    style={{
                      height: '100%',
                      backgroundColor: 'var(--hc-primary)',
                      transition: 'width 0.3s',
                      width: `${progressPercent}%`,
                    }}
                  />
                </div>
                <span
                  style={{
                    fontSize: '12px',
                    color: 'var(--hc-text-subtle)',
                    fontWeight: 500,
                  }}
                >
                  {progressPercent}%
                </span>
              </div>
            ))}
          </div>

        </div>

        {/* Search and batch actions share their own row when the dock is narrow. */}
        <div style={{ display: 'flex', alignItems: 'center', flexWrap: narrowToolbar ? 'wrap' : undefined, gap: 'var(--hc-space-2)', minWidth: 0, flex: narrowToolbar ? '1 1 auto' : '0 1 auto', width: narrowToolbar ? '100%' : undefined }}>
          {/* Batch Actions */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--hc-space-1)',
              order: 1,
              flexShrink: 0,
              marginLeft: 'var(--hc-space-1)',
              borderLeft: '1px solid var(--hc-border)',
              paddingLeft: 'var(--hc-space-2)',
            }}
          >
            <button
              onClick={handleBatchPropagate}
              disabled={isPropagating || aggregatesBlockedByUndo}
              aria-label="Propagate all identical segments"
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--hc-space-1)',
                ...(compactToolbar ? { width: '32px', height: '32px', justifyContent: 'center', padding: '8px' } : { padding: 'var(--hc-space-1) var(--hc-space-2)' }),
                fontSize: 'var(--hc-text-sm)',
                whiteSpace: 'nowrap',
                fontWeight: 500,
                color: 'var(--hc-primary)',
                backgroundColor: 'rgba(66, 133, 244, 0.1)',
                border: 'none',
                borderRadius: 'var(--hc-radius-full)',
                transition: 'all 0.15s',
                cursor: isPropagating || aggregatesBlockedByUndo ? 'not-allowed' : 'pointer',
                opacity: isPropagating || aggregatesBlockedByUndo ? 0.5 : 1,
              }}
              title="Propagate all identical segments"
            >
              <CallSplitOutlinedIcon size={16} />
              {!compactToolbar && (isPropagating ? '...' : 'Propagate')}
            </button>
            <button
              onClick={() => void handlePropagationUndo()}
              disabled={undoDisabled}
              aria-label={undoCandidate?.label ?? 'Undo propagation'}
              title={undoCandidate?.label ?? 'No propagation is available to undo'}
              style={{
                display: 'flex', alignItems: 'center', gap: 'var(--hc-space-1)',
                padding: 'var(--hc-space-1) var(--hc-space-2)', minHeight: compactToolbar ? '32px' : undefined,
                fontSize: 'var(--hc-text-sm)', whiteSpace: 'nowrap', fontWeight: 500,
                color: 'var(--hc-primary)', backgroundColor: 'rgba(66, 133, 244, 0.1)',
                border: 'none', borderRadius: 'var(--hc-radius-full)',
                cursor: undoDisabled ? 'not-allowed' : 'pointer', opacity: undoDisabled ? 0.5 : 1,
              }}
            >
              <Undo2 size={16} aria-hidden="true" />
              {isUndoing ? 'Undoing…' : undoCandidate?.kind === 'retry' ? 'Retry Undo' : 'Undo'}
            </button>
            <button
              onClick={handleConfirmAll}
              disabled={isConfirming || aggregatesBlockedByUndo}
              aria-label="Confirm all segments with translations"
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--hc-space-1)',
                ...(compactToolbar ? { width: '32px', height: '32px', justifyContent: 'center', padding: '8px' } : { padding: 'var(--hc-space-1) var(--hc-space-2)' }),
                fontSize: 'var(--hc-text-sm)',
                whiteSpace: 'nowrap',
                fontWeight: 500,
                color: '#16a34a',
                backgroundColor: 'rgba(22, 163, 74, 0.1)',
                border: 'none',
                borderRadius: 'var(--hc-radius-full)',
                transition: 'all 0.15s',
                cursor: isConfirming || aggregatesBlockedByUndo ? 'not-allowed' : 'pointer',
                opacity: isConfirming || aggregatesBlockedByUndo ? 0.5 : 1,
              }}
              title="Confirm all segments with translations"
            >
              <CheckCircleOutlineOutlinedIcon size={16} />
              {!compactToolbar && (isConfirming ? '...' : 'Confirm All')}
            </button>
            <button
              onClick={handleClearAll}
              disabled={isClearing || aggregatesBlockedByUndo}
              aria-label="Clear all translations"
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--hc-space-1)',
                ...(compactToolbar ? { width: '32px', height: '32px', justifyContent: 'center', padding: '8px' } : { padding: 'var(--hc-space-1) var(--hc-space-2)' }),
                fontSize: 'var(--hc-text-sm)',
                whiteSpace: 'nowrap',
                fontWeight: 500,
                color: '#dc2626',
                backgroundColor: 'rgba(220, 38, 38, 0.1)',
                border: 'none',
                borderRadius: 'var(--hc-radius-full)',
                transition: 'all 0.15s',
                cursor: isClearing || aggregatesBlockedByUndo ? 'not-allowed' : 'pointer',
                opacity: isClearing || aggregatesBlockedByUndo ? 0.5 : 1,
              }}
              title="Clear all translations (cannot be undone)"
            >
              <DeleteOutlineOutlinedIcon size={16} />
              {!compactToolbar && (isClearing ? '...' : 'Clear All')}
            </button>
          </div>

        {/* Right: Search */}
        <div style={{ position: 'relative', order: 0, flex: '1 1 200px', minWidth: '180px', maxWidth: narrowToolbar ? undefined : '288px' }}>
          <SearchOutlinedIcon
            size={20}
            style={{
              position: 'absolute',
              left: '16px',
              top: '50%',
              transform: 'translateY(-50%)',
              color: 'var(--hc-text-subtle)',
            }}
          />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search source or target..."
            style={{
              width: '100%',
              paddingLeft: '44px',
              paddingRight: '16px',
              paddingTop: '8px',
              paddingBottom: '8px',
              fontSize: 'var(--hc-text-sm)',
              backgroundColor: 'var(--hc-bg-subtle)',
              border: '1px solid var(--hc-border)',
              borderRadius: 'var(--hc-radius-full)',
              color: 'var(--hc-text)',
              outline: 'none',
            }}
          />
        </div>
        </div>
      </div>

      {/* Segment Table */}
      <div
        style={{
          flex: 1,
          minHeight: 0,
          backgroundColor: 'var(--hc-bg-surface)',
          borderRadius: '12px',
          boxShadow: '0 1px 3px rgba(0, 0, 0, 0.1)',
          border: '1px solid var(--hc-border)',
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        {/* Grid Header */}
        <div
          data-segment-grid-header
          style={{
            display: 'flex',
            alignItems: 'center',
            padding: `8px ${listScrollbarWidth}px 8px 0`,
            borderLeft: '4px solid transparent',
            backgroundColor: 'var(--hc-bg-subtle)',
            borderBottom: '1px solid var(--hc-border)',
            fontSize: '11px',
            fontWeight: 600,
            color: 'var(--hc-text-subtle)',
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
            flexShrink: 0,
            userSelect: 'none',
          }}
        >
          <div data-segment-column="id" style={{ width: columns.id, flexShrink: 0, textAlign: 'center' }}>ID</div>
          <div data-segment-column="status" style={{ width: columns.status, textAlign: 'center', flexShrink: 0 }}>
            {compactColumns ? <abbr title="Status" style={{ textDecoration: 'none' }}>St.</abbr> : 'Status'}
          </div>
          <div data-segment-column="source" style={{ flex: 1, minWidth: 0, padding: `0 ${columns.textPadding}px` }}>Source</div>
          <div data-segment-column="target" style={{ flex: 1, minWidth: 0, padding: `0 ${columns.textPadding}px` }}>Target</div>
          <div data-segment-column="match" style={{ width: columns.match, textAlign: 'center', flexShrink: 0 }}>Match</div>
        </div>

        {/* Virtualized Segment List */}
        <div style={{ flex: 1, minHeight: 0 }}>
          {filteredSegments.length === 0 ? (
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                height: '100%',
                color: 'var(--hc-text-subtle)',
                padding: '80px 0',
              }}
            >
              <SearchOffOutlinedIcon size={48} style={{ opacity: 0.3, marginBottom: '16px' }} />
              <p style={{ fontSize: '16px', fontWeight: 500 }}>No segments match your filter</p>
            </div>
          ) : (
            <AutoSizer>
              {({ height, width }) => (
                <List
                  ref={attachList}
                  outerRef={setListOuter}
                  height={height}
                  width={width}
                  itemCount={filteredSegments.length}
                  itemSize={getRowHeight}
                  estimatedItemSize={ESTIMATED_ROW_HEIGHT}
                  itemData={itemData}
                  overscanCount={5}
                >
                  {VirtualRow}
                </List>
              )}
            </AutoSizer>
          )}
        </div>
      </div>
    </div>
  );
}
