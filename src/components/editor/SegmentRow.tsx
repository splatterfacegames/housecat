/**
 * Segment Row Component
 * 
 * Material Design 3 styled segment row with:
 * - Status indicator with click-to-change
 * - Source text with glossary highlighting
 * - Target text with tag rendering
 * - Match percentage badge
 * - Right-click context menu for segment operations
 */

import { memo, useState, useCallback } from 'react';
import type { Segment, GlossaryEntry, SegmentStatus } from '../../types';
import { highlightTags } from './TagRenderer';
import { SourceText } from './SourceText';
import { StatusIndicator } from './StatusIndicator';
import { SegmentContextMenu, type ContextMenuPosition } from './SegmentContextMenu';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';

// MUI Icons
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import LockOpenOutlinedIcon from '@mui/icons-material/LockOpenOutlined';
import ReportProblemOutlinedIcon from '@mui/icons-material/ReportProblemOutlined';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import BookmarkIcon from '@mui/icons-material/Bookmark';
import BookmarkBorderIcon from '@mui/icons-material/BookmarkBorder';
import StickyNote2OutlinedIcon from '@mui/icons-material/StickyNote2Outlined';

interface SegmentRowProps {
  segment: Segment;
  index: number;
  displayIndex: number;
  isSelected: boolean;
  onSelect: () => void;
  /** Glossary terms to highlight in source (optional) */
  glossaryTerms?: GlossaryEntry[] | undefined;
}

export const SegmentRow = memo(function SegmentRow({ 
  segment, 
  index: _index, 
  displayIndex: _displayIndex,
  isSelected, 
  onSelect,
  glossaryTerms = [],
}: SegmentRowProps) {
  // _index and _displayIndex are available for future use
  void _index;
  void _displayIndex;
  
  const { 
    setSegmentStatus, 
    copySourceToTarget, 
    confirmSegment,
    lockSegment,
    getIdenticalSegments,
    setEditingTarget,
    selectSegmentById,
    segmentsWithQaIssues,
    isBookmarked,
    toggleBookmark,
  } = useEditorStore();
  const { openPropagationModal } = useUIStore();
  
  // Context menu state
  const [contextMenuPosition, setContextMenuPosition] = useState<ContextMenuPosition | null>(null);
  
  // Get identical segments count for this segment
  const identicalSegments = getIdenticalSegments(segment.id);
  
  // Check if this segment has QA issues
  const hasQaIssues = segmentsWithQaIssues.has(segment.id);
  
  // Check if this segment is bookmarked
  const segmentIsBookmarked = isBookmarked(segment.id);
  
  // Handle bookmark toggle
  const handleToggleBookmark = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    toggleBookmark(segment.id);
  }, [segment.id, toggleBookmark]);
  
  // Handle right-click
  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    // First select this segment
    selectSegmentById(segment.id);
    // Then show context menu
    setContextMenuPosition({ x: e.clientX, y: e.clientY });
  }, [segment.id, selectSegmentById]);
  
  // Context menu handlers
  const handleCopySource = useCallback(() => {
    selectSegmentById(segment.id).then(() => copySourceToTarget());
  }, [segment.id, selectSegmentById, copySourceToTarget]);
  
  const handlePropagate = useCallback(() => {
    selectSegmentById(segment.id).then(() => openPropagationModal());
  }, [segment.id, selectSegmentById, openPropagationModal]);
  
  const handleToggleLock = useCallback(() => {
    selectSegmentById(segment.id).then(() => lockSegment(!segment.locked));
  }, [segment.id, segment.locked, selectSegmentById, lockSegment]);
  
  const handleConfirm = useCallback(() => {
    selectSegmentById(segment.id).then(() => confirmSegment());
  }, [segment.id, selectSegmentById, confirmSegment]);
  
  const handleClearTarget = useCallback(() => {
    selectSegmentById(segment.id).then(() => setEditingTarget(''));
  }, [segment.id, selectSegmentById, setEditingTarget]);
  
  // Handle status change
  const handleStatusChange = (newStatus: SegmentStatus) => {
    setSegmentStatus(segment.id, newStatus);
  };
  
  // Check if segment has notes
  const hasNotes = segment.notes && segment.notes.length > 0;
  
  // Check if segment is repeated (has identical source elsewhere)
  const isRepeated = identicalSegments.length > 0;
  
  // Check translation status
  const hasTranslation = segment.target && segment.target.trim() !== '';
  const isUntranslated = segment.status === 'initial' && !hasTranslation;
  
  // Status background color logic (M3 colors)
  // Priority: selected > notes > locked > approved > translated > repeated > untranslated > default
  const getStatusBg = () => {
    if (isSelected) return 'bg-primary/20 dark:bg-primary/30';
    // Cyan background for segments with notes (highest priority after selection)
    if (hasNotes) return 'bg-cyan-100 dark:bg-cyan-900/30';
    if (segment.locked) return 'bg-surface-containerHigh dark:bg-surface-containerHighest opacity-75';
    if (segment.status === 'approved') return 'bg-success/10 dark:bg-success/20';
    // Yellow background for translated segments (has content)
    if (hasTranslation) return 'bg-yellow-50 dark:bg-yellow-900/20';
    // Gray background for repeated segments (same source appears elsewhere)
    if (isRepeated) return 'bg-gray-100 dark:bg-gray-800/50';
    // Violet background for untranslated segments
    if (isUntranslated) return 'bg-violet-50 dark:bg-violet-900/20';
    return 'bg-surface dark:bg-surface-container';
  };

  return (
    <>
    <div
      onClick={onSelect}
      onContextMenu={handleContextMenu}
      className={`flex group items-stretch min-h-[4rem] text-sm cursor-pointer transition-all ${
        isSelected 
          ? 'bg-primary/20 dark:bg-primary/30 border-l-4 border-l-primary' 
          : 'border-l-4 border-l-transparent hover:bg-surface-containerHigh dark:hover:bg-surface-containerHighest'
      } ${getStatusBg()}`}
    >
      {/* 1. ID Column with Lock and Bookmark Buttons */}
      <div className="w-16 shrink-0 flex items-center justify-center text-sm text-surface-onSurfaceVariant font-mono relative">
        {segment.segment_number + 1}
        {/* Bookmark button - visible on hover or when bookmarked */}
        <button
          onClick={handleToggleBookmark}
          className={`absolute left-0 top-1/2 -translate-y-1/2 p-1 rounded-full transition-all ${
            segmentIsBookmarked
              ? 'opacity-100 text-primary hover:bg-primary/10'
              : 'opacity-0 group-hover:opacity-60 hover:!opacity-100 text-surface-onSurfaceVariant hover:bg-surface-containerHighest dark:hover:bg-surface-containerLowest'
          }`}
          title={segmentIsBookmarked ? 'Remove bookmark (Ctrl+B)' : 'Add bookmark (Ctrl+B)'}
        >
          {segmentIsBookmarked ? (
            <BookmarkIcon sx={{ fontSize: 14 }} />
          ) : (
            <BookmarkBorderIcon sx={{ fontSize: 14 }} />
          )}
        </button>
        {/* Lock button - visible on hover or when locked */}
        <button
          onClick={(e) => {
            e.stopPropagation();
            handleToggleLock();
          }}
          className={`absolute right-0 top-1/2 -translate-y-1/2 p-1 rounded-full transition-all ${
            segment.locked
              ? 'opacity-100 text-warning-dark dark:text-warning-light hover:bg-warning-dark/10 dark:hover:bg-warning-light/10'
              : 'opacity-0 group-hover:opacity-60 hover:!opacity-100 text-surface-onSurfaceVariant hover:bg-surface-containerHighest dark:hover:bg-surface-containerLowest'
          }`}
          title={segment.locked ? 'Unlock segment (Ctrl+L)' : 'Lock segment (Ctrl+L)'}
        >
          {segment.locked ? (
            <LockOutlinedIcon sx={{ fontSize: 14 }} />
          ) : (
            <LockOpenOutlinedIcon sx={{ fontSize: 14 }} />
          )}
        </button>
      </div>

      {/* 2. Status Column - with click-to-change functionality and QA/Notes indicators */}
      <div className="w-12 shrink-0 flex items-center justify-center relative">
        <StatusIndicator 
          status={segment.status} 
          locked={segment.locked}
          onStatusChange={handleStatusChange}
        />
        {/* QA warning indicator */}
        {hasQaIssues && (
          <div 
            className="absolute -top-0.5 -right-0.5 text-warning"
            title="This segment has QA issues"
          >
            <ReportProblemOutlinedIcon sx={{ fontSize: 12 }} />
          </div>
        )}
        {/* Notes indicator */}
        {hasNotes && !hasQaIssues && (
          <div 
            className="absolute -top-0.5 -right-0.5 text-cyan-600 dark:text-cyan-400"
            title="This segment has notes"
          >
            <StickyNote2OutlinedIcon sx={{ fontSize: 12 }} />
          </div>
        )}
      </div>

      {/* 3. Source Column - with glossary term highlighting */}
      <div className="flex-1 px-6 py-4 relative">
        <div className="text-surface-onSurface leading-relaxed">
          <SourceText 
            text={segment.source} 
            glossaryTerms={glossaryTerms}
          />
        </div>
      </div>

      {/* 4. Target Column */}
      <div className="flex-1 px-6 py-4 relative">
        {segment.target ? (
          <div className="text-surface-onSurface leading-relaxed">
            {highlightTags(segment.target)}
          </div>
        ) : (
          <div className="text-surface-onSurfaceVariant italic">
            Click to translate...
          </div>
        )}
      </div>

      {/* 5. Match Column */}
      <div className="w-20 shrink-0 flex items-center justify-center">
        {segment.match_info && (
          <MatchBadge 
            type={segment.match_info.match_type} 
            percentage={segment.match_info.match_percentage} 
          />
        )}
      </div>
    </div>
    
    {/* Context Menu */}
    <SegmentContextMenu
      position={contextMenuPosition}
      hasTranslation={!!segment.target}
      isLocked={segment.locked}
      identicalCount={identicalSegments.length}
      onClose={() => setContextMenuPosition(null)}
      onCopySource={handleCopySource}
      onPropagate={handlePropagate}
      onToggleLock={handleToggleLock}
      onConfirm={handleConfirm}
      onClearTarget={handleClearTarget}
    />
    </>
  );
});

function MatchBadge({ type, percentage }: { type: string; percentage: number }) {
  const getColorClass = () => {
    // Context matches (102%, 101%) - darker green shades
    if (type === 'context_102') return 'bg-green-800 text-white';
    if (type === 'context_101') return 'bg-green-700 text-white';
    // 100% match
    if (percentage >= 100) return 'bg-success text-white';
    // High fuzzy (90-99%)
    if (percentage >= 90) return 'bg-amber-600 text-white';
    // Medium fuzzy (70-89%)
    if (percentage >= 70) return 'bg-amber-700 text-white';
    // MT
    if (type === 'mt') return 'bg-primary text-white';
    // Low fuzzy
    return 'bg-amber-800 text-white';
  };

  // MT badge with icon
  if (type === 'mt') {
    return (
      <span className={`inline-flex items-center gap-1 px-2 py-1 text-xs font-semibold rounded-full ${getColorClass()}`}>
        <SmartToyOutlinedIcon sx={{ fontSize: 12 }} />
        MT
      </span>
    );
  }

  return (
    <span className={`px-3 py-1 text-xs font-semibold rounded-full ${getColorClass()}`}>
      {percentage}%
    </span>
  );
}
