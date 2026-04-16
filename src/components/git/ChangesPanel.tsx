/**
 * Changes Panel - Shows uncommitted translation changes
 *
 * Displays a list of segment changes with diff visualization,
 * staging checkboxes, and commit functionality.
 */

import { useEffect, useState, useMemo } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { gitApi } from '../../lib/api';
import type { SegmentChange, ChangeSummary } from '../../types';
import {
  ArrowPathIcon,
  CheckCircleIcon,
  MinusCircleIcon,
  PlusCircleIcon,
  DocumentTextIcon,
} from '@heroicons/react/24/outline';
import { CheckIcon } from '@heroicons/react/24/solid';

interface ChangesPanelProps {
  onCommitComplete?: () => void;
}

export function ChangesPanel({ onCommitComplete }: ChangesPanelProps) {
  const { currentProject } = useProjectStore();
  const [changeSummary, setChangeSummary] = useState<ChangeSummary | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [isCommitting, setIsCommitting] = useState(false);
  const [commitMessage, setCommitMessage] = useState('');
  const [showCommitDialog, setShowCommitDialog] = useState(false);

  useEffect(() => {
    if (currentProject) {
      loadChanges();
    }
  }, [currentProject?.id]);

  const loadChanges = async () => {
    if (!currentProject) return;

    setIsLoading(true);
    setError(null);
    try {
      const summary = await gitApi.getUncommittedChanges(currentProject.id);
      setChangeSummary(summary);
      // Pre-select any already staged segments
      const staged = new Set(
        summary.changes.filter(c => c.staged).map(c => c.segment_id)
      );
      setSelectedIds(staged);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load changes');
    } finally {
      setIsLoading(false);
    }
  };

  // Group changes by file
  const changesByFile = useMemo(() => {
    if (!changeSummary) return new Map<string, SegmentChange[]>();

    const grouped = new Map<string, SegmentChange[]>();
    for (const change of changeSummary.changes) {
      const existing = grouped.get(change.file_id) || [];
      existing.push(change);
      grouped.set(change.file_id, existing);
    }
    return grouped;
  }, [changeSummary]);

  const handleToggleSelect = (segmentId: string) => {
    setSelectedIds(prev => {
      const next = new Set(prev);
      if (next.has(segmentId)) {
        next.delete(segmentId);
      } else {
        next.add(segmentId);
      }
      return next;
    });
  };

  const handleSelectAll = () => {
    if (!changeSummary) return;
    if (selectedIds.size === changeSummary.changes.length) {
      setSelectedIds(new Set());
    } else {
      setSelectedIds(new Set(changeSummary.changes.map(c => c.segment_id)));
    }
  };

  // Stage/unstage handlers for future toolbar buttons
  const _handleStage = async () => {
    if (selectedIds.size === 0) return;

    try {
      await gitApi.stageSegments(Array.from(selectedIds));
      await loadChanges();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to stage changes');
    }
  };

  const _handleUnstage = async () => {
    if (!changeSummary) return;
    const stagedIds = changeSummary.changes
      .filter(c => c.staged)
      .map(c => c.segment_id);

    if (stagedIds.length === 0) return;

    try {
      await gitApi.unstageSegments(stagedIds);
      await loadChanges();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to unstage changes');
    }
  };

  // Keep reference to suppress unused warnings (used in future UI)
  void _handleStage;
  void _handleUnstage;

  const handleCommit = async () => {
    if (!currentProject || !commitMessage.trim()) return;

    // Stage selected segments first
    if (selectedIds.size > 0) {
      try {
        await gitApi.stageSegments(Array.from(selectedIds));
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Failed to stage changes');
        return;
      }
    }

    setIsCommitting(true);
    try {
      await gitApi.commitTranslationChanges(currentProject.id, commitMessage.trim());
      setCommitMessage('');
      setShowCommitDialog(false);
      setSelectedIds(new Set());
      await loadChanges();
      onCommitComplete?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to commit changes');
    } finally {
      setIsCommitting(false);
    }
  };

  if (!currentProject) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        color: 'var(--hc-text-subtle)',
      }}>
        No project open
      </div>
    );
  }

  const _stagedCount = changeSummary?.changes.filter(c => c.staged).length || 0;
  const _unstagedCount = (changeSummary?.changes.length || 0) - _stagedCount;
  // Suppress unused warnings - these counts are for future status indicators
  void _stagedCount;
  void _unstagedCount;

  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      {/* Header */}
      <div style={{
        padding: '16px',
        borderBottom: '1px solid var(--hc-border)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
      }}>
        <div>
          <h2 style={{
            fontSize: '18px',
            fontWeight: 500,
            color: 'var(--hc-text)',
            margin: 0,
          }}>
            Translation Changes
          </h2>
          {changeSummary && changeSummary.changes.length > 0 && (
            <div style={{
              fontSize: '12px',
              color: 'var(--hc-text-subtle)',
              marginTop: '4px',
            }}>
              {changeSummary.segments_changed} segment{changeSummary.segments_changed !== 1 ? 's' : ''} changed
              in {changeSummary.files_changed} file{changeSummary.files_changed !== 1 ? 's' : ''}
            </div>
          )}
        </div>
        <button
          onClick={loadChanges}
          disabled={isLoading}
          style={{
            padding: '8px',
            borderRadius: '4px',
            backgroundColor: 'transparent',
            border: 'none',
            cursor: isLoading ? 'not-allowed' : 'pointer',
            color: 'var(--hc-text-subtle)',
            opacity: isLoading ? 0.5 : 1,
          }}
          title="Refresh"
        >
          <ArrowPathIcon style={{
            width: '20px',
            height: '20px',
            animation: isLoading ? 'spin 1s linear infinite' : 'none',
          }} />
        </button>
      </div>

      {/* Toolbar */}
      {changeSummary && changeSummary.changes.length > 0 && (
        <div style={{
          padding: '12px 16px',
          borderBottom: '1px solid var(--hc-border)',
          display: 'flex',
          alignItems: 'center',
          gap: '12px',
          backgroundColor: 'var(--hc-bg-subtle)',
        }}>
          <button
            onClick={handleSelectAll}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '6px 12px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: 'var(--hc-bg)',
              color: 'var(--hc-text)',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              cursor: 'pointer',
            }}
          >
            {selectedIds.size === changeSummary.changes.length ? (
              <>
                <MinusCircleIcon style={{ width: '16px', height: '16px' }} />
                Deselect All
              </>
            ) : (
              <>
                <CheckCircleIcon style={{ width: '16px', height: '16px' }} />
                Select All
              </>
            )}
          </button>

          <div style={{ flex: 1 }} />

          <span style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
            {selectedIds.size} selected
          </span>

          <button
            onClick={() => setShowCommitDialog(true)}
            disabled={selectedIds.size === 0}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '8px 16px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: selectedIds.size > 0 ? 'var(--hc-primary)' : 'var(--hc-bg-subtle)',
              color: selectedIds.size > 0 ? 'white' : 'var(--hc-text-subtle)',
              border: 'none',
              borderRadius: '6px',
              cursor: selectedIds.size > 0 ? 'pointer' : 'not-allowed',
            }}
          >
            <PlusCircleIcon style={{ width: '16px', height: '16px' }} />
            Commit Selected
          </button>
        </div>
      )}

      {/* Changes List */}
      <div style={{ flex: 1, overflowY: 'auto' }}>
        {isLoading ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
          }}>
            Loading changes...
          </div>
        ) : error ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
          }}>
            <p style={{ color: 'var(--hc-danger)' }}>{error}</p>
            <button
              onClick={loadChanges}
              style={{
                marginTop: '8px',
                color: 'var(--hc-primary)',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                fontSize: '14px',
                textDecoration: 'underline',
              }}
            >
              Try again
            </button>
          </div>
        ) : !changeSummary || changeSummary.changes.length === 0 ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '200px',
            color: 'var(--hc-text-subtle)',
          }}>
            <CheckCircleIcon style={{ width: '48px', height: '48px', opacity: 0.5 }} />
            <p style={{ marginTop: '16px' }}>No uncommitted changes</p>
            <p style={{ fontSize: '12px', marginTop: '8px' }}>
              All translations are in sync with the files
            </p>
          </div>
        ) : (
          <div style={{ padding: '16px' }}>
            {Array.from(changesByFile.entries()).map(([fileId, changes]) => (
              <FileChangeGroup
                key={fileId}
                filename={changes[0]?.filename || 'Unknown file'}
                changes={changes}
                selectedIds={selectedIds}
                onToggleSelect={handleToggleSelect}
              />
            ))}
          </div>
        )}
      </div>

      {/* Commit Dialog */}
      {showCommitDialog && (
        <div
          style={{
            position: 'fixed',
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
            backgroundColor: 'rgba(0, 0, 0, 0.5)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            zIndex: 1000,
          }}
          onClick={() => !isCommitting && setShowCommitDialog(false)}
        >
          <div
            style={{
              backgroundColor: 'var(--hc-bg)',
              borderRadius: '8px',
              width: '480px',
              maxWidth: '90vw',
              boxShadow: '0 4px 24px rgba(0, 0, 0, 0.2)',
            }}
            onClick={e => e.stopPropagation()}
          >
            <div style={{
              padding: '20px',
              borderBottom: '1px solid var(--hc-border)',
            }}>
              <h3 style={{
                margin: 0,
                fontSize: '18px',
                fontWeight: 500,
                color: 'var(--hc-text)',
              }}>
                Commit Translation Changes
              </h3>
              <p style={{
                margin: '8px 0 0',
                fontSize: '13px',
                color: 'var(--hc-text-subtle)',
              }}>
                {selectedIds.size} segment{selectedIds.size !== 1 ? 's' : ''} will be committed
              </p>
            </div>

            <div style={{ padding: '20px' }}>
              <label style={{
                display: 'block',
                fontSize: '13px',
                fontWeight: 500,
                color: 'var(--hc-text)',
                marginBottom: '8px',
              }}>
                Commit Message
              </label>
              <textarea
                value={commitMessage}
                onChange={e => setCommitMessage(e.target.value)}
                placeholder="Describe the changes..."
                style={{
                  width: '100%',
                  height: '100px',
                  padding: '12px',
                  fontSize: '14px',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '6px',
                  resize: 'vertical',
                  fontFamily: 'inherit',
                  backgroundColor: 'var(--hc-bg)',
                  color: 'var(--hc-text)',
                }}
                autoFocus
              />
            </div>

            <div style={{
              padding: '16px 20px',
              borderTop: '1px solid var(--hc-border)',
              display: 'flex',
              justifyContent: 'flex-end',
              gap: '12px',
            }}>
              <button
                onClick={() => setShowCommitDialog(false)}
                disabled={isCommitting}
                style={{
                  padding: '10px 20px',
                  fontSize: '14px',
                  fontWeight: 500,
                  backgroundColor: 'var(--hc-bg-subtle)',
                  color: 'var(--hc-text)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '6px',
                  cursor: isCommitting ? 'not-allowed' : 'pointer',
                }}
              >
                Cancel
              </button>
              <button
                onClick={handleCommit}
                disabled={isCommitting || !commitMessage.trim()}
                style={{
                  padding: '10px 20px',
                  fontSize: '14px',
                  fontWeight: 500,
                  backgroundColor: 'var(--hc-primary)',
                  color: 'white',
                  border: 'none',
                  borderRadius: '6px',
                  cursor: isCommitting || !commitMessage.trim() ? 'not-allowed' : 'pointer',
                  opacity: isCommitting || !commitMessage.trim() ? 0.7 : 1,
                }}
              >
                {isCommitting ? 'Committing...' : 'Commit'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

interface FileChangeGroupProps {
  filename: string;
  changes: SegmentChange[];
  selectedIds: Set<string>;
  onToggleSelect: (id: string) => void;
}

function FileChangeGroup({ filename, changes, selectedIds, onToggleSelect }: FileChangeGroupProps) {
  const [isExpanded, setIsExpanded] = useState(true);

  return (
    <div style={{
      marginBottom: '16px',
      border: '1px solid var(--hc-border)',
      borderRadius: '8px',
      overflow: 'hidden',
    }}>
      {/* File Header */}
      <div
        onClick={() => setIsExpanded(!isExpanded)}
        style={{
          padding: '12px 16px',
          backgroundColor: 'var(--hc-bg-subtle)',
          display: 'flex',
          alignItems: 'center',
          gap: '12px',
          cursor: 'pointer',
          borderBottom: isExpanded ? '1px solid var(--hc-border)' : 'none',
        }}
      >
        <DocumentTextIcon style={{ width: '18px', height: '18px', color: 'var(--hc-text-subtle)' }} />
        <span style={{
          flex: 1,
          fontSize: '14px',
          fontWeight: 500,
          color: 'var(--hc-text)',
        }}>
          {filename}
        </span>
        <span style={{
          fontSize: '12px',
          color: 'var(--hc-text-subtle)',
          backgroundColor: 'var(--hc-bg)',
          padding: '2px 8px',
          borderRadius: '10px',
        }}>
          {changes.length} change{changes.length !== 1 ? 's' : ''}
        </span>
        <span style={{
          fontSize: '18px',
          color: 'var(--hc-text-subtle)',
          transition: 'transform 0.2s',
          transform: isExpanded ? 'rotate(180deg)' : 'rotate(0deg)',
        }}>
          ▼
        </span>
      </div>

      {/* Changes */}
      {isExpanded && (
        <div>
          {changes.map(change => (
            <SegmentChangeRow
              key={change.segment_id}
              change={change}
              isSelected={selectedIds.has(change.segment_id)}
              onToggle={() => onToggleSelect(change.segment_id)}
            />
          ))}
        </div>
      )}
    </div>
  );
}

interface SegmentChangeRowProps {
  change: SegmentChange;
  isSelected: boolean;
  onToggle: () => void;
}

function SegmentChangeRow({ change, isSelected, onToggle }: SegmentChangeRowProps) {
  return (
    <div
      style={{
        padding: '12px 16px',
        borderBottom: '1px solid var(--hc-border)',
        backgroundColor: isSelected ? 'var(--hc-primary-subtle)' : 'var(--hc-bg)',
      }}
    >
      {/* Header row with checkbox */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: '12px',
        marginBottom: '8px',
      }}>
        <div
          onClick={onToggle}
          style={{
            width: '20px',
            height: '20px',
            borderRadius: '4px',
            border: isSelected ? 'none' : '2px solid var(--hc-border)',
            backgroundColor: isSelected ? 'var(--hc-primary)' : 'var(--hc-bg)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            cursor: 'pointer',
            flexShrink: 0,
          }}
        >
          {isSelected && (
            <CheckIcon style={{ width: '14px', height: '14px', color: 'white' }} />
          )}
        </div>

        <span style={{
          fontSize: '12px',
          fontFamily: 'monospace',
          color: 'var(--hc-primary)',
          backgroundColor: 'var(--hc-primary-subtle)',
          padding: '2px 6px',
          borderRadius: '4px',
        }}>
          #{change.segment_index + 1}
        </span>

        {change.original_id && (
          <span style={{
            fontSize: '11px',
            fontFamily: 'monospace',
            color: 'var(--hc-text-subtle)',
          }}>
            {change.original_id}
          </span>
        )}

        {change.staged && (
          <span style={{
            fontSize: '11px',
            fontWeight: 500,
            color: 'var(--hc-success)',
            backgroundColor: 'var(--hc-success-subtle, #D1FAE5)',
            padding: '2px 6px',
            borderRadius: '4px',
          }}>
            Staged
          </span>
        )}
      </div>

      {/* Source text */}
      <div style={{
        fontSize: '13px',
        color: 'var(--hc-text-subtle)',
        marginBottom: '8px',
        padding: '8px 12px',
        backgroundColor: 'var(--hc-bg-subtle)',
        borderRadius: '4px',
        borderLeft: '3px solid var(--hc-border)',
      }}>
        {change.source}
      </div>

      {/* Diff visualization */}
      <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
        {change.old_target && (
          <div style={{
            fontSize: '13px',
            padding: '8px 12px',
            backgroundColor: '#FEE2E2',
            borderRadius: '4px',
            borderLeft: '3px solid #EF4444',
            color: '#991B1B',
            textDecoration: 'line-through',
          }}>
            {change.old_target}
          </div>
        )}
        <div style={{
          fontSize: '13px',
          padding: '8px 12px',
          backgroundColor: '#D1FAE5',
          borderRadius: '4px',
          borderLeft: '3px solid #10B981',
          color: '#065F46',
        }}>
          {change.new_target || <span style={{ fontStyle: 'italic', opacity: 0.6 }}>(empty)</span>}
        </div>
      </div>
    </div>
  );
}
