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

// MUI Icons
import SearchOutlinedIcon from '@mui/icons-material/SearchOutlined';
import FilterListOutlinedIcon from '@mui/icons-material/FilterListOutlined';
import SearchOffOutlinedIcon from '@mui/icons-material/SearchOffOutlined';
import CallSplitOutlinedIcon from '@mui/icons-material/CallSplitOutlined';
import CheckCircleOutlineOutlinedIcon from '@mui/icons-material/CheckCircleOutlineOutlined';
import DeleteOutlineOutlinedIcon from '@mui/icons-material/DeleteOutlineOutlined';
import ReportProblemOutlinedIcon from '@mui/icons-material/ReportProblemOutlined';

import { toast } from '../ui/Toast';

// Estimated row height (for initial render, before measurement)
const ESTIMATED_ROW_HEIGHT = 80;
// Minimum row height
const MIN_ROW_HEIGHT = 64;

// Row height cache for measured heights
const rowHeightCache = new Map<string, number>();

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

  // Measure row after render
  useEffect(() => {
    if (rowRef.current && segment) {
      const height = rowRef.current.getBoundingClientRect().height;
      if (height > 0) {
        measureRow(index, height);
      }
    }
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
  
  // Get the current segment for glossary lookup
  const currentSegment = currentSegmentIndex >= 0 ? filteredSegments[currentSegmentIndex] : null;
  
  // Fetch glossary terms for the selected segment
  const { terms: glossaryTerms } = useGlossaryHighlight(
    currentSegment?.source,
    currentProject?.settings?.glossary_ids,
    { enabled: !!currentSegment && !!currentProject?.settings?.glossary_ids?.length }
  );

  const listRef = useRef<List<RowData>>(null);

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
  }, [filteredSegments]);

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
  }, [filteredSegments]);

  // Scroll to selected segment when it changes
  useEffect(() => {
    if (currentSegmentIndex >= 0 && listRef.current) {
      listRef.current.scrollToItem(currentSegmentIndex, 'smart');
    }
  }, [currentSegmentIndex]);

  // Reset height cache when segments change
  useEffect(() => {
    rowHeightCache.clear();
    listRef.current?.resetAfterIndex(0);
  }, [filteredSegments]);

  const statuses = [
    { value: 'all', label: 'All Segments' },
    { value: 'initial', label: 'Untranslated' },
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
    <div className="h-full flex flex-col bg-surface-container dark:bg-surface-containerLowest p-6">
      {/* Toolbar / Filter Bar */}
      <div className="flex items-center justify-between px-5 py-3.5 bg-surface dark:bg-surface-container rounded-full shadow-sm border border-outline-variant mb-5">
        
        {/* Left: Filters */}
        <div className="flex items-center gap-3">
          <FilterListOutlinedIcon sx={{ fontSize: 22 }} className="text-primary" />
          <select
            value={filterStatus}
            onChange={(e) => setFilterStatus(e.target.value as typeof filterStatus)}
            className="bg-surface-containerHigh dark:bg-surface-containerHighest border border-outline-variant text-surface-onSurface text-sm rounded-full px-4 py-2 focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 transition-all cursor-pointer"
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
            className="bg-surface-containerHigh dark:bg-surface-containerHighest border border-outline-variant text-surface-onSurface text-sm rounded-full px-4 py-2 focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 transition-all cursor-pointer"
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
            className={`flex items-center gap-1.5 px-3 py-2 text-sm rounded-full border transition-all ${
              filterQaIssues
                ? 'bg-warning/15 border-warning text-warning font-medium'
                : 'bg-surface-containerHigh dark:bg-surface-containerHighest border-outline-variant text-surface-onSurfaceVariant hover:border-warning hover:text-warning'
            } ${qaLoading ? 'opacity-50 cursor-wait' : 'cursor-pointer'}`}
            title={filterQaIssues ? 'Show all segments' : 'Show only segments with QA issues'}
          >
            <ReportProblemOutlinedIcon sx={{ fontSize: 18 }} />
            {qaLoading ? 'Checking...' : filterQaIssues ? `QA Issues (${segmentsWithQaIssues.size})` : segmentsWithQaIssues.size > 0 ? `QA (${segmentsWithQaIssues.size})` : 'QA'}
          </button>
          
          <div className="flex items-center gap-3 ml-2 border-l border-outline-variant pl-4">
            <span className="text-sm text-surface-onSurfaceVariant">
              {filteredSegments.length} segments
            </span>
            {stats.total > 0 && (
              <div className="flex items-center gap-2">
                <div className="w-20 h-1.5 bg-surface-containerHighest rounded-full overflow-hidden">
                  <div 
                    className="h-full bg-primary transition-all duration-300"
                    style={{ width: `${progressPercent}%` }}
                  />
                </div>
                <span className="text-xs text-surface-onSurfaceVariant font-medium">
                  {progressPercent}%
                </span>
              </div>
            )}
          </div>
          
          {/* Batch Actions */}
          <div className="flex items-center gap-1 ml-4 border-l border-outline-variant pl-4">
            <button
              onClick={handleBatchPropagate}
              disabled={isPropagating}
              className="flex items-center gap-1 px-2.5 py-1.5 text-xs font-medium text-primary bg-primary/10 hover:bg-primary/20 rounded-full transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
              title="Propagate all identical segments"
            >
              <CallSplitOutlinedIcon sx={{ fontSize: 16 }} />
              {isPropagating ? '...' : 'Propagate'}
            </button>
            <button
              onClick={handleConfirmAll}
              disabled={isConfirming}
              className="flex items-center gap-1 px-2.5 py-1.5 text-xs font-medium text-success bg-success/10 hover:bg-success/20 rounded-full transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
              title="Confirm all segments with translations"
            >
              <CheckCircleOutlineOutlinedIcon sx={{ fontSize: 16 }} />
              {isConfirming ? '...' : 'Confirm All'}
            </button>
            <button
              onClick={handleClearAll}
              disabled={isClearing}
              className="flex items-center gap-1 px-2.5 py-1.5 text-xs font-medium text-error bg-error/10 hover:bg-error/20 rounded-full transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
              title="Clear all translations (cannot be undone)"
            >
              <DeleteOutlineOutlinedIcon sx={{ fontSize: 16 }} />
              {isClearing ? '...' : 'Clear All'}
            </button>
          </div>
        </div>

        {/* Right: Search */}
        <div className="relative w-72">
          <SearchOutlinedIcon sx={{ fontSize: 20 }} className="absolute left-4 top-1/2 -translate-y-1/2 text-surface-onSurfaceVariant" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search source or target..."
            className="w-full pl-11 pr-4 py-2.5 text-sm bg-surface-containerHigh dark:bg-surface-containerHighest border border-outline-variant rounded-full text-surface-onSurface placeholder-surface-onSurfaceVariant focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20 transition-all"
          />
        </div>
      </div>

      {/* Segment Table */}
      <div className="flex-1 bg-surface dark:bg-surface-container rounded-3xl shadow-sm border border-outline-variant overflow-hidden flex flex-col">
        {/* Grid Header */}
        <div className="flex items-center px-6 py-3.5 bg-surface-container dark:bg-surface-containerHigh border-b border-outline-variant text-xs font-semibold text-surface-onSurfaceVariant uppercase tracking-wider shrink-0 select-none">
          <div className="w-16 text-center shrink-0">#</div>
          <div className="w-12 text-center shrink-0">Status</div>
          <div className="flex-1 px-6">Source</div>
          <div className="flex-1 px-6">Target</div>
          <div className="w-20 text-center shrink-0">Match</div>
        </div>

        {/* Virtualized Segment List */}
        <div className="flex-1">
          {filteredSegments.length === 0 ? (
            <div className="flex flex-col items-center justify-center h-full text-surface-onSurfaceVariant py-20">
              <SearchOffOutlinedIcon sx={{ fontSize: 48, opacity: 0.3 }} className="mb-4" />
              <p className="text-base font-medium">No segments match your filter</p>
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
                  className="divide-y divide-outline-variant"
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
