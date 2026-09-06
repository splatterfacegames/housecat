/**
 * Changes Panel - Shows uncommitted translation changes
 *
 * Displays a list of segment changes with diff visualization,
 * staging checkboxes, and commit functionality.
 */

import { useEffect, useState, useCallback } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { gitApi, mtApi, secretsApi, watcherApi } from '../../lib/api';
import type { GitFileChange, TranslationFileDiff, SegmentDiff } from '../../types';
import { listen } from '@tauri-apps/api/event';
import { onGitChanged, notifyGitChanged } from '../../lib/gitEvents';
import {
  RefreshCw as ArrowPathIcon,
  CircleCheck as CheckCircleIcon,
  CircleMinus as MinusCircleIcon,
  CirclePlus as PlusCircleIcon,
  FileText as DocumentTextIcon,
  Sparkles as SparklesIcon,
  FilePlus as DocumentPlusIcon,
  FileMinus as DocumentMinusIcon,
  Pencil as PencilIcon,
  X as XMarkIcon,
  Undo2 as ArrowUturnLeftIcon,
  Check as CheckIcon,
} from 'lucide-react';

interface ChangesPanelProps {
  onCommitComplete?: () => void;
}

export function ChangesPanel({ onCommitComplete }: ChangesPanelProps) {
  const { currentProject } = useProjectStore();
  const [changes, setChanges] = useState<GitFileChange[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedPaths, setSelectedPaths] = useState<Set<string>>(new Set());
  const [isCommitting, setIsCommitting] = useState(false);
  const [commitMessage, setCommitMessage] = useState('');
  const [showCommitDialog, setShowCommitDialog] = useState(false);
  const [commitMode, setCommitMode] = useState<'all' | 'selected'>('all');
  const [isGeneratingMessage, setIsGeneratingMessage] = useState(false);
  const [llmConfig, setLlmConfig] = useState<{
    available: boolean;
    protocol: 'ollama' | 'openai_compatible';
    endpoint: string;
    model: string;
    apiKey?: string;
    label: string;
  }>({
    available: false,
    protocol: 'openai_compatible',
    endpoint: '',
    model: '',
    label: 'LLM endpoint',
  });
  const [selectedFile, setSelectedFile] = useState<GitFileChange | null>(null);
  const [fileDiff, setFileDiff] = useState<TranslationFileDiff | null>(null);
  const [isLoadingDiff, setIsLoadingDiff] = useState(false);

  // Context menu state for segment revert
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    segment: SegmentDiff;
  } | null>(null);
  const [isReverting, setIsReverting] = useState(false);

  const loadChanges = useCallback(async () => {
    if (!currentProject) return;

    setIsLoading(true);
    setError(null);
    try {
      const gitChanges = await gitApi.getWorkingChanges(currentProject.path);
      setChanges(gitChanges);
      setSelectedPaths(new Set(gitChanges.filter(change => change.staged).map(change => change.path)));
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load changes');
    } finally {
      setIsLoading(false);
    }
  }, [currentProject]);

  // Use the same endpoint family selected for batch translation. LM Studio is
  // the default; Ollama is only selected when the user explicitly chooses it.
  useEffect(() => {
    const checkLlm = async () => {
      try {
        const backend = localStorage.getItem('housecat_batch_backend') || 'lmstudio';
        if (backend === 'ollama') {
          const result = await mtApi.detectOllama();
          const saved = localStorage.getItem('housecat_ollama_commit_model');
          const model = saved && result.models.some(item => item.name === saved)
            ? saved
            : result.models[0]?.name || '';
          setLlmConfig({
            available: result.running && Boolean(model),
            protocol: 'ollama',
            endpoint: result.endpoint,
            model,
            label: 'Ollama',
          });
          return;
        }

        const isCustom = backend === 'openai_compatible';
        const endpoint = isCustom
          ? localStorage.getItem('housecat_compat_endpoint') || ''
          : localStorage.getItem('housecat_lmstudio_endpoint') || 'http://localhost:1234/v1';
        const apiKey = isCustom
          ? (await secretsApi.get('openai_compatible_api_key')) || undefined
          : undefined;
        const models = await mtApi.listOpenAICompatibleModels(endpoint, apiKey);
        const saved = localStorage.getItem(
          isCustom ? 'housecat_compat_model' : 'housecat_lmstudio_model'
        );
        const model = saved && models.some(item => item.id === saved) ? saved : models[0]?.id || '';
        setLlmConfig({
          available: Boolean(endpoint && model),
          protocol: 'openai_compatible',
          endpoint,
          model,
          ...(apiKey ? { apiKey } : {}),
          label: isCustom ? 'OpenAI-compatible endpoint' : 'LM Studio',
        });
      } catch {
        setLlmConfig(config => ({ ...config, available: false }));
      }
    };
    void checkLlm();
  }, []);

  useEffect(() => {
    if (currentProject) {
      void loadChanges();
    }
  }, [currentProject, loadChanges]);

  // Memoize refresh function to avoid recreating it
  const refreshChanges = useCallback(() => {
    if (currentProject) {
      void loadChanges();
      setSelectedFile(null);
      setFileDiff(null);
    }
  }, [currentProject, loadChanges]);

  // Refresh when window regains focus (detects external git changes)
  useEffect(() => {
    const handleFocus = () => refreshChanges();
    const handleVisibility = () => {
      if (document.visibilityState === 'visible') refreshChanges();
    };

    window.addEventListener('focus', handleFocus);
    document.addEventListener('visibilitychange', handleVisibility);

    return () => {
      window.removeEventListener('focus', handleFocus);
      document.removeEventListener('visibilitychange', handleVisibility);
    };
  }, [refreshChanges]);

  // Start git directory watcher and listen for git-status-changed events
  useEffect(() => {
    if (!currentProject) return;

    // Start watching the .git directory
    watcherApi.startWatchingGit(currentProject.id, currentProject.path).catch(err => {
      // Not critical if it fails (e.g., not a git repo)
      console.debug('Git watcher not started:', err);
    });

    // Listen for git status changes from the backend (external changes)
    let unlisten: (() => void) | undefined;

    listen<{ project_id: string; change_type: string }>('git-status-changed', (event) => {
      if (event.payload.project_id === currentProject.id) {
        console.log('[ChangesPanel] Git status changed:', event.payload.change_type);
        refreshChanges();
      }
    }).then(fn => {
      unlisten = fn;
    });

    // Listen for internal git changes (from other components)
    const unsubscribeInternal = onGitChanged(() => {
      console.log('[ChangesPanel] Internal git change detected');
      refreshChanges();
    });

    return () => {
      // Stop watching when component unmounts or project changes
      if (currentProject) {
        watcherApi.stopWatchingGit(currentProject.id).catch(() => {});
      }
      if (unlisten) unlisten();
      unsubscribeInternal();
    };
  }, [currentProject, refreshChanges]);

  const handleToggleSelect = (path: string) => {
    setSelectedPaths(prev => {
      const next = new Set(prev);
      if (next.has(path)) {
        next.delete(path);
      } else {
        next.add(path);
      }
      return next;
    });
  };

  const handleSelectAll = () => {
    if (selectedPaths.size === changes.length) {
      setSelectedPaths(new Set());
    } else {
      setSelectedPaths(new Set(changes.map(c => c.path)));
    }
  };

  const handleFileClick = async (change: GitFileChange) => {
    // Toggle off if clicking same file
    if (selectedFile?.path === change.path) {
      setSelectedFile(null);
      setFileDiff(null);
      return;
    }

    setSelectedFile(change);
    setFileDiff(null);

    if (!currentProject) {
      return;
    }

    // Load diff for all files (backend handles segment vs raw diff)
    setIsLoadingDiff(true);
    try {
      const diff = await gitApi.getFileDiff(currentProject.path, change.path);
      setFileDiff(diff);
    } catch (err) {
      console.error('Failed to load file diff:', err);
    } finally {
      setIsLoadingDiff(false);
    }
  };

  const handleCommit = async () => {
    if (!currentProject || !commitMessage.trim()) return;

    setIsCommitting(true);
    try {
      if (commitMode === 'selected' && selectedPaths.size > 0) {
        // Commit only selected files
        await gitApi.createCheckpointSelected(
          currentProject.path,
          commitMessage.trim(),
          Array.from(selectedPaths)
        );
      } else {
        // Create a checkpoint (stages all and commits)
        await gitApi.createCheckpoint(currentProject.path, commitMessage.trim());
      }
      setCommitMessage('');
      setShowCommitDialog(false);
      setSelectedPaths(new Set());
      await loadChanges();
      // Notify other components that git state changed
      notifyGitChanged();
      onCommitComplete?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to commit changes');
    } finally {
      setIsCommitting(false);
    }
  };

  // Handle segment context menu
  const handleSegmentContextMenu = (e: React.MouseEvent, segment: SegmentDiff) => {
    e.preventDefault();
    // Only show for modified segments (can't revert added or deleted)
    if (segment.change_type === 'modified') {
      setContextMenu({
        x: e.clientX,
        y: e.clientY,
        segment,
      });
    }
  };

  // Close context menu when clicking outside
  useEffect(() => {
    const handleClick = () => setContextMenu(null);
    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setContextMenu(null);
    };

    if (contextMenu) {
      document.addEventListener('click', handleClick);
      document.addEventListener('keydown', handleEscape);
      return () => {
        document.removeEventListener('click', handleClick);
        document.removeEventListener('keydown', handleEscape);
      };
    }
  }, [contextMenu]);

  // Handle revert segment
  const handleRevertSegment = async () => {
    if (!contextMenu || !currentProject || !selectedFile) return;

    const { segment } = contextMenu;
    setContextMenu(null);
    setIsReverting(true);

    try {
      await gitApi.revertSegmentTranslation(
        currentProject.id,
        selectedFile.path,
        segment.source,
        segment.old_target,
        segment.new_target
      );

      // Refresh the diff to show the change
      const diff = await gitApi.getFileDiff(currentProject.path, selectedFile.path);
      setFileDiff(diff);

      // Refresh the changes list
      loadChanges();
      notifyGitChanged();
    } catch (err) {
      console.error('Failed to revert segment:', err);
      setError(err instanceof Error ? err.message : 'Failed to revert segment');
    } finally {
      setIsReverting(false);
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

  const stagedCount = changes.filter(c => c.staged).length;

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
            Uncommitted Changes
          </h2>
          {changes.length > 0 && (
            <div style={{
              fontSize: '12px',
              color: 'var(--hc-text-subtle)',
              marginTop: '4px',
            }}>
              {changes.length} file{changes.length !== 1 ? 's' : ''} changed
              {stagedCount > 0 && ` (${stagedCount} staged)`}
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
          <ArrowPathIcon aria-hidden="true" style={{
            width: '20px',
            height: '20px',
            animation: isLoading ? 'spin 1s linear infinite' : 'none',
          }} />
        </button>
      </div>

      {/* Toolbar */}
      {changes.length > 0 && (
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
            {selectedPaths.size === changes.length ? (
              <>
                <MinusCircleIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                Deselect All
              </>
            ) : (
              <>
                <CheckCircleIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                Select All
              </>
            )}
          </button>

          <div style={{ flex: 1 }} />

          <span style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
            {selectedPaths.size} selected
          </span>

          <button
            onClick={() => { setCommitMode('selected'); setShowCommitDialog(true); }}
            disabled={selectedPaths.size === 0}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '8px 16px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: selectedPaths.size > 0 ? 'var(--hc-bg)' : 'var(--hc-bg-subtle)',
              color: selectedPaths.size > 0 ? 'var(--hc-text)' : 'var(--hc-text-subtle)',
              border: selectedPaths.size > 0 ? '1px solid var(--hc-border)' : '1px solid transparent',
              borderRadius: '6px',
              cursor: selectedPaths.size > 0 ? 'pointer' : 'not-allowed',
            }}
          >
            <CheckCircleIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
            Commit Selected
          </button>

          <button
            onClick={() => { setCommitMode('all'); setShowCommitDialog(true); }}
            disabled={changes.length === 0}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
              padding: '8px 16px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: changes.length > 0 ? 'var(--hc-primary)' : 'var(--hc-bg-subtle)',
              color: changes.length > 0 ? 'white' : 'var(--hc-text-subtle)',
              border: 'none',
              borderRadius: '6px',
              cursor: changes.length > 0 ? 'pointer' : 'not-allowed',
            }}
          >
            <PlusCircleIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
            Commit All
          </button>
        </div>
      )}

      {/* Changes List and Diff Panel */}
      <div style={{ flex: 1, display: 'flex', overflow: 'hidden' }}>
        {/* File List */}
        <div style={{
          width: selectedFile ? '320px' : '100%',
          minWidth: selectedFile ? '280px' : undefined,
          overflowY: 'auto',
          borderRight: selectedFile ? '1px solid var(--hc-border)' : 'none',
          transition: 'width 0.2s',
        }}>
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
          ) : changes.length === 0 ? (
            <div style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              height: '200px',
              color: 'var(--hc-text-subtle)',
            }}>
              <CheckCircleIcon aria-hidden="true" style={{ width: '48px', height: '48px', opacity: 0.5 }} />
              <p style={{ marginTop: '16px' }}>No uncommitted changes</p>
              <p style={{ fontSize: '12px', marginTop: '8px' }}>
                All files are committed. Press Ctrl+S to save changes to disk.
              </p>
            </div>
          ) : (
            <div style={{ padding: '12px' }}>
              {changes.map((change) => (
                <FileChangeRow
                  key={change.path}
                  change={change}
                  isSelected={selectedPaths.has(change.path)}
                  isExpanded={selectedFile?.path === change.path}
                  onToggle={() => handleToggleSelect(change.path)}
                  onClick={() => handleFileClick(change)}
                />
              ))}
            </div>
          )}
        </div>

        {/* Diff Panel */}
        {selectedFile && (
          <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
            {/* Diff Header */}
            <div style={{
              padding: '12px 16px',
              borderBottom: '1px solid var(--hc-border)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              backgroundColor: 'var(--hc-bg-subtle)',
            }}>
              <div>
                <div style={{
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                }}>
                  {selectedFile.filename}
                </div>
                <div style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-subtle)',
                  marginTop: '2px',
                }}>
                  {fileDiff
                    ? fileDiff.raw_diff
                      ? `${fileDiff.total_changes} line${fileDiff.total_changes !== 1 ? 's' : ''} changed`
                      : `${fileDiff.total_changes} segment change${fileDiff.total_changes !== 1 ? 's' : ''}`
                    : 'Loading...'}
                </div>
              </div>
              <button
                onClick={() => { setSelectedFile(null); setFileDiff(null); }}
                style={{
                  padding: '4px',
                  backgroundColor: 'transparent',
                  border: 'none',
                  cursor: 'pointer',
                  color: 'var(--hc-text-subtle)',
                  borderRadius: '4px',
                }}
              >
                <XMarkIcon aria-hidden="true" style={{ width: '20px', height: '20px' }} />
              </button>
            </div>

            {/* Diff Content */}
            <div style={{ flex: 1, overflowY: 'auto', padding: '16px' }}>
              {isLoadingDiff ? (
                <div style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  height: '100px',
                  color: 'var(--hc-text-subtle)',
                }}>
                  Loading diff...
                </div>
              ) : fileDiff && fileDiff.segments.length > 0 ? (
                <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
                  {fileDiff.segments.map((segment, idx) => (
                    <SegmentDiffRow
                      key={idx}
                      segment={segment}
                      onContextMenu={(e) => handleSegmentContextMenu(e, segment)}
                    />
                  ))}
                </div>
              ) : fileDiff && fileDiff.raw_diff ? (
                <RawDiffView diff={fileDiff.raw_diff} />
              ) : fileDiff && fileDiff.segments.length === 0 ? (
                <div style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  height: '100px',
                  color: 'var(--hc-text-subtle)',
                }}>
                  <CheckCircleIcon aria-hidden="true" style={{ width: '32px', height: '32px', opacity: 0.5 }} />
                  <p style={{ marginTop: '8px', fontSize: '13px' }}>No changes detected</p>
                </div>
              ) : (
                <div style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  height: '100px',
                  color: 'var(--hc-text-subtle)',
                }}>
                  <DocumentTextIcon aria-hidden="true" style={{ width: '32px', height: '32px', opacity: 0.5 }} />
                  <p style={{ marginTop: '8px', fontSize: '13px' }}>
                    Click a file to view changes
                  </p>
                </div>
              )}
            </div>
          </div>
        )}
      </div>

      {/* Segment Context Menu */}
      {contextMenu && (
        <div
          style={{
            position: 'fixed',
            left: contextMenu.x,
            top: contextMenu.y,
            backgroundColor: 'var(--hc-bg-card)',
            border: '1px solid var(--hc-border)',
            borderRadius: '6px',
            boxShadow: '0 4px 12px rgba(0, 0, 0, 0.15)',
            zIndex: 1001,
            minWidth: '160px',
            overflow: 'hidden',
          }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            onClick={handleRevertSegment}
            disabled={isReverting}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '8px',
              width: '100%',
              padding: '10px 14px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: 'transparent',
              color: isReverting ? 'var(--hc-text-subtle)' : 'var(--hc-text)',
              border: 'none',
              cursor: isReverting ? 'not-allowed' : 'pointer',
              textAlign: 'left',
            }}
            onMouseEnter={(e) => {
              if (!isReverting) {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-subtle)';
              }
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = 'transparent';
            }}
          >
            <ArrowUturnLeftIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
            {isReverting ? 'Reverting...' : 'Revert Translation'}
          </button>
        </div>
      )}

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
            style={{
              backgroundColor: 'var(--hc-bg-card)',
              borderRadius: '12px',
              width: '480px',
              maxWidth: '90vw',
              boxShadow: '0 25px 50px -12px rgba(0, 0, 0, 0.25)',
              border: '1px solid #e5e7eb',
            }}
            onClick={e => e.stopPropagation()}
          >
            <div style={{
              padding: '20px',
              borderBottom: '1px solid #e5e7eb',
              backgroundColor: '#f9fafb',
              borderRadius: '12px 12px 0 0',
            }}>
              <h3 style={{
                margin: 0,
                fontSize: '18px',
                fontWeight: 600,
                color: '#111827',
              }}>
                {commitMode === 'selected' ? 'Commit Selected Files' : 'Commit All Changes'}
              </h3>
              <p style={{
                margin: '8px 0 0',
                fontSize: '13px',
                color: '#6b7280',
              }}>
                {commitMode === 'selected' ? selectedPaths.size : changes.length} file{(commitMode === 'selected' ? selectedPaths.size : changes.length) !== 1 ? 's' : ''} will be committed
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
                  color: '#374151',
                }}>
                  Commit Message
                </label>
                {llmConfig.available && (
                  <button
                    onClick={async () => {
                      if (changes.length === 0) return;
                      setIsGeneratingMessage(true);
                      try {
                        // Build a summary of changes for the LLM
                        let summary = `${changes.length} file(s) changed:\n\n`;
                        for (const change of changes) {
                          summary += `- ${change.filename} (${change.status})\n`;
                        }

                        const message = llmConfig.protocol === 'ollama'
                          ? await mtApi.generateCommitMessage(
                              summary,
                              llmConfig.endpoint,
                              llmConfig.model
                            )
                          : await mtApi.generateCommitMessageOpenAICompatible(
                              summary,
                              llmConfig.endpoint,
                              llmConfig.model,
                              llmConfig.apiKey
                            );
                        setCommitMessage(message);
                      } catch (err) {
                        console.error('Failed to generate message:', err);
                      } finally {
                        setIsGeneratingMessage(false);
                      }
                    }}
                    disabled={isGeneratingMessage || changes.length === 0}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: '6px',
                      padding: '6px 12px',
                      fontSize: '12px',
                      fontWeight: 500,
                      backgroundColor: isGeneratingMessage ? '#e5e7eb' : '#f3f4f6',
                      color: isGeneratingMessage ? '#9ca3af' : '#4b5563',
                      border: '1px solid #d1d5db',
                      borderRadius: '6px',
                      cursor: isGeneratingMessage || changes.length === 0 ? 'not-allowed' : 'pointer',
                    }}
                  >
                    <SparklesIcon aria-hidden="true" style={{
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
                placeholder={llmConfig.available ? "Describe the changes or click Generate..." : "Describe the changes..."}
                style={{
                  width: '100%',
                  height: '100px',
                  padding: '12px',
                  fontSize: '14px',
                  border: '1px solid #d1d5db',
                  borderRadius: '6px',
                  resize: 'vertical',
                  fontFamily: 'inherit',
                  backgroundColor: 'var(--hc-bg-card)',
                  color: '#111827',
                  boxSizing: 'border-box',
                }}
                autoFocus
              />
              {llmConfig.available && llmConfig.model && (
                <p style={{ fontSize: '11px', color: '#9ca3af', marginTop: '6px' }}>
                  Using {llmConfig.model} via {llmConfig.label} for suggestions
                </p>
              )}
            </div>

            <div style={{
              padding: '16px 20px',
              borderTop: '1px solid #e5e7eb',
              backgroundColor: '#f9fafb',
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
                  color: '#374151',
                  border: '1px solid #d1d5db',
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
                  backgroundColor: isCommitting || !commitMessage.trim() ? '#9ca3af' : '#1a73e8',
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

interface FileChangeRowProps {
  change: GitFileChange;
  isSelected: boolean;
  isExpanded: boolean;
  onToggle: () => void;
  onClick: () => void;
}

function FileChangeRow({ change, isSelected, isExpanded, onToggle, onClick }: FileChangeRowProps) {
  const getStatusIcon = () => {
    switch (change.status) {
      case 'added':
      case 'untracked':
        return <DocumentPlusIcon aria-hidden="true" style={{ width: '18px', height: '18px', color: '#10B981' }} />;
      case 'deleted':
        return <DocumentMinusIcon aria-hidden="true" style={{ width: '18px', height: '18px', color: '#EF4444' }} />;
      case 'modified':
        return <PencilIcon aria-hidden="true" style={{ width: '18px', height: '18px', color: '#F59E0B' }} />;
      default:
        return <DocumentTextIcon aria-hidden="true" style={{ width: '18px', height: '18px', color: 'var(--hc-text-subtle)' }} />;
    }
  };

  const getStatusColor = () => {
    switch (change.status) {
      case 'added':
      case 'untracked':
        return { bg: '#D1FAE5', text: '#065F46' };
      case 'deleted':
        return { bg: '#FEE2E2', text: '#991B1B' };
      case 'modified':
        return { bg: '#FEF3C7', text: '#92400E' };
      default:
        return { bg: 'var(--hc-bg-subtle)', text: 'var(--hc-text-subtle)' };
    }
  };

  const statusColors = getStatusColor();

  return (
    <div
      onClick={onClick}
      style={{
        padding: '10px 12px',
        marginBottom: '6px',
        border: isExpanded ? '2px solid var(--hc-primary)' : '1px solid var(--hc-border)',
        borderRadius: '8px',
        backgroundColor: isExpanded ? 'var(--hc-primary-subtle)' : isSelected ? 'rgba(26, 115, 232, 0.08)' : 'var(--hc-bg)',
        display: 'flex',
        alignItems: 'center',
        gap: '10px',
        cursor: 'pointer',
        transition: 'all 0.15s',
      }}
    >
      {/* Checkbox */}
      <div
        onClick={(e) => { e.stopPropagation(); onToggle(); }}
        style={{
          width: '18px',
          height: '18px',
          borderRadius: '4px',
          border: isSelected ? 'none' : '2px solid var(--hc-border)',
          backgroundColor: isSelected ? 'var(--hc-primary)' : 'var(--hc-bg)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          flexShrink: 0,
          cursor: 'pointer',
        }}
      >
        {isSelected && (
          <CheckIcon aria-hidden="true" style={{ width: '12px', height: '12px', color: 'white' }} />
        )}
      </div>

      {/* Status Icon */}
      {getStatusIcon()}

      {/* File Info */}
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{
          fontSize: '14px',
          fontWeight: 500,
          color: 'var(--hc-text)',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
        }}>
          {change.filename}
        </div>
        <div style={{
          fontSize: '12px',
          color: 'var(--hc-text-subtle)',
          fontFamily: 'monospace',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
        }}>
          {change.path}
        </div>
      </div>

      {/* Status Badge */}
      <span style={{
        fontSize: '11px',
        fontWeight: 500,
        padding: '4px 8px',
        borderRadius: '4px',
        backgroundColor: statusColors.bg,
        color: statusColors.text,
        textTransform: 'capitalize',
      }}>
        {change.status}
      </span>

      {/* Staged Badge */}
      {change.staged && (
        <span style={{
          fontSize: '11px',
          fontWeight: 500,
          color: 'var(--hc-success)',
          backgroundColor: 'var(--hc-success-subtle, #D1FAE5)',
          padding: '4px 8px',
          borderRadius: '4px',
        }}>
          Staged
        </span>
      )}
    </div>
  );
}

interface SegmentDiffRowProps {
  segment: SegmentDiff;
  onContextMenu?: (e: React.MouseEvent) => void;
}

function SegmentDiffRow({ segment, onContextMenu }: SegmentDiffRowProps) {
  const getChangeTypeStyle = () => {
    switch (segment.change_type) {
      case 'added':
        return { borderColor: '#10B981', bgColor: 'rgba(16, 185, 129, 0.05)' };
      case 'deleted':
        return { borderColor: '#EF4444', bgColor: 'rgba(239, 68, 68, 0.05)' };
      case 'modified':
      default:
        return { borderColor: '#F59E0B', bgColor: 'rgba(245, 158, 11, 0.05)' };
    }
  };

  const style = getChangeTypeStyle();
  const canRevert = segment.change_type === 'modified';

  return (
    <div
      onContextMenu={canRevert ? onContextMenu : undefined}
      style={{
        border: `1px solid ${style.borderColor}`,
        borderLeft: `4px solid ${style.borderColor}`,
        borderRadius: '6px',
        backgroundColor: style.bgColor,
        overflow: 'hidden',
        cursor: canRevert ? 'context-menu' : 'default',
      }}
      title={canRevert ? 'Right-click to revert' : undefined}
    >
      {/* Segment Header */}
      <div style={{
        padding: '8px 12px',
        backgroundColor: 'var(--hc-bg-subtle)',
        borderBottom: '1px solid var(--hc-border)',
        display: 'flex',
        alignItems: 'center',
        gap: '8px',
      }}>
        <span style={{
          fontSize: '11px',
          fontWeight: 600,
          color: 'var(--hc-text-subtle)',
          fontFamily: 'monospace',
        }}>
          #{segment.index + 1}
        </span>
        {segment.original_id && (
          <span style={{
            fontSize: '11px',
            color: 'var(--hc-text-subtle)',
            fontFamily: 'monospace',
          }}>
            ({segment.original_id})
          </span>
        )}
        <span style={{
          marginLeft: 'auto',
          fontSize: '10px',
          fontWeight: 600,
          textTransform: 'uppercase',
          color: style.borderColor,
        }}>
          {segment.change_type}
        </span>
      </div>

      {/* Source */}
      <div style={{
        padding: '8px 12px',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <div style={{
          fontSize: '10px',
          fontWeight: 600,
          color: 'var(--hc-text-subtle)',
          marginBottom: '4px',
          textTransform: 'uppercase',
        }}>
          Source
        </div>
        <div style={{
          fontSize: '13px',
          color: 'var(--hc-text)',
          lineHeight: 1.5,
        }}>
          {segment.source || <em style={{ color: 'var(--hc-text-subtle)' }}>Empty</em>}
        </div>
      </div>

      {/* Old Target (if different from new) */}
      {segment.change_type !== 'added' && (
        <div style={{
          padding: '8px 12px',
          backgroundColor: 'rgba(239, 68, 68, 0.08)',
          borderBottom: '1px solid var(--hc-border)',
        }}>
          <div style={{
            fontSize: '10px',
            fontWeight: 600,
            color: '#B91C1C',
            marginBottom: '4px',
            textTransform: 'uppercase',
          }}>
            − Previous
          </div>
          <div style={{
            fontSize: '13px',
            color: '#991B1B',
            lineHeight: 1.5,
            textDecoration: segment.change_type === 'deleted' ? 'none' : 'line-through',
            opacity: segment.change_type === 'deleted' ? 1 : 0.8,
          }}>
            {segment.old_target || <em style={{ color: 'var(--hc-text-subtle)' }}>Empty</em>}
          </div>
        </div>
      )}

      {/* New Target (if different from old) */}
      {segment.change_type !== 'deleted' && (
        <div style={{
          padding: '8px 12px',
          backgroundColor: 'rgba(16, 185, 129, 0.08)',
        }}>
          <div style={{
            fontSize: '10px',
            fontWeight: 600,
            color: '#047857',
            marginBottom: '4px',
            textTransform: 'uppercase',
          }}>
            + Current
          </div>
          <div style={{
            fontSize: '13px',
            color: '#065F46',
            lineHeight: 1.5,
          }}>
            {segment.new_target || <em style={{ color: 'var(--hc-text-subtle)' }}>Empty</em>}
          </div>
        </div>
      )}
    </div>
  );
}

interface RawDiffViewProps {
  diff: string;
}

function RawDiffView({ diff }: RawDiffViewProps) {
  const lines = diff.split('\n');

  return (
    <div style={{
      fontFamily: 'monospace',
      fontSize: '12px',
      lineHeight: '1.5',
      backgroundColor: 'var(--hc-bg-subtle)',
      borderRadius: '6px',
      border: '1px solid var(--hc-border)',
      overflow: 'hidden',
    }}>
      {lines.map((line, idx) => {
        const isHunkHeader = line.startsWith('@@');
        const isAddition = line.startsWith('+') && !isHunkHeader;
        const isDeletion = line.startsWith('-') && !isHunkHeader;

        let backgroundColor = 'transparent';
        let color = 'var(--hc-text)';
        let borderLeft = '3px solid transparent';

        if (isHunkHeader) {
          backgroundColor = 'var(--hc-bg)';
          color = 'var(--hc-primary)';
        } else if (isAddition) {
          backgroundColor = 'rgba(16, 185, 129, 0.1)';
          color = '#065F46';
          borderLeft = '3px solid #10B981';
        } else if (isDeletion) {
          backgroundColor = 'rgba(239, 68, 68, 0.1)';
          color = '#991B1B';
          borderLeft = '3px solid #EF4444';
        }

        return (
          <div
            key={idx}
            style={{
              padding: '2px 12px',
              backgroundColor,
              color,
              borderLeft,
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-all',
            }}
          >
            {line || '\u00A0'}
          </div>
        );
      })}
    </div>
  );
}
