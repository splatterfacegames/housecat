/**
 * Changes Panel - Shows uncommitted translation changes
 *
 * Displays a list of segment changes with diff visualization,
 * staging checkboxes, and commit functionality.
 */

import { useEffect, useState, useMemo, useRef, useCallback } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { gitApi, mtApi } from '../../lib/api';
import { errorMessage } from '../../lib/errors';
import { notifyGitChanged, onGitChanged } from '../../lib/gitEvents';
import type { SegmentChange, ChangeSummary } from '../../types';
import { RefreshCw as ArrowPathIcon, CircleCheck as CheckCircleIcon, Check as CheckIcon, FileText as DocumentTextIcon, CircleMinus as MinusCircleIcon, CirclePlus as PlusCircleIcon, Sparkles as SparklesIcon } from 'lucide-react';
interface ChangesPanelProps {
  onCommitComplete?: () => void;
}

function projectOwnership(fallbackProject: { id: string } | null, fallbackSession: number) {
  const store = useProjectStore as unknown as { getState?: () => { currentProject?: { id: string } | null; getProjectSessionToken?: () => number } };
  const snapshot = store.getState?.();
  return snapshot
    ? { projectId: snapshot.currentProject?.id, sessionToken: snapshot.getProjectSessionToken?.() ?? fallbackSession }
    : { projectId: fallbackProject?.id, sessionToken: fallbackSession };
}

export function ChangesPanel({ onCommitComplete }: ChangesPanelProps) {
  const { currentProject, getProjectSessionToken } = useProjectStore();
  const mountedRef = useRef(true);
  const requestTokenRef = useRef(0);
  const [changeSummary, setChangeSummary] = useState<ChangeSummary | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [isCommitting, setIsCommitting] = useState(false);
  const [commitMessage, setCommitMessage] = useState('');
  const [showCommitDialog, setShowCommitDialog] = useState(false);
  const [isGeneratingMessage, setIsGeneratingMessage] = useState(false);
  const [ollamaAvailable, setOllamaAvailable] = useState(false);
  const [ollamaModel, setOllamaModel] = useState<string>('');
  const projectSessionToken = typeof getProjectSessionToken === 'function' ? getProjectSessionToken() : 0;

  useEffect(() => {
    // React StrictMode replays effect setup/cleanup on mount. Re-establish
    // ownership in every setup so the replayed instance can publish loads.
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      requestTokenRef.current += 1;
    };
  }, []);

  // Check if Ollama is available for commit message generation
  useEffect(() => {
    const checkOllama = async () => {
      try {
        const result = await mtApi.detectOllama({
          notification: 'silent',
          operation: 'ollama-detection',
        });
        setOllamaAvailable(result.running);
        if (result.models.length > 0) {
          // Check localStorage for saved preference, otherwise use defaults
          const savedModel = localStorage.getItem('housecat_ollama_commit_model');
          if (savedModel && result.models.some(m => m.name === savedModel)) {
            setOllamaModel(savedModel);
          } else {
            // Prefer gemma4:e4b for commit message generation
            const preferredModels = ['gemma4:e4b', 'gemma4', 'gemma3:12b', 'llama3.1'];
            const found = result.models.find(m =>
              preferredModels.some(p => m.name.toLowerCase().includes(p.toLowerCase()))
            );
            setOllamaModel(found?.name || result.models[0]?.name || '');
          }
        }
      } catch {
        setOllamaAvailable(false);
      }
    };
    checkOllama();
  }, []);

  const loadChanges = useCallback(async (expected?: { projectId: string; sessionToken: number; requestToken: number }): Promise<boolean> => {
    if (!currentProject) return false;
    const owner = expected ?? { projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: ++requestTokenRef.current };

    setIsLoading(true);
    setError(null);
    try {
      const summary = await gitApi.getUncommittedChanges(currentProject.id);
      const latest = projectOwnership(currentProject, owner.sessionToken);
      if (!mountedRef.current || owner.requestToken !== requestTokenRef.current || latest.projectId !== owner.projectId || latest.sessionToken !== owner.sessionToken) return false;
      setChangeSummary(summary);
      // Pre-select any already staged segments
      const staged = new Set(
        summary.changes.filter(c => c.staged).map(c => c.segment_id)
      );
      setSelectedIds(staged);
      return true;
    } catch (err) {
      const latest = projectOwnership(currentProject, owner.sessionToken);
      if (!mountedRef.current || owner.requestToken !== requestTokenRef.current || latest.projectId !== owner.projectId || latest.sessionToken !== owner.sessionToken) return false;
      setError(errorMessage(err, 'Failed to load changes'));
      return false;
    } finally {
      if (owner.requestToken === requestTokenRef.current) setIsLoading(false);
    }
  }, [currentProject, projectSessionToken]);

  useEffect(() => {
    if (currentProject) {
      requestTokenRef.current += 1;
      setChangeSummary(null);
      setSelectedIds(new Set());
      setIsCommitting(false);
      setShowCommitDialog(false);
      void loadChanges({ projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: requestTokenRef.current });
    } else {
      requestTokenRef.current += 1;
      setChangeSummary(null);
      setSelectedIds(new Set());
      setIsCommitting(false);
      setShowCommitDialog(false);
    }
  }, [currentProject, projectSessionToken, loadChanges]);

  // Branch switches, merges, rollbacks and merge-aborts change the files on
  // disk, so the file-vs-DB delta this panel shows must be recomputed.
  useEffect(() => onGitChanged(() => void loadChanges()), [loadChanges]);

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
      setError(errorMessage(err, 'Failed to stage changes'));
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
      setError(errorMessage(err, 'Failed to unstage changes'));
    }
  };

  // Keep reference to suppress unused warnings (used in future UI)
  void _handleStage;
  void _handleUnstage;

  const hasChanges = (changeSummary?.changes.length ?? 0) > 0;
  const commitCount =
    selectedIds.size > 0 ? selectedIds.size : (changeSummary?.changes.length ?? 0);

  const handleCommit = async () => {
    if (!currentProject || !commitMessage.trim() || isCommitting) return;

    const owner = { projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: ++requestTokenRef.current };
    setIsCommitting(true);

    setError(null);

    // Stage the selected segments, falling back to every listed change
    const toStage =
      selectedIds.size > 0
        ? Array.from(selectedIds)
        : (changeSummary?.changes ?? []).filter(c => !c.staged).map(c => c.segment_id);

    if (toStage.length > 0) {
      try {
        await gitApi.stageSegments(toStage);
        const latest = projectOwnership(currentProject, owner.sessionToken);
        if (!mountedRef.current || owner.requestToken !== requestTokenRef.current || latest.projectId !== owner.projectId || latest.sessionToken !== owner.sessionToken) return;
      } catch (err) {
        if (owner.requestToken === requestTokenRef.current) {
          setError(errorMessage(err, 'Failed to stage changes'));
          setIsCommitting(false);
        }
        return;
      }
    }

    try {
      await gitApi.commitTranslationChanges(owner.projectId, commitMessage.trim());
      const latest = projectOwnership(currentProject, owner.sessionToken);
      if (!mountedRef.current || owner.requestToken !== requestTokenRef.current || latest.projectId !== owner.projectId || latest.sessionToken !== owner.sessionToken) return;
      // Reset the dialog before broadcasting: the git-changed subscriber reloads
      // this panel under a fresh request token, which invalidates this commit's
      // own continuation — checks below that key off requestToken can never pass.
      setCommitMessage('');
      setShowCommitDialog(false);
      setSelectedIds(new Set());
      notifyGitChanged();
      const postCommit = projectOwnership(currentProject, owner.sessionToken);
      if (!mountedRef.current || postCommit.projectId !== owner.projectId || postCommit.sessionToken !== owner.sessionToken) return;
      onCommitComplete?.();
    } catch (err) {
      if (owner.requestToken === requestTokenRef.current) setError(errorMessage(err, 'Failed to commit changes'));
    } finally {
      // The broadcast above consumes the request token, so clearing must not be
      // gated on it — a skipped reset leaves the modal wedged on "Committing...".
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
          onClick={() => void loadChanges()}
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
            disabled={!hasChanges}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '8px 16px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: hasChanges ? 'var(--hc-primary)' : 'var(--hc-bg-subtle)',
              color: hasChanges ? 'white' : 'var(--hc-text-subtle)',
              border: 'none',
              borderRadius: '6px',
              cursor: hasChanges ? 'pointer' : 'not-allowed',
            }}
          >
            <PlusCircleIcon style={{ width: '16px', height: '16px' }} />
            {selectedIds.size > 0 ? 'Commit Selected' : 'Commit All'}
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
              onClick={() => void loadChanges()}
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
            backgroundColor: 'rgba(0, 0, 0, 0.6)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            zIndex: 1000,
            backdropFilter: 'blur(4px)',
          }}
          onClick={() => !isCommitting && setShowCommitDialog(false)}
        >
          <div
            role="dialog"
            aria-modal="true"
            style={{
              backgroundColor: 'var(--hc-bg-card)',
              borderRadius: '12px',
              width: '480px',
              maxWidth: '90vw',
              boxShadow: '0 25px 50px -12px rgba(0, 0, 0, 0.25)',
              border: '1px solid var(--hc-border)',
            }}
            onClick={e => e.stopPropagation()}
          >
            <div style={{
              padding: '20px',
              borderBottom: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg-subtle)',
              borderRadius: '12px 12px 0 0',
            }}>
              <h3 style={{
                margin: 0,
                fontSize: '18px',
                fontWeight: 600,
                color: 'var(--hc-text)',
              }}>
                Commit Translation Changes
              </h3>
              <p style={{
                margin: '8px 0 0',
                fontSize: '13px',
                color: 'var(--hc-text-subtle)',
              }}>
                {commitCount} segment{commitCount !== 1 ? 's' : ''} will be committed
              </p>
            </div>

            <div style={{ padding: '20px', backgroundColor: 'var(--hc-bg-card)' }}>
              <div style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                marginBottom: '8px',
              }}>
                <label style={{
                  fontSize: '13px',
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                }}>
                  Commit Message
                </label>
                {ollamaAvailable && (
                  <button
                    onClick={async () => {
                      if (!changeSummary) return;
                      setIsGeneratingMessage(true);
                      try {
                        // Build a summary of changes for the LLM
                        const selectedChanges = changeSummary.changes.filter(c =>
                          selectedIds.has(c.segment_id)
                        );
                        const fileGroups = new Map<string, typeof selectedChanges>();
                        for (const change of selectedChanges) {
                          const existing = fileGroups.get(change.filename) || [];
                          existing.push(change);
                          fileGroups.set(change.filename, existing);
                        }

                        let summary = `${selectedChanges.length} translation segments changed across ${fileGroups.size} file(s):\n\n`;
                        for (const [filename, changes] of fileGroups) {
                          summary += `File: ${filename}\n`;
                          for (const change of changes.slice(0, 5)) {
                            summary += `- "${change.source.slice(0, 50)}${change.source.length > 50 ? '...' : ''}" → "${change.new_target.slice(0, 50)}${change.new_target.length > 50 ? '...' : ''}"\n`;
                          }
                          if (changes.length > 5) {
                            summary += `- ... and ${changes.length - 5} more\n`;
                          }
                          summary += '\n';
                        }

                        const message = await mtApi.generateCommitMessage(
                          summary,
                          undefined,
                          ollamaModel || undefined
                        );
                        setCommitMessage(message);
                      } catch (err) {
                        console.error('Failed to generate message:', err);
                      } finally {
                        setIsGeneratingMessage(false);
                      }
                    }}
                    disabled={isGeneratingMessage || selectedIds.size === 0}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: '6px',
                      padding: '6px 12px',
                      fontSize: '12px',
                      fontWeight: 500,
                      backgroundColor: isGeneratingMessage ? 'var(--hc-bg-tertiary)' : 'var(--hc-bg-hover)',
                      color: isGeneratingMessage ? 'var(--hc-text-subtlest)' : 'var(--hc-text)',
                      border: '1px solid var(--hc-border)',
                      borderRadius: '6px',
                      cursor: isGeneratingMessage || selectedIds.size === 0 ? 'not-allowed' : 'pointer',
                    }}
                  >
                    <SparklesIcon style={{
                      width: '14px',
                      height: '14px',
                      animation: isGeneratingMessage ? 'pulse 1s ease-in-out infinite' : 'none',
                    }} />
                    {isGeneratingMessage ? 'Generating...' : 'Generate'}
                  </button>
                )}
              </div>
              <textarea
                value={commitMessage}
                onChange={e => setCommitMessage(e.target.value)}
                placeholder={ollamaAvailable ? "Describe the changes or click Generate..." : "Describe the changes..."}
                style={{
                  width: '100%',
                  height: '100px',
                  padding: '12px',
                  fontSize: '14px',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '6px',
                  resize: 'vertical',
                  fontFamily: 'inherit',
                  backgroundColor: 'var(--hc-bg-card)',
                  color: 'var(--hc-text)',
                  boxSizing: 'border-box',
                }}
                autoFocus
              />
              {ollamaAvailable && ollamaModel && (
                <p style={{ fontSize: '11px', color: 'var(--hc-text-subtlest)', marginTop: '6px' }}>
                  Using {ollamaModel} for suggestions
                </p>
              )}
            </div>

            <div style={{
              padding: '16px 20px',
              borderTop: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg-subtle)',
              borderRadius: '0 0 12px 12px',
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
                  backgroundColor: 'var(--hc-bg-card)',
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
                  backgroundColor: isCommitting || !commitMessage.trim() ? 'var(--hc-text-subtlest)' : '#1a73e8',
                  color: 'white',
                  border: 'none',
                  borderRadius: '6px',
                  cursor: isCommitting || !commitMessage.trim() ? 'not-allowed' : 'pointer',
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

      {/* Side-by-side diff visualization */}
      <div style={{ display: 'flex', gap: '8px' }}>
        {/* Old target (left) */}
        <div style={{
          flex: 1,
          fontSize: '13px',
          padding: '8px 12px',
          backgroundColor: '#FEE2E2',
          borderRadius: '4px',
          borderLeft: '3px solid #EF4444',
          color: '#991B1B',
          minHeight: '40px',
        }}>
          <div style={{
            fontSize: '10px',
            fontWeight: 600,
            textTransform: 'uppercase',
            letterSpacing: '0.5px',
            marginBottom: '4px',
            opacity: 0.7,
          }}>
            Previous
          </div>
          {change.old_target || <span style={{ fontStyle: 'italic', opacity: 0.6 }}>(empty)</span>}
        </div>

        {/* New target (right) */}
        <div style={{
          flex: 1,
          fontSize: '13px',
          padding: '8px 12px',
          backgroundColor: '#D1FAE5',
          borderRadius: '4px',
          borderLeft: '3px solid #10B981',
          color: '#065F46',
          minHeight: '40px',
        }}>
          <div style={{
            fontSize: '10px',
            fontWeight: 600,
            textTransform: 'uppercase',
            letterSpacing: '0.5px',
            marginBottom: '4px',
            opacity: 0.7,
          }}>
            Current
          </div>
          {change.new_target || <span style={{ fontStyle: 'italic', opacity: 0.6 }}>(empty)</span>}
        </div>
      </div>
    </div>
  );
}
