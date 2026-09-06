/**
 * Segment Grid Component
 *
 * Material Design 3 styled translation segment grid with virtual scrolling
 * for large file support (1000+ segments).
 *
 * Uses react-window for efficient rendering of large lists.
 */

import { useRef, useCallback, useEffect, useState } from 'react';
import { VariableSizeList as List, type ListChildComponentProps } from 'react-window';
import AutoSizer from './AutoSizer';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useGlossaryHighlight } from '../../hooks/useGlossaryHighlight';
import { SegmentRow } from './SegmentRow';
import type { Segment, GlossaryEntry } from '../../types';

// Icons
import {
  Search as SearchOutlinedIcon,
  ListFilter as FilterListOutlinedIcon,
  SearchX as SearchOffOutlinedIcon,
  GitFork as CallSplitOutlinedIcon,
  CircleCheck as CheckCircleOutlineOutlinedIcon,
  Trash2 as DeleteOutlineOutlinedIcon,
  TriangleAlert as ReportProblemOutlinedIcon,
  Languages as TranslateOutlinedIcon,
} from 'lucide-react';

import { useUIStore } from '../../stores/uiStore';

import { toast } from '../ui/Toast';

// Estimated row height (for initial render, before measurement)
const ESTIMATED_ROW_HEIGHT = 80;
// Minimum row height
const MIN_ROW_HEIGHT = 64;

interface RowData {
  segments: Segment[];
  currentSegmentIndex: number;
  selectSegment: (index: number) => void;
  measureRow: (index: number, height: number) => void;
  glossaryTerms: GlossaryEntry[];
}

/**
 * Virtual row renderer for react-window
 */
function VirtualRow({ index, style, data }: ListChildComponentProps<RowData>) {
  const { segments, currentSegmentIndex, selectSegment, measureRow, glossaryTerms } = data;
  const segment = segments[index];
  const rowRef = useRef<HTMLDivElement>(null);
  const isSelected = index === currentSegmentIndex;

  // Observe natural content height: wrapping, fonts and phase boundaries can
  // change it without changing the segment object.
  useEffect(() => {
    const row = rowRef.current;
    if (!row || !segment) return;
    const measure = () => {
      const height = Math.ceil(row.getBoundingClientRect().height);
      if (height > 0) measureRow(index, height);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(row);
    return () => observer.disconnect();
  }, [index, measureRow, segment?.source, segment?.target, segment]);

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
        />
      </div>
    </div>
  );
}

export function SegmentGrid() {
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
    confirmAllSegments,
    clearAllTargets,
  } = useEditorStore();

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

  // Handle batch propagation
  const handleBatchPropagate = async () => {
    setIsPropagating(true);
    try {
      const result = await batchPropagate();
      if (result.propagated > 0) {
        toast.success(`Propagated ${result.propagated} segment${result.propagated !== 1 ? 's' : ''}`, {
          title: 'Batch Propagation Complete',
        });
      } else {
        toast.info('No segments to propagate', {
          title: 'Batch Propagation',
        });
      }
    } catch (err) {
      console.error('Batch propagation failed:', err);
      toast.error('Batch propagation failed');
    } finally {
      setIsPropagating(false);
    }
  };

  // Handle confirm all
  const handleConfirmAll = async () => {
    setIsConfirming(true);
    try {
      const result = await confirmAllSegments();
      if (result.confirmed > 0) {
        toast.success(`Confirmed ${result.confirmed} segment${result.confirmed !== 1 ? 's' : ''}`, {
          title: 'Batch Confirm Complete',
        });
      } else {
        toast.info('No segments to confirm', {
          title: 'Batch Confirm',
        });
      }
    } catch (err) {
      console.error('Batch confirm failed:', err);
      toast.error('Batch confirm failed');
    } finally {
      setIsConfirming(false);
    }
  };

  // Handle clear all targets
  const handleClearAll = async () => {
    if (!window.confirm('Are you sure you want to clear ALL translations? This cannot be undone.')) {
      return;
    }

    setIsClearing(true);
    try {
      const result = await clearAllTargets();
      if (result.cleared > 0) {
        toast.success(`Cleared ${result.cleared} segment${result.cleared !== 1 ? 's' : ''}`, {
          title: 'Clear Complete',
        });
      } else {
        toast.info('No segments to clear', {
          title: 'Clear All',
        });
      }
    } catch (err) {
      console.error('Clear all failed:', err);
      toast.error('Clear all failed');
    } finally {
      setIsClearing(false);
    }
  };

  const { currentProject } = useProjectStore();
  const { openBatchTranslationModal } = useUIStore();

  // Get the current segment for glossary lookup
  const currentSegment = currentSegmentIndex >= 0 ? filteredSegments[currentSegmentIndex] : null;

  // Fetch glossary terms for the selected segment
  const { terms: glossaryTerms } = useGlossaryHighlight(
    currentSegment?.source,
    currentProject?.settings?.glossary_ids,
    { enabled: !!currentSegment && !!currentProject?.settings?.glossary_ids?.length }
  );

  const listRef = useRef<List<RowData>>(null);
  const rowHeightCache = useRef(new Map<string, number>()).current;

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

  // Recompute offsets when filtering/reordering. Child effects have already
  // measured current rows; clearing those heights here restores bad estimates.
  useEffect(() => {
    listRef.current?.resetAfterIndex(0);
  }, [filteredSegments]);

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
  };

  return (
    <div
      style={{
        height: '100%',
        minHeight: 0,
        display: 'flex',
        flexDirection: 'column',
        backgroundColor: 'var(--hc-bg)',
        padding: '8px',
        boxSizing: 'border-box',
      }}
    >
      {/* Toolbar / Filter Bar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'stretch',
          flexDirection: 'column',
          flexShrink: 0,
          padding: '6px',
          backgroundColor: 'var(--hc-bg-surface)',
          borderRadius: '6px',
          boxShadow: '0 1px 3px rgba(0, 0, 0, 0.1)',
          border: '1px solid var(--hc-border)',
          marginBottom: '8px',
          flexWrap: 'wrap',
          gap: '4px',
          minWidth: 0,
        }}
      >

        <div style={{ display: 'flex', alignItems: 'center', gap: '4px', flexWrap: 'wrap' }}>
        {/* Left: Filters */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '4px', flexWrap: 'wrap', minWidth: 0, flex: '0 1 auto' }}>
          <FilterListOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0, color: 'var(--hc-primary)' }} />
          <select
            aria-label="Segment status filter"
            value={filterStatus}
            onChange={(e) => setFilterStatus(e.target.value as typeof filterStatus)}
            style={{
              backgroundColor: 'var(--hc-bg-subtle)',
              border: '1px solid var(--hc-border)',
              color: 'var(--hc-text)',
              fontSize: '12px',
              borderRadius: '4px',
              padding: '4px 6px',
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
            aria-label="Match type filter"
            value={filterMatchType}
            onChange={(e) => setFilterMatchType(e.target.value as typeof filterMatchType)}
            style={{
              backgroundColor: 'var(--hc-bg-subtle)',
              border: '1px solid var(--hc-border)',
              color: 'var(--hc-text)',
              fontSize: '12px',
              borderRadius: '4px',
              padding: '4px 6px',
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
                // Load QA results when enabling filter
                loadQaResults(currentProject.id);
              }
              setFilterQaIssues(!filterQaIssues);
            }}
            disabled={qaLoading}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '4px 6px',
              fontSize: '12px',
              borderRadius: '4px',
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
            <ReportProblemOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            {qaLoading ? 'Checking...' : filterQaIssues ? `QA Issues (${segmentsWithQaIssues.size})` : segmentsWithQaIssues.size > 0 ? `QA (${segmentsWithQaIssues.size})` : 'QA'}
          </button>

        </div>
        {/* Right: Search */}
        <div style={{ position: 'relative', flex: '1 1 120px', minWidth: '120px' }}>
          <SearchOutlinedIcon aria-hidden="true"
            size={20} style={{ flexShrink: 0, position: 'absolute',
              left: '10px',
              top: '50%',
              transform: 'translateY(-50%)',
              color: 'var(--hc-text-subtle)', }}
          />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            aria-label="Search source or target"
            placeholder="Search source or target..."
            style={{
              width: '100%',
              paddingLeft: '34px',
              paddingRight: '8px',
              paddingTop: '4px',
              paddingBottom: '4px',
              fontSize: '12px',
              backgroundColor: 'var(--hc-bg-subtle)',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              color: 'var(--hc-text)',
              outline: 'none',
            }}
          />
        </div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: '4px', flexWrap: 'wrap' }}>
          {/* Batch Actions */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              flexWrap: 'wrap',
              marginLeft: 0,
              borderLeft: 'none',
              paddingLeft: 0,
            }}
          >
            <button
              onClick={() => openBatchTranslationModal()}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 6px',
                fontSize: '12px',
                fontWeight: 500,
                color: '#8b5cf6',
                backgroundColor: 'rgba(139, 92, 246, 0.1)',
                border: 'none',
                borderRadius: '4px',
                transition: 'all 0.15s',
                whiteSpace: 'nowrap',
                cursor: 'pointer',
              }}
              title="Batch translate with MT"
            >
              <TranslateOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
              Batch MT
            </button>
            <button
              onClick={handleBatchPropagate}
              disabled={isPropagating}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 6px',
                fontSize: '12px',
                fontWeight: 500,
                color: 'var(--hc-primary)',
                backgroundColor: 'rgba(66, 133, 244, 0.1)',
                border: 'none',
                borderRadius: '4px',
                transition: 'all 0.15s',
                whiteSpace: 'nowrap',
                cursor: isPropagating ? 'not-allowed' : 'pointer',
                opacity: isPropagating ? 0.5 : 1,
              }}
              title="Propagate all identical segments"
            >
              <CallSplitOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
              {isPropagating ? '...' : 'Propagate'}
            </button>
            <button
              onClick={handleConfirmAll}
              disabled={isConfirming}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 6px',
                fontSize: '12px',
                fontWeight: 500,
                color: '#16a34a',
                backgroundColor: 'rgba(22, 163, 74, 0.1)',
                border: 'none',
                borderRadius: '4px',
                transition: 'all 0.15s',
                whiteSpace: 'nowrap',
                cursor: isConfirming ? 'not-allowed' : 'pointer',
                opacity: isConfirming ? 0.5 : 1,
              }}
              title="Confirm all segments with translations"
            >
              <CheckCircleOutlineOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
              {isConfirming ? '...' : 'Confirm All'}
            </button>
            <button
              onClick={handleClearAll}
              disabled={isClearing}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 6px',
                fontSize: '12px',
                fontWeight: 500,
                color: '#dc2626',
                backgroundColor: 'rgba(220, 38, 38, 0.1)',
                border: 'none',
                borderRadius: '4px',
                transition: 'all 0.15s',
                whiteSpace: 'nowrap',
                cursor: isClearing ? 'not-allowed' : 'pointer',
                opacity: isClearing ? 0.5 : 1,
              }}
              title="Clear all translations (cannot be undone)"
            >
              <DeleteOutlineOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
              {isClearing ? '...' : 'Clear All'}
            </button>
          </div>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              marginLeft: 0,
              borderLeft: 'none',
              paddingLeft: 0,
            }}
          >
            <span
              style={{
                fontSize: '12px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              {filteredSegments.length} segments
            </span>
            {stats.total > 0 && (
              <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
                <div
                  style={{
                    width: '40px',
                    height: '6px',
                    backgroundColor: 'var(--hc-bg-subtle)',
                    borderRadius: '4px',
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
            )}
          </div>

        </div>
      </div>

      {/* Segment Table */}
      <div
        style={{
          flex: 1,
          minHeight: 0,
          backgroundColor: 'var(--hc-bg-surface)',
          borderRadius: '6px',
          boxShadow: '0 1px 3px rgba(0, 0, 0, 0.1)',
          border: '1px solid var(--hc-border)',
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        {/* Grid Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            padding: '8px 0',
            paddingLeft: '4px', // Match row's 4px border-left
            paddingRight: '8px', // Account for scrollbar width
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
          <div style={{ width: '88px', flexShrink: 0, textAlign: 'left', padding: '0 8px 0 20px', borderRight: '1px solid var(--hc-border)' }}>ID</div>
          <div style={{ width: '56px', textAlign: 'center', flexShrink: 0, borderRight: '1px solid var(--hc-border)' }}>Status</div>
          <div style={{ flex: 1, padding: '0 16px', textAlign: 'left', borderRight: '1px solid var(--hc-border)' }}>Source</div>
          <div style={{ flex: 1, padding: '0 16px', textAlign: 'left', borderRight: '1px solid var(--hc-border)' }}>Target</div>
          <div style={{ width: '64px', textAlign: 'center', flexShrink: 0, borderRight: '1px solid var(--hc-border)' }}>Match</div>
          <div style={{ width: '40px', flexShrink: 0 }}></div>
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
                padding: '12px',
                gap: '8px',
                overflowY: 'auto',
              }}
            >
              <SearchOffOutlinedIcon aria-hidden="true" size={24} style={{ flexShrink: 0, opacity: 0.6 }} />
              <p role="status" style={{ fontSize: '14px', fontWeight: 500 }}>No segments match your filters or search</p>
              <button className="btn btn-secondary" onClick={() => {
                setSearchQuery('');
                setFilterStatus('all');
                setFilterMatchType('all');
                setFilterQaIssues(false);
              }}>Reset filters and search</button>
            </div>
          ) : (
            <AutoSizer>
              {({ height, width }) => (
                <List
                  ref={listRef}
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
