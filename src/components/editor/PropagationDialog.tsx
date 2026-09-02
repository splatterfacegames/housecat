/**
 * Propagation Dialog Component
 *
 * Confirmation dialog for propagating translations to identical segments.
 * Shows a preview of which segments will receive the translation.
 */

import { useState, useMemo, useRef, useLayoutEffect, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { toast } from '../ui/Toast';
import type { Segment } from '../../types';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';

interface PropagationDialogProps {
  /** Whether the dialog is open */
  isOpen: boolean;
  /** Callback when dialog should close */
  onClose: () => void;
  /** The source segment being propagated from */
  sourceSegment: Segment | null;
  /** List of identical segments that can receive the translation */
  identicalSegments: Segment[];
}

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
};

const sourcePreviewStyle: CSSProperties = {
  padding: '16px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '8px',
  border: '1px solid var(--hc-border)',
};

const sourceHeaderStyle: CSSProperties = {
  fontSize: '12px',
  fontWeight: 500,
  color: 'var(--hc-text-muted)',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
  marginBottom: '8px',
};

const sourceTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
  marginBottom: '8px',
};

const translationTextStyle: CSSProperties = {
  color: 'var(--hc-primary)',
};

const infoRowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  fontSize: '14px',
};

const infoTextStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
};

const selectAllButtonStyle: CSSProperties = {
  background: 'none',
  border: 'none',
  color: 'var(--hc-primary)',
  fontWeight: 500,
  cursor: 'pointer',
  padding: 0,
  fontSize: '14px',
};

const segmentListStyle: CSSProperties = {
  maxHeight: '256px',
  overflowY: 'auto',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
};

const segmentItemStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'flex-start',
  gap: '12px',
  padding: '12px',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
  borderBottom: '1px solid var(--hc-border)',
};

const segmentItemSelectedStyle: CSSProperties = {
  ...segmentItemStyle,
  backgroundColor: 'var(--hc-primary-subtle)',
};

const checkboxContainerStyle: CSSProperties = {
  paddingTop: '2px',
};

const segmentInfoStyle: CSSProperties = {
  flex: 1,
  minWidth: 0,
};

const segmentHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  marginBottom: '4px',
};

const segmentNumberStyle: CSSProperties = {
  fontSize: '12px',
  fontFamily: 'monospace',
  color: 'var(--hc-text-muted)',
};

const badgeStyle: CSSProperties = {
  fontSize: '12px',
  padding: '2px 6px',
  borderRadius: '4px',
};

const warningBadgeStyle: CSSProperties = {
  ...badgeStyle,
  backgroundColor: 'rgba(245, 158, 11, 0.1)',
  color: '#d97706',
};

const errorBadgeStyle: CSSProperties = {
  ...badgeStyle,
  backgroundColor: 'rgba(239, 68, 68, 0.1)',
  color: '#dc2626',
};

const currentTranslationStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  whiteSpace: 'nowrap',
};

const warningBoxStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'flex-start',
  gap: '8px',
  padding: '12px',
  backgroundColor: 'rgba(245, 158, 11, 0.1)',
  borderRadius: '8px',
  fontSize: '14px',
  color: '#92400e',
};

const warningIconStyle: CSSProperties = {
  width: '20px',
  height: '20px',
  flexShrink: 0,
  marginTop: '2px',
};

const cancelButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '8px',
  backgroundColor: 'var(--hc-bg-secondary)',
  color: 'var(--hc-text)',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const propagateButtonStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '8px',
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const disabledStyle: CSSProperties = {
  opacity: 0.5,
  cursor: 'not-allowed',
};

const spinnerStyle: CSSProperties = {
  width: '16px',
  height: '16px',
  animation: 'spin 1s linear infinite',
};

/**
 * Checkbox icon for selection state
 */
function CheckboxIcon({ checked }: { checked: boolean }) {
  if (checked) {
    return (
      <svg style={{ width: '20px', height: '20px', color: 'var(--hc-primary)' }} fill="currentColor" viewBox="0 0 20 20">
        <path
          fillRule="evenodd"
          d="M16.707 5.293a1 1 0 010 1.414l-8 8a1 1 0 01-1.414 0l-4-4a1 1 0 011.414-1.414L8 12.586l7.293-7.293a1 1 0 011.414 0z"
          clipRule="evenodd"
        />
      </svg>
    );
  }
  return (
    <svg style={{ width: '20px', height: '20px', color: '#9ca3af' }} fill="none" viewBox="0 0 24 24" stroke="currentColor">
      <rect x="3" y="3" width="18" height="18" rx="2" strokeWidth="2" />
    </svg>
  );
}

/**
 * Propagation Dialog
 */
export function PropagationDialog({
  isOpen,
  onClose,
  sourceSegment,
  identicalSegments,
}: PropagationDialogProps) {
  const { propagateTranslation, undoLastPropagation, selectionOwnerToken } = useEditorStore();
  const { getProjectSessionToken } = useProjectStore();
  const operationRef = useRef(0);
  // Toast actions outlive the dialog.  Keep their validity separate from the
  // dialog-open epoch, while replacing it whenever a new propagation starts.
  const undoRecordRef = useRef<number | null>(null);
  const isOpenRef = useRef(isOpen);
  const previousOpenRef = useRef(isOpen);
  isOpenRef.current = isOpen;
  useLayoutEffect(() => {
    if (previousOpenRef.current && !isOpen) {
      operationRef.current += 1;
      setLoading(false);
    }
    previousOpenRef.current = isOpen;
    isOpenRef.current = isOpen;
  }, [isOpen]);

  const beginOperation = () => {
    const operationToken = ++operationRef.current;
    undoRecordRef.current = null;
    return {
      operationToken,
      projectId: sourceSegment?.project_id ?? null,
      fileId: sourceSegment?.file_id ?? null,
      scopeFileId: useProjectStore.getState().currentFile?.id ?? null,
      sessionToken: getProjectSessionToken(),
      selectionOwnerToken,
    };
  };
  const ownsOperation = (owner: ReturnType<typeof beginOperation>) => {
    const projectState = useProjectStore.getState();
    const editorState = useEditorStore.getState();
    return isOpenRef.current &&
      owner.operationToken === operationRef.current &&
      owner.projectId !== null &&
      projectState.currentProject?.id === owner.projectId &&
      projectState.getProjectSessionToken() === owner.sessionToken &&
      (owner.scopeFileId === null
        ? projectState.currentFile === null
        : projectState.currentFile?.id === owner.scopeFileId && projectState.currentFile?.id === owner.fileId) &&
      editorState.selectionOwnerToken === owner.selectionOwnerToken;
  };
  const ownsUndo = (owner: ReturnType<typeof beginOperation>) => {
    const projectState = useProjectStore.getState();
    return undoRecordRef.current === owner.operationToken &&
      owner.projectId !== null &&
      projectState.currentProject?.id === owner.projectId &&
      projectState.getProjectSessionToken() === owner.sessionToken &&
      // Project-wide propagation remains undoable after navigating into one
      // of its files; file-scoped propagation stays pinned to that file.
      (owner.scopeFileId === null ? true : projectState.currentFile?.id === owner.scopeFileId);
  };

  // Track which segments are selected for propagation
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(false);
  const [selectAll, setSelectAll] = useState(true);

  // Reset selection when dialog opens
  useMemo(() => {
    if (isOpen) {
      setSelectedIds(new Set(identicalSegments.map(s => s.id)));
      setSelectAll(true);
    }
  }, [isOpen, identicalSegments]);

  // Toggle a single segment
  const toggleSegment = (id: string) => {
    setSelectedIds(prev => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      // Update selectAll state
      setSelectAll(next.size === identicalSegments.length);
      return next;
    });
  };

  // Toggle all segments
  const toggleAll = () => {
    if (selectAll) {
      setSelectedIds(new Set());
    } else {
      setSelectedIds(new Set(identicalSegments.map(s => s.id)));
    }
    setSelectAll(!selectAll);
  };

  // Handle propagation
  const handlePropagate = async () => {
    if (!sourceSegment || selectedIds.size === 0) return;

    const owner = beginOperation();
    setLoading(true);
    try {
      const result = await propagateTranslation(sourceSegment.id, Array.from(selectedIds));
      if (!ownsOperation(owner)) return;
      undoRecordRef.current = owner.operationToken;
      onClose();

      // Show one aggregate result with an undo action only for successful targets.
      const failed = result.failed ?? 0;
      const notify = failed > 0
        ? result.count > 0 ? toast.warning : toast.error
        : toast.success;
      notify(
        failed > 0
          ? `${result.count} propagated; ${failed} failed`
          : `Propagated to ${result.count} segment${result.count !== 1 ? 's' : ''}`,
        {
        title: failed > 0
          ? result.count > 0 ? 'Translation Partially Propagated' : 'Propagation Failed'
          : 'Translation Propagated',
          duration: 8000,
        dedupeKey: 'segment-propagation',
        ...(result.count > 0 ? { action: {
            label: 'Undo',
            onClick: () => {
              if (!ownsUndo(owner)) return;
            undoLastPropagation(result).catch(err => {
              console.error('Undo failed:', err);
              if (!ownsUndo(owner)) return;
              toast.error('Failed to undo propagation', { dedupeKey: 'segment-propagation-undo' });
            });
          },
        } } : {}),
      });
    } catch (err) {
      console.error('Propagation failed:', err);
      if (!ownsOperation(owner)) return;
      toast.error('Failed to propagate translation', { dedupeKey: 'segment-propagation' });
    } finally {
      if (owner.operationToken === operationRef.current) setLoading(false);
    }
  };

  // Guard clause
  if (!sourceSegment) return null;

  const selectedCount = selectedIds.size;
  const totalCount = identicalSegments.length;
  const hasExistingTranslations = identicalSegments.some(s => s.target);

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Propagate Translation"
      size="lg"
      footer={
        <>
          <button
            type="button"
            onClick={onClose}
            disabled={loading}
            style={loading ? { ...cancelButtonStyle, ...disabledStyle } : cancelButtonStyle}
            onMouseEnter={(e) => {
              if (!loading) {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
              }
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
            }}
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={handlePropagate}
            disabled={loading || selectedCount === 0}
            style={(loading || selectedCount === 0) ? { ...propagateButtonStyle, ...disabledStyle } : propagateButtonStyle}
            onMouseEnter={(e) => {
              if (!loading && selectedCount > 0) {
                e.currentTarget.style.opacity = '0.9';
              }
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.opacity = (loading || selectedCount === 0) ? '0.5' : '1';
            }}
          >
            {loading && (
              <svg
                style={spinnerStyle}
                xmlns="http://www.w3.org/2000/svg"
                fill="none"
                viewBox="0 0 24 24"
              >
                <circle
                  style={{ opacity: 0.25 }}
                  cx="12"
                  cy="12"
                  r="10"
                  stroke="currentColor"
                  strokeWidth="4"
                />
                <path
                  style={{ opacity: 0.75 }}
                  fill="currentColor"
                  d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                />
              </svg>
            )}
            Propagate to {selectedCount} segment{selectedCount !== 1 ? 's' : ''}
          </button>
        </>
      }
    >
      <div style={containerStyle}>
        {/* Source segment preview */}
        <div style={sourcePreviewStyle}>
          <div style={sourceHeaderStyle}>
            Source Segment {sourceSegment.metadata?.original_id || sourceSegment.metadata?.resname || (Number.isFinite(sourceSegment.segment_number) ? `#${sourceSegment.segment_number + 1}` : '')}
          </div>
          <div style={sourceTextStyle}>
            <span style={{ fontWeight: 500 }}>Source:</span> {sourceSegment.source}
          </div>
          <div style={sourceTextStyle}>
            <span style={{ fontWeight: 500 }}>Translation:</span>{' '}
            <span style={translationTextStyle}>{sourceSegment.target}</span>
          </div>
        </div>

        {/* Segment count info */}
        <div style={infoRowStyle}>
          <span style={infoTextStyle}>
            Found {totalCount} identical segment{totalCount !== 1 ? 's' : ''} to propagate to:
          </span>
          <button
            type="button"
            onClick={toggleAll}
            style={selectAllButtonStyle}
            onMouseEnter={(e) => {
              e.currentTarget.style.textDecoration = 'underline';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.textDecoration = 'none';
            }}
          >
            {selectAll ? 'Deselect All' : 'Select All'}
          </button>
        </div>

        {/* Segment list */}
        <div style={segmentListStyle}>
          {identicalSegments.map(segment => {
            const isSelected = selectedIds.has(segment.id);
            const hasExistingTranslation = !!segment.target;

            return (
              <div
                key={segment.id}
                onClick={() => toggleSegment(segment.id)}
                style={isSelected ? segmentItemSelectedStyle : segmentItemStyle}
                onMouseEnter={(e) => {
                  if (!isSelected) {
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                  }
                }}
                onMouseLeave={(e) => {
                  if (!isSelected) {
                    e.currentTarget.style.backgroundColor = 'transparent';
                  }
                }}
              >
                {/* Checkbox */}
                <div style={checkboxContainerStyle}>
                  <CheckboxIcon checked={isSelected} />
                </div>

                {/* Segment info */}
                <div style={segmentInfoStyle}>
                  <div style={segmentHeaderStyle}>
                    <span style={{...segmentNumberStyle, fontFamily: 'monospace', fontSize: '11px'}}>
                      {segment.metadata?.original_id || segment.metadata?.resname || (Number.isFinite(segment.segment_number) ? `#${segment.segment_number + 1}` : '')}
                    </span>
                    {hasExistingTranslation && (
                      <span style={warningBadgeStyle}>
                        Has translation
                      </span>
                    )}
                    {segment.locked && (
                      <span style={errorBadgeStyle}>
                        Locked
                      </span>
                    )}
                  </div>

                  {/* Current translation if exists */}
                  {hasExistingTranslation && (
                    <div style={currentTranslationStyle}>
                      Current: <span style={{ fontStyle: 'italic' }}>{segment.target}</span>
                    </div>
                  )}
                </div>
              </div>
            );
          })}
        </div>

        {/* Warning for segments with existing translations */}
        {hasExistingTranslations && (
          <div style={warningBoxStyle}>
            <svg style={warningIconStyle} fill="currentColor" viewBox="0 0 20 20">
              <path
                fillRule="evenodd"
                d="M8.257 3.099c.765-1.36 2.722-1.36 3.486 0l5.58 9.92c.75 1.334-.213 2.98-1.742 2.98H4.42c-1.53 0-2.493-1.646-1.743-2.98l5.58-9.92zM11 13a1 1 0 11-2 0 1 1 0 012 0zm-1-8a1 1 0 00-1 1v3a1 1 0 002 0V6a1 1 0 00-1-1z"
                clipRule="evenodd"
              />
            </svg>
            <span>
              Some segments already have translations. Propagating will overwrite them.
            </span>
          </div>
        )}
      </div>
    </Modal>
  );
}

export default PropagationDialog;
