/**
 * Segment History Panel
 *
 * A slide-out panel showing revision history for the selected segment.
 * Features:
 * - Timeline view with revision cards
 * - Source type badges (human/mt/tm/refinement/propagation)
 * - Click to view full text
 * - Select two revisions to see diff
 * - Restore to previous revision
 */

import { memo, useCallback } from 'react';
import { useHistoryStore } from '../../stores/historyStore';
import { useEditorStore } from '../../stores/editorStore';
import type { SegmentRevision, RevisionSourceType } from '../../types';

// Icons
import {
  X as CloseIcon,
  History as HistoryIcon,
  UserRound as PersonOutlineIcon,
  Bot as SmartToyOutlinedIcon,
  Database as StorageOutlinedIcon,
  WandSparkles as AutoFixHighOutlinedIcon,
  Network as AccountTreeOutlinedIcon,
  ArrowLeftRight as CompareArrowsIcon,
  History as RestoreIcon,
  CircleCheck as CheckCircleOutlineIcon,
  Circle as RadioButtonUncheckedIcon,
} from 'lucide-react';

/** Format a date string to relative time (e.g., "5 minutes ago") */
function formatRelativeTime(dateString: string): string {
  const date = new Date(dateString);
  const now = new Date();
  const diffMs = now.getTime() - date.getTime();
  const diffSeconds = Math.floor(diffMs / 1000);
  const diffMinutes = Math.floor(diffSeconds / 60);
  const diffHours = Math.floor(diffMinutes / 60);
  const diffDays = Math.floor(diffHours / 24);

  if (diffSeconds < 60) {
    return 'Just now';
  } else if (diffMinutes < 60) {
    return `${diffMinutes} minute${diffMinutes !== 1 ? 's' : ''} ago`;
  } else if (diffHours < 24) {
    return `${diffHours} hour${diffHours !== 1 ? 's' : ''} ago`;
  } else if (diffDays < 7) {
    return `${diffDays} day${diffDays !== 1 ? 's' : ''} ago`;
  } else {
    return date.toLocaleDateString();
  }
}

/** Get icon and color for source type */
function getSourceTypeConfig(sourceType: RevisionSourceType): {
  icon: React.ReactNode;
  label: string;
  bgColor: string;
  textColor: string;
} {
  switch (sourceType) {
    case 'human':
      return {
        icon: <PersonOutlineIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />,
        label: 'Human',
        bgColor: 'var(--hc-green-100)',
        textColor: 'var(--hc-green-700)',
      };
    case 'mt':
      return {
        icon: <SmartToyOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />,
        label: 'MT',
        bgColor: 'var(--hc-purple-100)',
        textColor: 'var(--hc-purple-700)',
      };
    case 'tm':
      return {
        icon: <StorageOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />,
        label: 'TM',
        bgColor: 'var(--hc-blue-100)',
        textColor: 'var(--hc-blue-900)',
      };
    case 'refinement':
      return {
        icon: <AutoFixHighOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />,
        label: 'Refinement',
        bgColor: 'var(--hc-yellow-100)',
        textColor: 'var(--hc-yellow-700)',
      };
    case 'propagation':
      return {
        icon: <AccountTreeOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />,
        label: 'Propagation',
        bgColor: 'var(--hc-teal-100)',
        textColor: '#0e7490',
      };
    default:
      return {
        icon: <HistoryIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />,
        label: sourceType,
        bgColor: 'var(--hc-n40)',
        textColor: 'var(--hc-n500)',
      };
  }
}

/** Source type badge component */
const SourceTypeBadge = memo(function SourceTypeBadge({
  sourceType,
}: {
  sourceType: RevisionSourceType;
}) {
  const config = getSourceTypeConfig(sourceType);

  return (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: '4px',
        padding: '2px 6px',
        fontSize: '11px',
        fontWeight: 600,
        borderRadius: '9999px',
        backgroundColor: config.bgColor,
        color: config.textColor,
        textTransform: 'uppercase',
        letterSpacing: '0.02em',
      }}
    >
      {config.icon}
      {config.label}
    </span>
  );
});

/** Single revision card in the timeline */
const RevisionCard = memo(function RevisionCard({
  revision,
  isSelected,
  isSelectedA,
  isSelectedB,
  onSelect,
  onSelectForDiff,
  onRestore,
}: {
  revision: SegmentRevision;
  isSelected: boolean;
  isSelectedA: boolean;
  isSelectedB: boolean;
  onSelect: () => void;
  onSelectForDiff: (slot: 'A' | 'B') => void;
  onRestore: () => void;
}) {
  const previewText =
    revision.targetText.length > 100
      ? revision.targetText.substring(0, 100) + '...'
      : revision.targetText;

  return (
    <div
      style={{
        position: 'relative',
        paddingLeft: '24px',
        marginBottom: '16px',
      }}
    >
      {/* Timeline dot */}
      <div
        style={{
          position: 'absolute',
          left: '0',
          top: '8px',
          width: '12px',
          height: '12px',
          borderRadius: '50%',
          backgroundColor: isSelected ? 'var(--hc-primary)' : 'var(--hc-n50)',
          border: '2px solid var(--hc-bg-card)',
          boxShadow: '0 0 0 2px var(--hc-n40)',
        }}
      />

      {/* Timeline line */}
      <div
        style={{
          position: 'absolute',
          left: '5px',
          top: '24px',
          width: '2px',
          height: 'calc(100% + 4px)',
          backgroundColor: 'var(--hc-n40)',
        }}
      />

      {/* Card */}
      <div
        onClick={onSelect}
        style={{
          padding: '12px',
          backgroundColor: isSelected ? 'var(--hc-bg-selected)' : 'var(--hc-bg-card)',
          border: `1px solid ${isSelected ? 'var(--hc-primary)' : 'var(--hc-border)'}`,
          borderRadius: 'var(--hc-radius-md)',
          cursor: 'pointer',
          transition: 'all 0.15s',
        }}
      >
        {/* Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginBottom: '8px',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            <span
              style={{
                fontSize: '13px',
                fontWeight: 600,
                color: 'var(--hc-text)',
              }}
            >
              v{revision.version}
            </span>
            <SourceTypeBadge sourceType={revision.sourceType} />
          </div>
          <span
            style={{
              fontSize: '11px',
              color: 'var(--hc-text-subtle)',
            }}
          >
            {formatRelativeTime(revision.createdAt)}
          </span>
        </div>

        {/* Character card name if present */}
        {revision.characterCardName && (
          <div
            style={{
              fontSize: '11px',
              color: 'var(--hc-purple-500)',
              marginBottom: '6px',
            }}
          >
            via {revision.characterCardName}
          </div>
        )}

        {/* Target text preview */}
        <div
          style={{
            fontSize: '13px',
            color: 'var(--hc-text)',
            lineHeight: 1.5,
            marginBottom: revision.notes ? '8px' : '0',
            wordBreak: 'break-word',
          }}
        >
          {previewText}
        </div>

        {/* Notes if present */}
        {revision.notes && (
          <div
            style={{
              fontSize: '11px',
              color: 'var(--hc-text-subtle)',
              fontStyle: 'italic',
              paddingTop: '8px',
              borderTop: '1px solid var(--hc-border)',
            }}
          >
            {revision.notes}
          </div>
        )}

        {/* Action buttons */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            marginTop: '10px',
            paddingTop: '10px',
            borderTop: '1px solid var(--hc-border)',
          }}
        >
          {/* Diff selection buttons */}
          <button
            onClick={(e) => {
              e.stopPropagation();
              onSelectForDiff('A');
            }}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '4px 8px',
              fontSize: '11px',
              border: 'none',
              borderRadius: 'var(--hc-radius-sm)',
              backgroundColor: isSelectedA ? 'var(--hc-primary)' : 'var(--hc-n30)',
              color: isSelectedA ? 'white' : 'var(--hc-text-subtle)',
              cursor: 'pointer',
              transition: 'all 0.15s',
            }}
            title="Select as comparison base"
          >
            {isSelectedA ? (
              <CheckCircleOutlineIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
            ) : (
              <RadioButtonUncheckedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
            )}
            A
          </button>
          <button
            onClick={(e) => {
              e.stopPropagation();
              onSelectForDiff('B');
            }}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '4px 8px',
              fontSize: '11px',
              border: 'none',
              borderRadius: 'var(--hc-radius-sm)',
              backgroundColor: isSelectedB ? 'var(--hc-primary)' : 'var(--hc-n30)',
              color: isSelectedB ? 'white' : 'var(--hc-text-subtle)',
              cursor: 'pointer',
              transition: 'all 0.15s',
            }}
            title="Select for comparison"
          >
            {isSelectedB ? (
              <CheckCircleOutlineIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
            ) : (
              <RadioButtonUncheckedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
            )}
            B
          </button>

          <div style={{ flex: 1 }} />

          {/* Restore button */}
          <button
            onClick={(e) => {
              e.stopPropagation();
              onRestore();
            }}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '4px 8px',
              fontSize: '11px',
              border: 'none',
              borderRadius: 'var(--hc-radius-sm)',
              backgroundColor: 'transparent',
              color: 'var(--hc-text-subtle)',
              cursor: 'pointer',
              transition: 'all 0.15s',
            }}
            title="Restore this version"
          >
            <RestoreIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
            Restore
          </button>
        </div>
      </div>
    </div>
  );
});

/** Diff view component */
const DiffView = memo(function DiffView() {
  const { selectedRevisionA, selectedRevisionB, revisionDiff, isDiffLoading } = useHistoryStore();

  if (!selectedRevisionA || !selectedRevisionB) {
    return (
      <div
        style={{
          padding: '16px',
          textAlign: 'center',
          color: 'var(--hc-text-subtle)',
          fontSize: '13px',
        }}
      >
        <CompareArrowsIcon aria-hidden="true" size={32} style={{ flexShrink: 0, opacity: 0.5, marginBottom: '8px' }} />
        <div>Select two revisions to compare</div>
        <div style={{ fontSize: '11px', marginTop: '4px' }}>
          Click A and B buttons on revision cards
        </div>
      </div>
    );
  }

  if (isDiffLoading) {
    return (
      <div
        style={{
          padding: '16px',
          textAlign: 'center',
          color: 'var(--hc-text-subtle)',
        }}
      >
        Computing diff...
      </div>
    );
  }

  return (
    <div style={{ padding: '12px' }}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: '8px',
          marginBottom: '12px',
          fontSize: '12px',
          color: 'var(--hc-text-subtle)',
        }}
      >
        <span style={{ fontWeight: 600 }}>v{selectedRevisionA.version}</span>
        <CompareArrowsIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
        <span style={{ fontWeight: 600 }}>v{selectedRevisionB.version}</span>
      </div>

      {/* Diff display */}
      {revisionDiff && (
        <div
          style={{
            fontFamily: 'var(--hc-font-mono)',
            fontSize: '12px',
            lineHeight: 1.6,
            backgroundColor: 'var(--hc-n10)',
            borderRadius: 'var(--hc-radius-sm)',
            padding: '12px',
            overflow: 'auto',
          }}
        >
          {/* Deletions */}
          {revisionDiff.deletions.length > 0 && (
            <div style={{ marginBottom: '8px' }}>
              <div
                style={{
                  color: 'var(--hc-red-700)',
                  backgroundColor: 'var(--hc-red-100)',
                  padding: '4px 8px',
                  borderRadius: 'var(--hc-radius-sm)',
                }}
              >
                - {selectedRevisionA.targetText}
              </div>
            </div>
          )}

          {/* Additions */}
          {revisionDiff.additions.length > 0 && (
            <div>
              <div
                style={{
                  color: 'var(--hc-green-700)',
                  backgroundColor: 'var(--hc-green-100)',
                  padding: '4px 8px',
                  borderRadius: 'var(--hc-radius-sm)',
                }}
              >
                + {selectedRevisionB.targetText}
              </div>
            </div>
          )}

          {/* Show both if no changes detected */}
          {revisionDiff.additions.length === 0 && revisionDiff.deletions.length === 0 && (
            <div style={{ color: 'var(--hc-text-subtle)' }}>
              No text differences detected
            </div>
          )}
        </div>
      )}
    </div>
  );
});

/** Main history panel component */
export const SegmentHistoryPanel = memo(function SegmentHistoryPanel() {
  const {
    selectedSegmentHistory,
    isLoading,
    error,
    isPanelOpen,
    selectedRevisionA,
    selectedRevisionB,
    viewingRevision,
    closePanel,
    selectRevisionForDiff,
    clearDiffSelection,
    viewRevisionDetail,
    restoreRevision,
  } = useHistoryStore();

  const { setEditingTarget, currentSegment } = useEditorStore();

  const handleRestore = useCallback(
    async (revisionId: string) => {
      const revision = selectedSegmentHistory.find((r) => r.id === revisionId);
      if (!revision) return;

      // Update the editor with the restored text
      setEditingTarget(revision.targetText);

      // Create a new revision in the backend
      await restoreRevision(revisionId);
    },
    [selectedSegmentHistory, setEditingTarget, restoreRevision]
  );

  if (!isPanelOpen) {
    return null;
  }

  return (
    <div
      style={{
        position: 'fixed',
        top: 0,
        right: 0,
        bottom: 0,
        width: '400px',
        backgroundColor: 'var(--hc-bg-card)',
        borderLeft: '1px solid var(--hc-border)',
        boxShadow: 'var(--hc-shadow-xl)',
        zIndex: 1000,
        display: 'flex',
        flexDirection: 'column',
        animation: 'slideInRight 0.2s ease-out',
      }}
    >
      {/* Header */}
      <div
        style={{
          flexShrink: 0,
          padding: '16px',
          borderBottom: '1px solid var(--hc-border)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          backgroundColor: 'var(--hc-bg-subtle)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <HistoryIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-text-subtle)' }} />
          <span
            style={{
              fontSize: '16px',
              fontWeight: 600,
              color: 'var(--hc-text)',
            }}
          >
            Revision History
          </span>
          {currentSegment && (
            <span
              style={{
                fontSize: '12px',
                color: 'var(--hc-text-subtle)',
                fontFamily: 'monospace',
              }}
            >
              #{currentSegment.segment_number + 1}
            </span>
          )}
        </div>
        <button
          onClick={closePanel}
          style={{
            padding: '6px',
            borderRadius: '9999px',
            border: 'none',
            backgroundColor: 'transparent',
            color: 'var(--hc-text-subtle)',
            cursor: 'pointer',
            transition: 'all 0.15s',
          }}
          title="Close panel"
        >
          <CloseIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
        </button>
      </div>

      {/* Content */}
      <div
        style={{
          flex: 1,
          minHeight: 0,
          overflowY: 'auto',
          padding: '16px',
        }}
      >
        {isLoading && (
          <div
            style={{
              textAlign: 'center',
              padding: '32px',
              color: 'var(--hc-text-subtle)',
            }}
          >
            Loading history...
          </div>
        )}

        {error && (
          <div
            style={{
              padding: '12px',
              backgroundColor: 'var(--hc-red-100)',
              color: 'var(--hc-red-700)',
              borderRadius: 'var(--hc-radius-md)',
              fontSize: '13px',
            }}
          >
            {error}
          </div>
        )}

        {!isLoading && !error && selectedSegmentHistory.length === 0 && (
          <div
            style={{
              textAlign: 'center',
              padding: '32px',
              color: 'var(--hc-text-subtle)',
            }}
          >
            <HistoryIcon aria-hidden="true" size={48} style={{ flexShrink: 0, opacity: 0.3, marginBottom: '12px' }} />
            <div style={{ fontSize: '14px' }}>No revision history</div>
            <div style={{ fontSize: '12px', marginTop: '4px' }}>
              History will appear as you make changes
            </div>
          </div>
        )}

        {!isLoading && !error && selectedSegmentHistory.length > 0 && (
          <div>
            {/* Clear diff selection button */}
            {(selectedRevisionA || selectedRevisionB) && (
              <button
                onClick={clearDiffSelection}
                style={{
                  width: '100%',
                  padding: '8px',
                  marginBottom: '16px',
                  fontSize: '12px',
                  border: '1px dashed var(--hc-border)',
                  borderRadius: 'var(--hc-radius-sm)',
                  backgroundColor: 'transparent',
                  color: 'var(--hc-text-subtle)',
                  cursor: 'pointer',
                }}
              >
                Clear comparison selection
              </button>
            )}

            {/* Timeline */}
            <div style={{ position: 'relative' }}>
              {selectedSegmentHistory.map((revision) => (
                <RevisionCard
                  key={revision.id}
                  revision={revision}
                  isSelected={viewingRevision?.id === revision.id}
                  isSelectedA={selectedRevisionA?.id === revision.id}
                  isSelectedB={selectedRevisionB?.id === revision.id}
                  onSelect={() => viewRevisionDetail(revision)}
                  onSelectForDiff={(slot) => selectRevisionForDiff(revision, slot)}
                  onRestore={() => handleRestore(revision.id)}
                />
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Diff view footer */}
      {(selectedRevisionA || selectedRevisionB) && (
        <div
          style={{
            flexShrink: 0,
            borderTop: '1px solid var(--hc-border)',
            backgroundColor: 'var(--hc-bg-subtle)',
            maxHeight: '200px',
            overflowY: 'auto',
          }}
        >
          <DiffView />
        </div>
      )}

      {/* Animation keyframes */}
      <style>{`
        @keyframes slideInRight {
          from {
            transform: translateX(100%);
          }
          to {
            transform: translateX(0);
          }
        }
      `}</style>
    </div>
  );
});

export default SegmentHistoryPanel;
