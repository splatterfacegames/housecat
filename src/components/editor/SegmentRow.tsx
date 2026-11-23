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

import { memo, useState, useCallback, useId } from 'react';
import type { Segment, GlossaryTermHit, SegmentStatus } from '../../types';
import { highlightTags } from './TagRenderer';
import { SourceText } from './SourceText';
import { StatusIndicator } from './StatusIndicator';
import { SEGMENT_GRID_COLUMNS } from './segmentGridLayout';
import { SegmentContextMenu, type ContextMenuPosition } from './SegmentContextMenu';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import { useCharacterStore } from '../../stores/characterStore';
import { isUntranslated } from '../../lib/segmentStatus';
import { Bookmark as BookmarkBorderIcon, Bookmark as BookmarkIcon, LockOpen as LockOpenOutlinedIcon, Lock as LockOutlinedIcon, TriangleAlert as ReportProblemOutlinedIcon, Bot as SmartToyOutlinedIcon, StickyNote as StickyNote2OutlinedIcon } from 'lucide-react';

// MUI Icons

interface SegmentRowProps {
  segment: Segment;
  index: number;
  displayIndex: number;
  isSelected: boolean;
  onSelect: () => void;
  compactColumns?: boolean;
  /** Glossary terms to highlight in source (optional) */
  glossaryHits?: GlossaryTermHit[] | undefined;
}

export const SegmentRow = memo(function SegmentRow({
  segment,
  index: _index,
  displayIndex: _displayIndex,
  isSelected,
  onSelect,
  compactColumns = false,
  glossaryHits = [],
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
  const { openPropagationModal, setCurrentView } = useUIStore();
  const { speakers, cards, selectCard } = useCharacterStore();
  // Mirror the backend's `speaker_from_resname`: first comma part, trimmed,
  // braces stripped — the same form `list_project_speakers` keys mappings on.
  const speaker = ((segment.metadata?.properties?.speaker || segment.metadata?.properties?.character || segment.metadata?.resname || '').split(',')[0]?.trim().replace(/^\{+|\}+$/g, '').trim() ?? '');
  const speakerMapping = speaker ? speakers.find((item) => item.project_id === segment.project_id && item.speaker === speaker) : undefined;
  const speakerCard = speakerMapping?.card_id ? cards.find((card) => card.id === speakerMapping.card_id) : undefined;

  const openSpeakerCard = useCallback(async () => {
    if (!speakerCard) return;
    // Leaving the editor must not lose an in-flight edit — same rule the
    // 'Navigate' workspace actions follow.
    if (!await useEditorStore.getState().saveSegment()) return;
    if (useEditorStore.getState().isDirty) return;
    setCurrentView('characters');
    void selectCard(speakerCard.id);
  }, [speakerCard, setCurrentView, selectCard]);

  const speakerChipFace = (
    <>
      <span style={{ width: '16px', height: '16px', display: 'inline-flex', alignItems: 'center', justifyContent: 'center', borderRadius: '50%', backgroundColor: 'var(--hc-primary)', color: 'white', fontSize: '9px' }}>{(speakerCard?.data.name || speaker).slice(0, 1).toUpperCase()}</span>
      {speakerCard?.data.name || speaker}
    </>
  );

  // Context menu state
  const [contextMenuPosition, setContextMenuPosition] = useState<ContextMenuPosition | null>(null);

  // Hover state for buttons
  const [isHovered, setIsHovered] = useState(false);
  const [hasFocusWithin, setHasFocusWithin] = useState(false);
  const segmentLabelId = useId();
  const segmentLabel = segment.metadata?.original_id || segment.metadata?.resname ||
    String(Number.isFinite(segment.segment_number) ? segment.segment_number + 1 : '—');
  const columns = SEGMENT_GRID_COLUMNS[compactColumns ? 'compact' : 'wide'];
  const controlsVisible = isHovered || hasFocusWithin || isSelected;

  // Get identical segments count for this segment
  const identicalSegments = getIdenticalSegments(segment.id, { projectId: segment.project_id, fileId: segment.file_id });

  // Check if this segment has QA issues
  const hasQaIssues = segmentsWithQaIssues.has(`${segment.project_id}\u0000${segment.file_id}\u0000${segment.id}`);

  // Check if this segment is bookmarked
  const segmentIsBookmarked = isBookmarked(segment.id, { projectId: segment.project_id, fileId: segment.file_id });

  // Handle bookmark toggle
  const handleToggleBookmark = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    toggleBookmark(segment.id, { projectId: segment.project_id, fileId: segment.file_id });
  }, [segment.id, segment.project_id, segment.file_id, toggleBookmark]);

  // Handle right-click
  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    // First select this segment
    void selectSegmentById(segment.id, { projectId: segment.project_id, fileId: segment.file_id }).then(selected => {
      if (selected) setContextMenuPosition({ x: e.clientX, y: e.clientY });
    });
  }, [segment.id, segment.project_id, segment.file_id, selectSegmentById]);

  // Context menu handlers
  const handleCopySource = useCallback(() => {
    void selectSegmentById(segment.id, { projectId: segment.project_id, fileId: segment.file_id }).then(selected => {
      if (selected) copySourceToTarget();
    });
  }, [segment.id, segment.project_id, segment.file_id, selectSegmentById, copySourceToTarget]);

  const handlePropagate = useCallback(() => {
    void selectSegmentById(segment.id, { projectId: segment.project_id, fileId: segment.file_id }).then(selected => {
      if (selected) openPropagationModal();
    });
  }, [segment.id, segment.project_id, segment.file_id, selectSegmentById, openPropagationModal]);

  const handleToggleLock = useCallback(() => {
    void selectSegmentById(segment.id, { projectId: segment.project_id, fileId: segment.file_id }).then(selected => {
      if (selected) void lockSegment(!segment.locked);
    });
  }, [segment.id, segment.project_id, segment.file_id, segment.locked, selectSegmentById, lockSegment]);

  const handleConfirm = useCallback(() => {
    void selectSegmentById(segment.id, { projectId: segment.project_id, fileId: segment.file_id }).then(selected => {
      if (selected) void confirmSegment();
    });
  }, [segment.id, segment.project_id, segment.file_id, selectSegmentById, confirmSegment]);

  const handleClearTarget = useCallback(() => {
    void selectSegmentById(segment.id, { projectId: segment.project_id, fileId: segment.file_id }).then(selected => {
      if (selected) setEditingTarget('');
    });
  }, [segment.id, segment.project_id, segment.file_id, selectSegmentById, setEditingTarget]);

  // Handle status change
  const handleStatusChange = (newStatus: SegmentStatus) => {
    setSegmentStatus(segment.id, newStatus, { projectId: segment.project_id, fileId: segment.file_id });
  };

  // Check if segment has notes
  const hasNotes = segment.notes && segment.notes.length > 0;

  // Check if segment is repeated (has identical source elsewhere)
  const isRepeated = identicalSegments.length > 0;

  // Check translation status
  const hasTranslation = segment.target && segment.target.trim() !== '';
  const untranslated = isUntranslated(segment);

  // Status background color logic (M3 colors)
  // Priority: selected > notes > locked > approved > translated > repeated > untranslated > default
  const getStatusBg = (): React.CSSProperties => {
    if (isSelected) return { backgroundColor: 'rgba(66, 133, 244, 0.2)' };
    // Cyan background for segments with notes (highest priority after selection)
    if (hasNotes) return { backgroundColor: 'rgba(6, 182, 212, 0.15)' };
    if (segment.locked) return { backgroundColor: 'var(--hc-bg-subtle)', opacity: 0.75 };
    if (segment.status === 'approved') return { backgroundColor: 'rgba(34, 197, 94, 0.1)' };
    // Yellow background for translated segments (has content)
    if (hasTranslation) return { backgroundColor: 'rgba(234, 179, 8, 0.1)' };
    // Gray background for repeated segments (same source appears elsewhere)
    if (isRepeated) return { backgroundColor: 'rgba(107, 114, 128, 0.1)' };
    // Violet background for untranslated segments
    if (untranslated) return { backgroundColor: 'rgba(139, 92, 246, 0.1)' };
    return { backgroundColor: 'var(--hc-bg-surface)' };
  };

  return (
    <>
    <div
      onClick={onSelect}
      onContextMenu={handleContextMenu}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      onFocusCapture={() => setHasFocusWithin(true)}
      onBlurCapture={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setHasFocusWithin(false);
      }}
      style={{
        display: 'flex',
        alignItems: 'stretch',
        minHeight: '56px',
        fontSize: '14px',
        cursor: 'pointer',
        transition: 'all 0.15s',
        borderLeft: isSelected ? '4px solid var(--hc-primary)' : '4px solid transparent',
        ...getStatusBg(),
        ...(isHovered && !isSelected ? { backgroundColor: 'var(--hc-bg-hover)' } : {}),
      }}
    >
      {/* 1. ID Column with Lock and Bookmark Buttons */}
      <div
        data-segment-column="id"
        style={{
          width: columns.id,
          flexShrink: 0,
          display: 'grid',
          gridTemplateColumns: compactColumns ? '32px 32px' : '32px minmax(0, 1fr) 32px',
          gridTemplateRows: compactColumns ? 'auto 32px' : 'auto',
          alignItems: 'center',
          alignContent: 'center',
          justifyContent: 'center',
          fontSize: '11px',
          color: 'var(--hc-text-subtle)',
          fontFamily: 'monospace',
          padding: compactColumns ? '3px 0' : 0,
        }}
      >
        <span
          id={segmentLabelId}
          title={segmentLabel}
          style={{ gridColumn: compactColumns ? '1 / -1' : '2', gridRow: 1,
            minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis',
            whiteSpace: 'nowrap', textAlign: 'center' }}
        >
          {segmentLabel}
        </span>
        {/* The full label remains available to both keyboard controls. */}
        <button
          onClick={handleToggleBookmark}
          aria-label={segmentIsBookmarked ? 'Remove bookmark' : 'Add bookmark'}
          aria-describedby={segmentLabelId}
          style={{
            gridColumn: 1,
            gridRow: compactColumns ? 2 : 1,
            width: '32px',
            height: '32px',
            padding: '9px',
            borderRadius: '9999px',
            border: 'none',
            backgroundColor: 'transparent',
            cursor: 'pointer',
            transition: 'all 0.15s',
            opacity: segmentIsBookmarked ? 1 : (controlsVisible ? 0.6 : 0),
            color: segmentIsBookmarked ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
          }}
          title={segmentIsBookmarked ? 'Remove bookmark (Ctrl+B)' : 'Add bookmark (Ctrl+B)'}
        >
          {segmentIsBookmarked ? (
            <BookmarkIcon size={14} />
          ) : (
            <BookmarkBorderIcon size={14} />
          )}
        </button>
        {/* Lock button - visible on hover or when locked */}
        <button
          onClick={(e) => {
            e.stopPropagation();
            handleToggleLock();
          }}
          aria-label={segment.locked ? 'Unlock segment' : 'Lock segment'}
          aria-describedby={segmentLabelId}
          style={{
            gridColumn: compactColumns ? 2 : 3,
            gridRow: compactColumns ? 2 : 1,
            width: '32px',
            height: '32px',
            padding: '9px',
            borderRadius: '9999px',
            border: 'none',
            backgroundColor: 'transparent',
            cursor: 'pointer',
            transition: 'all 0.15s',
            opacity: segment.locked ? 1 : (controlsVisible ? 0.6 : 0),
            color: segment.locked ? '#d97706' : 'var(--hc-text-subtle)',
          }}
          title={segment.locked ? 'Unlock segment (Ctrl+L)' : 'Lock segment (Ctrl+L)'}
        >
          {segment.locked ? (
            <LockOutlinedIcon size={14} />
          ) : (
            <LockOpenOutlinedIcon size={14} />
          )}
        </button>
      </div>

      {/* 2. Status Column - with click-to-change functionality and QA/Notes indicators */}
      <div
        data-segment-column="status"
        style={{
          width: columns.status,
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          position: 'relative',
        }}
      >
        <StatusIndicator
          status={segment.status}
          locked={segment.locked}
          onStatusChange={handleStatusChange}
        />
        {/* QA warning indicator */}
        {hasQaIssues && (
          <div
            style={{
              position: 'absolute',
              top: 0,
              right: 0,
              pointerEvents: 'none',
              color: '#f59e0b',
            }}
            title="This segment has QA issues"
          >
            <ReportProblemOutlinedIcon size={12} />
          </div>
        )}
        {/* Notes indicator */}
        {hasNotes && !hasQaIssues && (
          <div
            style={{
              position: 'absolute',
              top: 0,
              right: 0,
              pointerEvents: 'none',
              color: '#06b6d4',
            }}
            title="This segment has notes"
          >
            <StickyNote2OutlinedIcon size={12} />
          </div>
        )}
      </div>

      {/* 3. Source Column - with glossary term highlighting */}
      <div
        data-segment-column="source"
        style={{
          flex: 1,
          minWidth: 0,
          padding: `10px ${columns.textPadding}px`,
          position: 'relative',
          overflow: 'hidden',
        }}
      >
        {speaker && (speakerCard ? (
          <button
            type="button"
            onClick={(event) => {
              event.stopPropagation();
              void openSpeakerCard();
            }}
            aria-label={`Open character card: ${speakerCard.data.name}`}
            title={`Open character card: ${speakerCard.data.name}`}
            style={{ display: 'inline-flex', alignItems: 'center', gap: '5px', marginBottom: '8px', padding: '3px 8px', borderRadius: '999px', backgroundColor: 'var(--hc-bg-hover)', color: 'var(--hc-text-subtle)', fontSize: '11px', fontWeight: 500, fontFamily: 'inherit', border: 'none', cursor: 'pointer' }}
          >
            {speakerChipFace}
          </button>
        ) : (
          <div
            title="No character card linked"
            style={{ display: 'inline-flex', alignItems: 'center', gap: '5px', marginBottom: '8px', padding: '3px 8px', borderRadius: '999px', backgroundColor: 'var(--hc-bg-hover)', color: 'var(--hc-text-subtle)', fontSize: '11px', fontWeight: 500 }}
          >
            {speakerChipFace}
          </div>
        ))}
        <div
          style={{
            color: 'var(--hc-text)',
            lineHeight: 1.625,
            wordBreak: 'break-word',
            overflowWrap: 'break-word',
          }}
        >
          <SourceText
            text={segment.source}
            glossaryHits={glossaryHits}
          />
        </div>
      </div>

      {/* 4. Target Column */}
      <div
        data-segment-column="target"
        style={{
          flex: 1,
          minWidth: 0,
          padding: `10px ${columns.textPadding}px`,
          position: 'relative',
          overflow: 'hidden',
        }}
      >
        {segment.target ? (
          <div
            style={{
              color: 'var(--hc-text)',
              lineHeight: 1.625,
              wordBreak: 'break-word',
              overflowWrap: 'break-word',
            }}
          >
            {highlightTags(segment.target)}
          </div>
        ) : segment.target_present ? (
          // Present with no text: the translator chose an empty line. It is
          // distinguishable from a segment nobody has translated yet.
          <div
            data-target-presence="present-empty"
            title="Intentionally empty translation"
            style={{
              color: 'var(--hc-text-subtle)',
              fontStyle: 'italic',
            }}
          >
            (empty)
          </div>
        ) : (
          <div
            style={{
              color: 'var(--hc-text-subtle)',
              fontStyle: 'italic',
            }}
          >
            Click to translate...
          </div>
        )}
      </div>

      {/* 5. Match Column */}
      <div
        data-segment-column="match"
        style={{
          width: columns.match,
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
        }}
      >
        {segment.match_info && (
          <MatchBadge
            type={segment.match_info.match_type}
            percentage={segment.match_info.match_percentage}
            compact={compactColumns}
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

function MatchBadge({ type, percentage, compact }: { type: string; percentage: number; compact: boolean }) {
  const getColorStyle = (): React.CSSProperties => {
    // Context matches (102%, 101%) - darker green shades
    if (type === 'context_102') return { backgroundColor: '#166534', color: 'white' };
    if (type === 'context_101') return { backgroundColor: '#15803d', color: 'white' };
    // 100% match
    if (percentage >= 100) return { backgroundColor: '#16a34a', color: 'white' };
    // High fuzzy (90-99%)
    if (percentage >= 90) return { backgroundColor: '#d97706', color: 'white' };
    // Medium fuzzy (70-89%)
    if (percentage >= 70) return { backgroundColor: '#b45309', color: 'white' };
    // MT
    if (type === 'mt') return { backgroundColor: 'var(--hc-primary)', color: 'white' };
    // Low fuzzy
    return { backgroundColor: '#92400e', color: 'white' };
  };

  // MT badge with icon
  if (type === 'mt') {
    return (
      <span
        data-match-badge
        title="Machine translation"
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: '4px',
          padding: compact ? '4px' : '4px 8px',
          fontSize: '12px',
          fontWeight: 600,
          borderRadius: '9999px',
          ...getColorStyle(),
        }}
      >
        <SmartToyOutlinedIcon size={12} />
        MT
      </span>
    );
  }

  return (
    <span
      data-match-badge
      title={`${percentage}% match`}
      style={{
        padding: compact ? '4px' : '4px 12px',
        maxWidth: '100%',
        overflowWrap: 'anywhere',
        fontSize: '12px',
        fontWeight: 600,
        borderRadius: '9999px',
        ...getColorStyle(),
      }}
    >
      {percentage}%
    </span>
  );
}
