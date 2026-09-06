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
import { SpeakerChip } from './SpeakerChip';
import { PhaseBoundaryRow } from './PhaseBoundaryRow';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import { isUntranslated } from '../../lib/segmentStatus';
import { useHistoryStore } from '../../stores/historyStore';
import { useVoiceStore } from '../../stores/voiceStore';
import { toast } from '../ui/Toast';
import type { BoundaryStatus } from '../../types/voice';

// Icons
import {
  Lock as LockOutlinedIcon,
  LockOpen as LockOpenOutlinedIcon,
  TriangleAlert as ReportProblemOutlinedIcon,
  Bot as SmartToyOutlinedIcon,
  Bookmark as BookmarkIcon,
  Bookmark as BookmarkBorderIcon,
  StickyNote as StickyNote2OutlinedIcon,
  History as HistoryOutlinedIcon,
  MicOff as VoiceOverOffOutlinedIcon,
} from 'lucide-react';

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
  const { openPropagationModal, openBatchTranslationModal, openPhaseBoundaryModal } = useUIStore();
  const { openPanel: openHistoryPanel } = useHistoryStore();

  // Voice model: the phase boundaries that start at this exact segment, plus
  // the lookups the divider needs to name them. Boundaries are indexed by
  // (file, effective ordinal) so this is a single map read per row.
  const boundaryIndex = useVoiceStore((s) => s.boundaryIndex);
  const charactersById = useVoiceStore((s) => s.charactersById);
  const phasesById = useVoiceStore((s) => s.phasesById);
  const isMarkingBoundary = useVoiceStore((s) => s.isMarking);
  const confirmBoundary = useVoiceStore((s) => s.confirmBoundary);
  const clearBoundary = useVoiceStore((s) => s.clearBoundary);

  const boundariesHere = boundaryIndex[`${segment.file_id}:${segment.segment_number}`];

  // Context menu state
  const [contextMenuPosition, setContextMenuPosition] = useState<ContextMenuPosition | null>(null);

  // Hover state for buttons
  const [isHovered, setIsHovered] = useState(false);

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

  const handleBatchTranslate = useCallback(() => {
    openBatchTranslationModal([segment.id]);
  }, [segment.id, openBatchTranslationModal]);

  // Select first, then open: the dialog anchors to the *current* segment, and
  // that must be the one whose menu was used.
  const handleMarkPhaseBoundary = useCallback(() => {
    selectSegmentById(segment.id).then(() => openPhaseBoundaryModal());
  }, [segment.id, selectSegmentById, openPhaseBoundaryModal]);

  const handleConfirmBoundary = useCallback((status: BoundaryStatus) => {
    confirmBoundary(status)
      .then((result) => {
        toast.success(
          `Confirmed. ${result.segments_restamped} segment${result.segments_restamped === 1 ? '' : 's'} restamped.`,
          { title: 'Boundary confirmed' }
        );
      })
      .catch((err: unknown) => {
        toast.error(err instanceof Error ? err.message : 'Failed to confirm boundary');
      });
  }, [confirmBoundary]);

  const handleClearBoundary = useCallback((status: BoundaryStatus) => {
    if (!window.confirm('Remove this phase boundary? The affected segments will be restamped.')) {
      return;
    }
    clearBoundary(status.boundary.id, status.boundary.file_id)
      .then(() => toast.success('Phase boundary removed'))
      .catch((err: unknown) => {
        toast.error(err instanceof Error ? err.message : 'Failed to remove boundary');
      });
  }, [clearBoundary]);

  // Handle opening history panel
  const handleOpenHistory = useCallback((e: React.MouseEvent) => {
    e.stopPropagation();
    openHistoryPanel(segment.id);
  }, [segment.id, openHistoryPanel]);

  // Handle status change
  const handleStatusChange = (newStatus: SegmentStatus) => {
    setSegmentStatus(segment.id, newStatus);
  };

  // Check if segment has notes
  const hasNotes = segment.notes && segment.notes.length > 0;

  // Whether there is anything to say about who speaks this line.
  const hasSpeakerInfo = !!(segment.speaker_raw?.trim() || segment.speaker_id);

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
    {/* Phase boundary dividers, drawn immediately above the segment the phase
        starts at. A boundary is only ever rendered where the backend says it
        takes effect; the grid never infers one. */}
    {boundariesHere?.map((status) => (
      <PhaseBoundaryRow
        key={status.boundary.id}
        status={status}
        characterName={charactersById[status.boundary.character_id]?.name ?? null}
        phase={phasesById[status.boundary.phase_id] ?? null}
        onConfirm={handleConfirmBoundary}
        onClear={handleClearBoundary}
        busy={isMarkingBoundary}
      />
    ))}

    <div
      onClick={onSelect}
      onContextMenu={handleContextMenu}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      style={{
        display: 'flex',
        alignItems: 'stretch',
        minHeight: '64px',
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
        style={{
          width: '88px',
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'flex-start',
          fontSize: '11px',
          color: 'var(--hc-text-subtle)',
          fontFamily: 'monospace',
          position: 'relative',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
          padding: '0 8px 0 20px',
          borderRight: isSelected ? '1px solid rgba(66, 133, 244, 0.4)' : '1px solid var(--hc-border)',
        }}
        title={segment.metadata?.original_id || segment.metadata?.resname || String(segment.segment_number + 1)}
      >
        {segment.metadata?.original_id || segment.metadata?.resname || (Number.isFinite(segment.segment_number) ? segment.segment_number + 1 : '—')}
        {/* Bookmark button - visible on hover or when bookmarked */}
        <button
          onClick={handleToggleBookmark}
          style={{
            position: 'absolute',
            left: 0,
            top: '50%',
            transform: 'translateY(-50%)',
            padding: '4px',
            borderRadius: '9999px',
            border: 'none',
            backgroundColor: 'transparent',
            cursor: 'pointer',
            transition: 'all 0.15s',
            opacity: segmentIsBookmarked ? 1 : (isHovered ? 0.6 : 0),
            color: segmentIsBookmarked ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
          }}
          title={segmentIsBookmarked ? 'Remove bookmark (Ctrl+B)' : 'Add bookmark (Ctrl+B)'}
        >
          {segmentIsBookmarked ? (
            <BookmarkIcon fill="currentColor" aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
          ) : (
            <BookmarkBorderIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
          )}
        </button>
        {/* Lock button - visible on hover or when locked */}
        <button
          onClick={(e) => {
            e.stopPropagation();
            handleToggleLock();
          }}
          style={{
            position: 'absolute',
            right: 0,
            top: '50%',
            transform: 'translateY(-50%)',
            padding: '4px',
            borderRadius: '9999px',
            border: 'none',
            backgroundColor: 'transparent',
            cursor: 'pointer',
            transition: 'all 0.15s',
            opacity: segment.locked ? 1 : (isHovered ? 0.6 : 0),
            color: segment.locked ? '#d97706' : 'var(--hc-text-subtle)',
          }}
          title={segment.locked ? 'Unlock segment (Ctrl+L)' : 'Lock segment (Ctrl+L)'}
        >
          {segment.locked ? (
            <LockOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
          ) : (
            <LockOpenOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
          )}
        </button>
      </div>

      {/* 2. Status Column - with click-to-change functionality and QA/Notes indicators */}
      <div
        style={{
          width: '56px',
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          position: 'relative',
          borderRight: isSelected ? '1px solid rgba(66, 133, 244, 0.4)' : '1px solid var(--hc-border)',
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
              top: '-2px',
              right: '-2px',
              color: '#f59e0b',
            }}
            title="This segment has QA issues"
          >
            <ReportProblemOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
          </div>
        )}
        {/* Notes indicator */}
        {hasNotes && !hasQaIssues && (
          <div
            style={{
              position: 'absolute',
              top: '-2px',
              right: '-2px',
              color: '#06b6d4',
            }}
            title="This segment has notes"
          >
            <StickyNote2OutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
          </div>
        )}
      </div>

      {/* 3. Source Column - with glossary term highlighting */}
      <div
        style={{
          flex: 1,
          minWidth: 0,
          padding: '12px 16px',
          position: 'relative',
          overflow: 'hidden',
          textAlign: 'left',
          borderRight: isSelected ? '1px solid rgba(66, 133, 244, 0.4)' : '1px solid var(--hc-border)',
        }}
      >
        {/* Who is speaking. Absent attribution costs no vertical space, so
            files with no speaker convention look exactly as they did before. */}
        {hasSpeakerInfo && (
          <div style={{ marginBottom: '4px', display: 'flex' }}>
            <SpeakerChip segment={segment} />
          </div>
        )}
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
            glossaryTerms={glossaryTerms}
          />
        </div>
      </div>

      {/* 4. Target Column */}
      <div
        style={{
          flex: 1,
          minWidth: 0,
          padding: '12px 16px',
          position: 'relative',
          overflow: 'hidden',
          textAlign: 'left',
          borderRight: isSelected ? '1px solid rgba(66, 133, 244, 0.4)' : '1px solid var(--hc-border)',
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
        style={{
          width: '64px',
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          borderRight: isSelected ? '1px solid rgba(66, 133, 244, 0.4)' : '1px solid var(--hc-border)',
        }}
      >
        {segment.match_info && (
          <MatchBadge
            type={segment.match_info.match_type}
            percentage={segment.match_info.match_percentage}
          />
        )}
      </div>

      {/* 6. History Button Column */}
      <div
        style={{
          width: '40px',
          flexShrink: 0,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
        }}
      >
        <button
          onClick={handleOpenHistory}
          style={{
            padding: '6px',
            borderRadius: '9999px',
            border: 'none',
            backgroundColor: 'transparent',
            color: 'var(--hc-text-subtle)',
            cursor: 'pointer',
            transition: 'all 0.15s',
            opacity: isHovered ? 0.8 : 0,
          }}
          title="View revision history"
        >
          <HistoryOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
        </button>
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
      onBatchTranslate={handleBatchTranslate}
      onMarkPhaseBoundary={handleMarkPhaseBoundary}
    />
    </>
  );
});

function MatchBadge({ type, percentage }: { type: string; percentage: number }) {
  const getColorStyle = (): React.CSSProperties => {
    // Context matches (102%, 101%) - darker green shades
    if (type === 'context_102') return { backgroundColor: '#166534', color: 'white' };
    if (type === 'context_101') return { backgroundColor: '#15803d', color: 'white' };
    // Out-of-voice exact: the words match, the voice does not. Deliberately
    // not green — a translator must never read this as a safe 100%. Burnt
    // orange is distinct from both the green exact tiers and the amber fuzzy
    // tiers, and carries white text in either theme.
    if (type === 'exact_out_of_voice') {
      return { backgroundColor: '#c2410c', color: 'white' };
    }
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

  // Out-of-voice exact match: demoted, not dropped. The score shown is the
  // demoted one; the tooltip carries the reason.
  if (type === 'exact_out_of_voice') {
    return (
      <span
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: '3px',
          padding: '4px 8px',
          fontSize: '12px',
          fontWeight: 600,
          borderRadius: '9999px',
          ...getColorStyle(),
        }}
        title="100% text match, wrong phase — this match is out of voice and will never auto-apply"
      >
        <VoiceOverOffOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
        {percentage}%
      </span>
    );
  }

  // MT badge with icon
  if (type === 'mt') {
    return (
      <span
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: '4px',
          padding: '4px 8px',
          fontSize: '12px',
          fontWeight: 600,
          borderRadius: '9999px',
          ...getColorStyle(),
        }}
      >
        <SmartToyOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
        MT
      </span>
    );
  }

  return (
    <span
      style={{
        padding: '4px 12px',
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
