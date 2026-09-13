/**
 * Git/Version History View
 *
 * Visual commit graph similar to GitKraken.
 * Includes Changes tab for uncommitted translation changes.
 */

import { useEffect, useState, useRef, useMemo, useCallback } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { gitApi } from '../../lib/api';
import { errorMessage } from '../../lib/errors';
import { notifyGitChanged, onGitChanged } from '../../lib/gitEvents';
import type { CommitGraph, CommitInfo, GraphNode, ExtensionAnalysis } from '../../types';
import { ChangesPanel } from '../git/ChangesPanel';
import { BranchesPanel } from '../git/BranchesPanel';
import { ComparePanel } from '../git/ComparePanel';
import { RefreshCw as ArrowPathIcon, Undo2 as ArrowUturnLeftIcon, ArrowLeftRight as ArrowsRightLeftIcon, Check as CheckIcon, Clock as ClockIcon, Copy as DocumentDuplicateIcon, TriangleAlert as ExclamationTriangleIcon, SquarePen as PencilSquareIcon, X as XMarkIcon } from 'lucide-react';

// Row height for graph lines
const ROW_HEIGHT = 72;
const GRAPH_WIDTH = 80;
const NODE_RADIUS = 6;
const COLUMN_WIDTH = 24;

/**
 * SVG Graph Lines Component - Draws connections between commits
 */
function GraphLines({ commits }: { commits: GraphNode[] }) {
  const totalHeight = commits.length * ROW_HEIGHT;

  // Generate SVG paths for connections
  const paths = useMemo(() => {
    const result: { d: string; color: string; key: string }[] = [];

    commits.forEach((node, index) => {
      const y = index * ROW_HEIGHT + ROW_HEIGHT / 2;
      const x = 20 + node.column * COLUMN_WIDTH;

      node.connections.forEach((conn, connIdx) => {
        const nextIndex = index + 1;
        if (nextIndex < commits.length) {
          const nextY = nextIndex * ROW_HEIGHT + ROW_HEIGHT / 2;
          const nextX = 20 + conn.to_column * COLUMN_WIDTH;

          let d: string;
          if (conn.from_column === conn.to_column) {
            // Straight line
            d = `M ${x} ${y} L ${nextX} ${nextY}`;
          } else {
            // Curved line
            const midY = (y + nextY) / 2;
            d = `M ${x} ${y} C ${x} ${midY} ${nextX} ${midY} ${nextX} ${nextY}`;
          }

          result.push({
            d,
            color: conn.color || '#4285F4',
            key: `${node.commit.id}-${connIdx}`,
          });
        }
      });

      // Draw vertical line to next commit if same column
      if (index < commits.length - 1) {
        const nextNode = commits[index + 1];
        if (nextNode && node.column === nextNode.column) {
          const nextY = (index + 1) * ROW_HEIGHT + ROW_HEIGHT / 2;
          result.push({
            d: `M ${x} ${y} L ${x} ${nextY}`,
            color: node.colors[0] || '#4285F4',
            key: `${node.commit.id}-line`,
          });
        }
      }
    });

    return result;
  }, [commits]);

  return (
    <svg
      style={{
        position: 'absolute',
        top: 0,
        left: 0,
        width: GRAPH_WIDTH,
        height: totalHeight,
        pointerEvents: 'none',
      }}
    >
      {/* Draw lines first (behind nodes) */}
      {paths.map(({ d, color, key }) => (
        <path
          key={key}
          d={d}
          stroke={color}
          strokeWidth={2}
          fill="none"
          strokeLinecap="round"
        />
      ))}
    </svg>
  );
}

type ViewTab = 'changes' | 'history' | 'compare';

function currentProjectOwnership(fallbackProject: { id: string } | null, fallbackSession: number) {
  const store = useProjectStore as unknown as { getState?: () => { currentProject?: { id: string } | null; getProjectSessionToken?: () => number } };
  const snapshot = store.getState?.();
  return snapshot
    ? { projectId: snapshot.currentProject?.id, sessionToken: snapshot.getProjectSessionToken?.() ?? fallbackSession }
    : { projectId: fallbackProject?.id, sessionToken: fallbackSession };
}

export function GitView() {
  const { currentProject, getProjectSessionToken } = useProjectStore();
  const checkpointRevision = useUIStore((s) => s.checkpointRevision);
  const [activeTab, setActiveTab] = useState<ViewTab>('changes');
  const [commitGraph, setCommitGraph] = useState<CommitGraph | null>(null);
  const [selectedCommit, setSelectedCommit] = useState<CommitInfo | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [isRollingBack, setIsRollingBack] = useState(false);
  const [isRepo, setIsRepo] = useState<boolean | null>(null);
  const [isInitializing, setIsInitializing] = useState(false);
  const [untrackedExtensions, setUntrackedExtensions] = useState<ExtensionAnalysis[]>([]);
  const [mergeConflicts, setMergeConflicts] = useState<string[]>([]);
  const [isAbortingMerge, setIsAbortingMerge] = useState(false);
  const [lfsAvailable, setLfsAvailable] = useState(false);
  const [processingExtension, setProcessingExtension] = useState<string | null>(null);
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const mountedRef = useRef(true);
  const requestTokenRef = useRef(0);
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

  // A project/session boundary invalidates commit selection immediately; a
  // late graph response must never leave details for the previous project
  // visible in the new one.
  useEffect(() => {
    setSelectedCommit(null);
    setIsRollingBack(false);
  }, [currentProject?.id, projectSessionToken]);

  const checkAndLoadRepo = useCallback(async () => {
    if (!currentProject) return;
    const owner = { projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: ++requestTokenRef.current };
    const owns = () => { const latest = currentProjectOwnership(currentProject, owner.sessionToken); return mountedRef.current && owner.requestToken === requestTokenRef.current && latest.projectId === owner.projectId && latest.sessionToken === owner.sessionToken; };

    setIsLoading(true);
    setError(null);
    try {
      const repoExists = await gitApi.isRepo(currentProject.path);
      if (!owns()) return;
      setIsRepo(repoExists);
      if (repoExists) {
        const [graph, lfsCheck, extensions, conflicts] = await Promise.all([
          gitApi.getCommitGraph(currentProject.path, 100),
          gitApi.isLfsAvailable({
            notification: 'silent',
            operation: 'git-lfs-probe',
          }).catch(() => false),
          gitApi.analyzeExtensions(currentProject.path, {
            notification: 'silent',
            operation: 'git-extension-probe',
            context: { projectId: currentProject.id },
          }).catch(() => []),
          gitApi.mergeConflicts(currentProject.path).then((c) => c ?? []).catch(() => []),
        ]);
        if (!owns()) return;
        setCommitGraph(graph);
        setLfsAvailable(lfsCheck);
        setUntrackedExtensions(extensions);
        setMergeConflicts(conflicts);
      }
    } catch (err) {
      if (owns()) setError(err instanceof Error ? err.message : 'Failed to load history');
    } finally {
      if (owns()) setIsLoading(false);
    }
  }, [currentProject, projectSessionToken]);

  // Reloads on checkpointRevision as well, so a checkpoint created from the
  // dialog shows up in History without a manual refresh.
  useEffect(() => {
    if (currentProject) void checkAndLoadRepo();
  }, [currentProject, checkpointRevision, checkAndLoadRepo]);

  // Branch/compare operations elsewhere in the view announce themselves
  // through notifyGitChanged; reload the graph so it reflects them.
  useEffect(() => onGitChanged(() => void checkAndLoadRepo()), [checkAndLoadRepo]);

  const initializeRepo = async () => {
    if (!currentProject || isInitializing) return;
    const owner = { projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: ++requestTokenRef.current };
    const owns = () => { const latest = currentProjectOwnership(currentProject, owner.sessionToken); return mountedRef.current && owner.requestToken === requestTokenRef.current && latest.projectId === owner.projectId && latest.sessionToken === owner.sessionToken; };

    setIsInitializing(true);
    setError(null);
    try {
      await gitApi.init(currentProject.path);
      if (!owns()) return;
      setIsRepo(true);
      // Load the commit graph and check for extensions after initialization
      const [graph, lfsCheck, extensions] = await Promise.all([
        gitApi.getCommitGraph(currentProject.path, 100),
        gitApi.isLfsAvailable({
          notification: 'silent',
          operation: 'git-lfs-probe',
        }).catch(() => false),
        gitApi.analyzeExtensions(currentProject.path, {
          notification: 'silent',
          operation: 'git-extension-probe',
          context: { projectId: currentProject.id },
        }).catch(() => []),
      ]);
      if (!owns()) return;
      setCommitGraph(graph);
      setLfsAvailable(lfsCheck);
      setUntrackedExtensions(extensions);
    } catch (err) {
      if (owns()) setError(err instanceof Error ? err.message : 'Failed to initialize repository');
    } finally {
      if (owns()) setIsInitializing(false);
    }
  };

  const loadCommitGraph = async () => {
    if (!currentProject) return;
    const owner = { projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: ++requestTokenRef.current };
    const owns = () => { const latest = currentProjectOwnership(currentProject, owner.sessionToken); return mountedRef.current && owner.requestToken === requestTokenRef.current && latest.projectId === owner.projectId && latest.sessionToken === owner.sessionToken; };

    setIsLoading(true);
    setError(null);
    try {
      const graph = await gitApi.getCommitGraph(currentProject.path, 100);
      if (owns()) setCommitGraph(graph);
    } catch (err) {
      if (owns()) setError(err instanceof Error ? err.message : 'Failed to load history');
    } finally {
      if (owns()) setIsLoading(false);
    }
  };

  const handleRollback = async (commitId: string) => {
    if (!currentProject || isRollingBack) return;

    if (!confirm('Are you sure you want to rollback to this commit? Any uncommitted changes will be lost.')) {
      return;
    }

    const owner = { projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: ++requestTokenRef.current };
    const owns = () => { const latest = currentProjectOwnership(currentProject, owner.sessionToken); return mountedRef.current && owner.requestToken === requestTokenRef.current && latest.projectId === owner.projectId && latest.sessionToken === owner.sessionToken; };
    let completionRequestToken = owner.requestToken;
    setIsRollingBack(true);
    try {
      await gitApi.rollbackTo(currentProject.path, commitId);
      notifyGitChanged();
      if (owns()) {
        await loadCommitGraph();
        // The graph refresh is part of this rollback transaction and admits
        // its own request token. Keep ownership until that child request
        // settles, while still rejecting any newer independent request.
        completionRequestToken = requestTokenRef.current;
      }
    } catch (err) {
      if (owns()) setError(err instanceof Error ? err.message : 'Failed to rollback');
    } finally {
      const latest = currentProjectOwnership(currentProject, owner.sessionToken);
      if (mountedRef.current && completionRequestToken === requestTokenRef.current && latest.projectId === owner.projectId && latest.sessionToken === owner.sessionToken) setIsRollingBack(false);
    }
  };

  const handleAbortMerge = async () => {
    if (!currentProject || isAbortingMerge) return;
    if (!confirm('Abort the in-progress merge? The working tree returns to the last checkpoint and conflict markers are removed.')) {
      return;
    }
    setIsAbortingMerge(true);
    try {
      await gitApi.abortMerge(currentProject.path);
      setMergeConflicts([]);
      notifyGitChanged();
      await loadCommitGraph();
    } catch (err) {
      setError(errorMessage(err, 'Failed to abort merge'));
    } finally {
      setIsAbortingMerge(false);
    }
  };

  const copyCommitId = (id: string) => {
    navigator.clipboard.writeText(id);
  };

  const handleTrackExtension = async (extension: string, asLfs: boolean) => {
    if (!currentProject || processingExtension) return;

    const owner = { projectId: currentProject.id, sessionToken: projectSessionToken, requestToken: ++requestTokenRef.current };
    const owns = () => { const latest = currentProjectOwnership(currentProject, owner.sessionToken); return mountedRef.current && owner.requestToken === requestTokenRef.current && latest.projectId === owner.projectId && latest.sessionToken === owner.sessionToken; };
    setProcessingExtension(extension);
    try {
      if (asLfs) {
        await gitApi.trackExtensionLfs(currentProject.path, extension);
      } else {
        await gitApi.trackExtensionText(currentProject.path, extension);
      }
      // Remove the processed extension from the list
      if (owns()) setUntrackedExtensions((prev) => prev.filter((e) => e.extension !== extension));
    } catch (err) {
      if (owns()) setError(err instanceof Error ? err.message : `Failed to track extension: ${extension}`);
    } finally {
      if (owns()) setProcessingExtension(null);
    }
  };

  const formatFileSize = (bytes: number): string => {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  };

  if (!currentProject) {
    return (
      <div
        style={{
          height: '100%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--hc-text-subtle)',
        }}
      >
        No project open
      </div>
    );
  }

  // Show initialize option if not a git repo
  if (isRepo === false) {
    return (
      <div
        style={{
          height: '100%',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          padding: '32px',
          textAlign: 'center',
        }}
      >
        <div
          style={{
            width: '80px',
            height: '80px',
            borderRadius: '50%',
            backgroundColor: 'var(--hc-bg-subtle)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            marginBottom: '24px',
          }}
        >
          <svg
            width="40"
            height="40"
            viewBox="0 0 24 24"
            fill="none"
            stroke="var(--hc-text-subtle)"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <circle cx="12" cy="12" r="4" />
            <line x1="1.05" y1="12" x2="7" y2="12" />
            <line x1="17.01" y1="12" x2="22.96" y2="12" />
          </svg>
        </div>
        <h2
          style={{
            fontSize: '20px',
            fontWeight: 600,
            color: 'var(--hc-text)',
            marginBottom: '8px',
          }}
        >
          Version Control Not Initialized
        </h2>
        <p
          style={{
            fontSize: '14px',
            color: 'var(--hc-text-subtle)',
            marginBottom: '24px',
            maxWidth: '400px',
            lineHeight: 1.5,
          }}
        >
          Enable version control to track changes, create checkpoints, and rollback to previous versions of your translations.
        </p>
        {error && (
          <p
            style={{
              fontSize: '14px',
              color: 'var(--hc-danger)',
              marginBottom: '16px',
            }}
          >
            {error}
          </p>
        )}
        <button
          onClick={initializeRepo}
          disabled={isInitializing}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            padding: '12px 24px',
            fontSize: '14px',
            fontWeight: 500,
            backgroundColor: 'var(--hc-primary)',
            color: 'white',
            border: 'none',
            borderRadius: '6px',
            cursor: isInitializing ? 'not-allowed' : 'pointer',
            opacity: isInitializing ? 0.7 : 1,
          }}
        >
          {isInitializing ? (
            <>
              <ArrowPathIcon style={{ width: '16px', height: '16px', animation: 'spin 1s linear infinite' }} />
              Initializing...
            </>
          ) : (
            'Initialize Version Control'
          )}
        </button>
      </div>
    );
  }

  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      {/* Tabs */}
      <div style={{
        display: 'flex',
        gap: '0',
        borderBottom: '1px solid var(--hc-border)',
        backgroundColor: 'var(--hc-bg-subtle)',
      }}>
        <button
          onClick={() => setActiveTab('changes')}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            padding: '14px 20px',
            fontSize: '14px',
            fontWeight: 500,
            backgroundColor: activeTab === 'changes' ? 'var(--hc-bg)' : 'transparent',
            color: activeTab === 'changes' ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
            border: 'none',
            borderBottom: activeTab === 'changes' ? '2px solid var(--hc-primary)' : '2px solid transparent',
            cursor: 'pointer',
            marginBottom: '-1px',
          }}
        >
          <PencilSquareIcon style={{ width: '18px', height: '18px' }} />
          Changes
        </button>
        <button
          onClick={() => setActiveTab('history')}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            padding: '14px 20px',
            fontSize: '14px',
            fontWeight: 500,
            backgroundColor: activeTab === 'history' ? 'var(--hc-bg)' : 'transparent',
            color: activeTab === 'history' ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
            border: 'none',
            borderBottom: activeTab === 'history' ? '2px solid var(--hc-primary)' : '2px solid transparent',
            cursor: 'pointer',
            marginBottom: '-1px',
          }}
        >
          <ClockIcon style={{ width: '18px', height: '18px' }} />
          History
        </button>
        <button
          onClick={() => setActiveTab('compare')}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            padding: '14px 20px',
            fontSize: '14px',
            fontWeight: 500,
            backgroundColor: activeTab === 'compare' ? 'var(--hc-bg)' : 'transparent',
            color: activeTab === 'compare' ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
            border: 'none',
            borderBottom: activeTab === 'compare' ? '2px solid var(--hc-primary)' : '2px solid transparent',
            cursor: 'pointer',
            marginBottom: '-1px',
          }}
        >
          <ArrowsRightLeftIcon style={{ width: '18px', height: '18px' }} />
          Compare
        </button>
      </div>

      {/* Merge conflict banner — visible on every tab because a merge in
          progress makes the working tree unsafe to edit or commit from. */}
      {mergeConflicts.length > 0 && (
        <div
          role="alert"
          style={{
            padding: '12px 16px',
            borderBottom: '1px solid var(--hc-border)',
            backgroundColor: 'var(--hc-danger-subtle, #FEE2E2)',
            display: 'flex',
            alignItems: 'flex-start',
            gap: '12px',
          }}
        >
          <ExclamationTriangleIcon
            style={{
              width: '20px',
              height: '20px',
              color: 'var(--hc-danger)',
              flexShrink: 0,
              marginTop: '2px',
            }}
          />
          <div style={{ flex: 1 }}>
            <div style={{ fontSize: '14px', fontWeight: 600, color: 'var(--hc-text)' }}>
              Merge in progress — {mergeConflicts.length} conflicted file
              {mergeConflicts.length === 1 ? '' : 's'}
            </div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginTop: '4px' }}>
              {mergeConflicts.join(', ')}
            </div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginTop: '4px' }}>
              Resolve the conflicts in the files and commit, or abort the merge.
            </div>
          </div>
          <button
            onClick={handleAbortMerge}
            disabled={isAbortingMerge}
            style={{
              padding: '8px 16px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: 'var(--hc-danger)',
              color: 'white',
              border: 'none',
              borderRadius: '6px',
              cursor: isAbortingMerge ? 'not-allowed' : 'pointer',
              opacity: isAbortingMerge ? 0.7 : 1,
              flexShrink: 0,
            }}
          >
            {isAbortingMerge ? 'Aborting…' : 'Abort merge'}
          </button>
        </div>
      )}

      {/* Tab Content */}
      {activeTab === 'changes' ? (
        <ChangesPanel onCommitComplete={loadCommitGraph} />
      ) : activeTab === 'compare' ? (
        <ComparePanel
          projectPath={currentProject.path}
          branches={commitGraph?.branches ?? []}
        />
      ) : (
        <div style={{ flex: 1, display: 'flex', overflow: 'hidden' }}>
          {/* Commit Graph */}
          <div
            style={{
              flex: 1,
              display: 'flex',
              flexDirection: 'column',
              overflow: 'hidden',
            }}
          >
            {/* Header */}
            <div
              style={{
                padding: '16px',
                borderBottom: '1px solid var(--hc-border)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
              }}
            >
              <h2
                style={{
                  fontSize: '18px',
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                }}
              >
                Version History
              </h2>
              <button
                onClick={checkAndLoadRepo}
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
                onMouseEnter={(e) => {
                  if (!isLoading) e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                }}
                onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
              >
                <ArrowPathIcon
                  style={{
                    width: '20px',
                    height: '20px',
                    animation: isLoading ? 'spin 1s linear infinite' : 'none',
                  }}
                />
              </button>
            </div>

        {/* Branches */}
        {commitGraph && commitGraph.branches.length > 0 && (
          <BranchesPanel
            projectPath={currentProject.path}
            branches={commitGraph.branches}
            mergeInProgress={mergeConflicts.length > 0}
            onError={setError}
          />
        )}

        {/* Untracked Extensions Banner */}
        {untrackedExtensions.length > 0 && (
          <div
            style={{
              padding: '12px 16px',
              borderBottom: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-warning-subtle, #FEF3C7)',
            }}
          >
            <div
              style={{
                display: 'flex',
                alignItems: 'flex-start',
                gap: '12px',
              }}
            >
              <ExclamationTriangleIcon
                style={{
                  width: '20px',
                  height: '20px',
                  color: 'var(--hc-warning, #D97706)',
                  flexShrink: 0,
                  marginTop: '2px',
                }}
              />
              <div style={{ flex: 1 }}>
                <div
                  style={{
                    fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text)',
                    marginBottom: '8px',
                  }}
                >
                  New file types detected
                </div>
                <div
                  style={{
                    fontSize: '12px',
                    color: 'var(--hc-text-subtle)',
                    marginBottom: '12px',
                  }}
                >
                  Choose how to track these file extensions. {lfsAvailable ? 'LFS is recommended for large binary files.' : 'Git LFS is not installed - binary files will be tracked as regular files.'}
                </div>
                <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                  {untrackedExtensions.map((ext) => (
                    <div
                      key={ext.extension}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: '12px',
                        padding: '8px 12px',
                        backgroundColor: 'var(--hc-bg)',
                        borderRadius: '6px',
                        border: '1px solid var(--hc-border)',
                      }}
                    >
                      <div style={{ flex: 1, minWidth: 0 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                          <code
                            style={{
                              fontFamily: 'monospace',
                              fontSize: '13px',
                              fontWeight: 600,
                              color: 'var(--hc-primary)',
                              backgroundColor: 'var(--hc-primary-subtle)',
                              padding: '2px 8px',
                              borderRadius: '4px',
                            }}
                          >
                            *.{ext.extension}
                          </code>
                          <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                            {ext.file_count} file{ext.file_count !== 1 ? 's' : ''} · avg {formatFileSize(ext.avg_size)}
                          </span>
                          {ext.recommend_lfs && lfsAvailable && (
                            <span
                              style={{
                                fontSize: '11px',
                                fontWeight: 500,
                                color: 'var(--hc-warning, #D97706)',
                                backgroundColor: 'var(--hc-warning-subtle, #FEF3C7)',
                                padding: '2px 6px',
                                borderRadius: '4px',
                              }}
                            >
                              LFS recommended
                            </span>
                          )}
                        </div>
                        <div style={{ fontSize: '11px', color: 'var(--hc-text-subtlest)', marginTop: '4px' }}>
                          {ext.reason}
                        </div>
                      </div>
                      <div style={{ display: 'flex', gap: '6px', flexShrink: 0 }}>
                        <button
                          onClick={() => handleTrackExtension(ext.extension, false)}
                          disabled={processingExtension === ext.extension}
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: '4px',
                            padding: '6px 12px',
                            fontSize: '12px',
                            fontWeight: 500,
                            backgroundColor: 'var(--hc-bg-subtle)',
                            color: 'var(--hc-text)',
                            border: '1px solid var(--hc-border)',
                            borderRadius: '4px',
                            cursor: processingExtension === ext.extension ? 'not-allowed' : 'pointer',
                            opacity: processingExtension === ext.extension ? 0.6 : 1,
                          }}
                          title="Track as text file"
                        >
                          <CheckIcon style={{ width: '14px', height: '14px' }} />
                          Text
                        </button>
                        {lfsAvailable && (
                          <button
                            onClick={() => handleTrackExtension(ext.extension, true)}
                            disabled={processingExtension === ext.extension}
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: '4px',
                              padding: '6px 12px',
                              fontSize: '12px',
                              fontWeight: 500,
                              backgroundColor: ext.recommend_lfs ? 'var(--hc-primary)' : 'var(--hc-bg-subtle)',
                              color: ext.recommend_lfs ? 'white' : 'var(--hc-text)',
                              border: ext.recommend_lfs ? 'none' : '1px solid var(--hc-border)',
                              borderRadius: '4px',
                              cursor: processingExtension === ext.extension ? 'not-allowed' : 'pointer',
                              opacity: processingExtension === ext.extension ? 0.6 : 1,
                            }}
                            title="Track with Git LFS (for large/binary files)"
                          >
                            <CheckIcon style={{ width: '14px', height: '14px' }} />
                            LFS
                          </button>
                        )}
                        <button
                          onClick={() => setUntrackedExtensions((prev) => prev.filter((e) => e.extension !== ext.extension))}
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            padding: '6px',
                            backgroundColor: 'transparent',
                            color: 'var(--hc-text-subtle)',
                            border: 'none',
                            borderRadius: '4px',
                            cursor: 'pointer',
                          }}
                          title="Dismiss"
                        >
                          <XMarkIcon style={{ width: '14px', height: '14px' }} />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        )}

        {/* Commit list with graph */}
        <div ref={scrollContainerRef} style={{ flex: 1, overflowY: 'auto' }}>
          {isLoading ? (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                height: '128px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              Loading history...
            </div>
          ) : error ? (
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                height: '128px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              <p style={{ color: 'var(--hc-danger)' }}>{error}</p>
              <button
                onClick={loadCommitGraph}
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
          ) : !commitGraph || commitGraph.commits.length === 0 ? (
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                height: '200px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              <div style={{ fontSize: '48px', marginBottom: '16px', opacity: 0.5 }}>📝</div>
              <p>No version history yet</p>
              <p style={{ fontSize: '12px', marginTop: '8px' }}>
                Save your work to create checkpoints
              </p>
            </div>
          ) : (
            <div style={{ position: 'relative', minHeight: commitGraph.commits.length * ROW_HEIGHT }}>
              {/* SVG Graph Lines */}
              <GraphLines commits={commitGraph.commits} />

              {/* Commit Rows */}
              {commitGraph.commits.map((node) => (
                <div
                  key={node.commit.id}
                  onClick={() => setSelectedCommit(node.commit)}
                  style={{
                    position: 'relative',
                    height: ROW_HEIGHT,
                    display: 'flex',
                    alignItems: 'center',
                    paddingLeft: GRAPH_WIDTH,
                    paddingRight: '16px',
                    backgroundColor: selectedCommit?.id === node.commit.id
                      ? 'var(--hc-primary-subtle)'
                      : 'transparent',
                    borderBottom: '1px solid var(--hc-border)',
                    cursor: 'pointer',
                    transition: 'background-color 0.15s',
                  }}
                  onMouseEnter={(e) => {
                    if (selectedCommit?.id !== node.commit.id) {
                      e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                    }
                  }}
                  onMouseLeave={(e) => {
                    if (selectedCommit?.id !== node.commit.id) {
                      e.currentTarget.style.backgroundColor = 'transparent';
                    }
                  }}
                >
                  {/* Graph Node (dot) */}
                  <div
                    style={{
                      position: 'absolute',
                      left: 20 + node.column * COLUMN_WIDTH - NODE_RADIUS,
                      top: '50%',
                      transform: 'translateY(-50%)',
                      width: NODE_RADIUS * 2,
                      height: NODE_RADIUS * 2,
                      borderRadius: '50%',
                      backgroundColor: node.colors[0] || '#4285F4',
                      border: '2px solid var(--hc-bg)',
                      boxShadow: '0 0 0 2px ' + (node.colors[0] || '#4285F4'),
                      zIndex: 1,
                    }}
                  />

                  {/* Commit Info */}
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                      <span
                        style={{
                          fontFamily: 'monospace',
                          fontSize: '12px',
                          color: node.colors[0] || 'var(--hc-primary)',
                          fontWeight: 600,
                        }}
                      >
                        {node.commit.short_id}
                      </span>
                      {node.branch_name && (
                        <span
                          style={{
                            padding: '2px 8px',
                            fontSize: '11px',
                            fontWeight: 500,
                            backgroundColor: node.colors[0] || 'var(--hc-primary)',
                            borderRadius: '10px',
                            color: 'white',
                          }}
                        >
                          {node.branch_name}
                        </span>
                      )}
                      {node.is_merge && (
                        <span
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: '4px',
                            fontSize: '11px',
                            color: 'var(--hc-text-subtle)',
                          }}
                        >
                          <ArrowsRightLeftIcon style={{ width: '14px', height: '14px' }} />
                          merge
                        </span>
                      )}
                    </div>
                    <div
                      style={{
                        fontSize: '14px',
                        color: 'var(--hc-text)',
                        marginTop: '4px',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {node.commit.message.split('\n')[0]}
                    </div>
                    <div
                      style={{
                        fontSize: '12px',
                        color: 'var(--hc-text-subtlest)',
                        marginTop: '2px',
                      }}
                    >
                      {node.commit.author} · {formatTimestamp(node.commit.timestamp)}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Commit Details */}
      {selectedCommit && (
        <div
          style={{
            width: '384px',
            borderLeft: '1px solid var(--hc-border)',
            display: 'flex',
            flexDirection: 'column',
            backgroundColor: 'var(--hc-bg-subtle)',
          }}
        >
          {/* Details Header */}
          <div
            style={{
              padding: '16px',
              borderBottom: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg)',
            }}
          >
            <h3
              style={{
                fontWeight: 500,
                color: 'var(--hc-text)',
                margin: 0,
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
              }}
            >
              Commit Details
              <span
                style={{
                  fontFamily: 'monospace',
                  fontSize: '12px',
                  color: 'var(--hc-primary)',
                  backgroundColor: 'var(--hc-primary-subtle)',
                  padding: '2px 8px',
                  borderRadius: '4px',
                }}
              >
                {selectedCommit.short_id}
              </span>
            </h3>
          </div>

          {/* Details Content */}
          <div style={{ flex: 1, padding: '16px', overflowY: 'auto' }}>
            <div style={{ display: 'flex', flexDirection: 'column', gap: '20px' }}>
              {/* SHA with copy button */}
              <div>
                <label
                  style={{
                    fontSize: '11px',
                    fontWeight: 600,
                    color: 'var(--hc-text-subtlest)',
                    textTransform: 'uppercase',
                    letterSpacing: '0.5px',
                  }}
                >
                  SHA
                </label>
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: '8px',
                    marginTop: '6px',
                  }}
                >
                  <code
                    style={{
                      fontFamily: 'monospace',
                      fontSize: '13px',
                      color: 'var(--hc-text)',
                      backgroundColor: 'var(--hc-bg)',
                      padding: '6px 10px',
                      borderRadius: '4px',
                      flex: 1,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {selectedCommit.id}
                  </code>
                  <button
                    onClick={() => copyCommitId(selectedCommit.id)}
                    style={{
                      padding: '6px',
                      borderRadius: '4px',
                      backgroundColor: 'var(--hc-bg)',
                      border: '1px solid var(--hc-border)',
                      cursor: 'pointer',
                      color: 'var(--hc-text-subtle)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                    }}
                    title="Copy SHA"
                  >
                    <DocumentDuplicateIcon style={{ width: '16px', height: '16px' }} />
                  </button>
                </div>
              </div>

              {/* Message */}
              <div>
                <label
                  style={{
                    fontSize: '11px',
                    fontWeight: 600,
                    color: 'var(--hc-text-subtlest)',
                    textTransform: 'uppercase',
                    letterSpacing: '0.5px',
                  }}
                >
                  Message
                </label>
                <div
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    marginTop: '6px',
                    whiteSpace: 'pre-wrap',
                    lineHeight: 1.5,
                    backgroundColor: 'var(--hc-bg)',
                    padding: '10px 12px',
                    borderRadius: '4px',
                  }}
                >
                  {selectedCommit.message}
                </div>
              </div>

              {/* Author */}
              <div>
                <label
                  style={{
                    fontSize: '11px',
                    fontWeight: 600,
                    color: 'var(--hc-text-subtlest)',
                    textTransform: 'uppercase',
                    letterSpacing: '0.5px',
                  }}
                >
                  Author
                </label>
                <div
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    marginTop: '6px',
                  }}
                >
                  {selectedCommit.author}
                </div>
              </div>

              {/* Date */}
              <div>
                <label
                  style={{
                    fontSize: '11px',
                    fontWeight: 600,
                    color: 'var(--hc-text-subtlest)',
                    textTransform: 'uppercase',
                    letterSpacing: '0.5px',
                  }}
                >
                  Date
                </label>
                <div
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    marginTop: '6px',
                  }}
                >
                  {new Date(selectedCommit.timestamp).toLocaleString()}
                </div>
              </div>

              {/* Parents */}
              {selectedCommit.parent_ids.length > 0 && (
                <div>
                  <label
                    style={{
                      fontSize: '11px',
                      fontWeight: 600,
                      color: 'var(--hc-text-subtlest)',
                      textTransform: 'uppercase',
                      letterSpacing: '0.5px',
                    }}
                  >
                    Parent{selectedCommit.parent_ids.length > 1 ? 's' : ''}
                  </label>
                  <div
                    style={{
                      marginTop: '6px',
                      display: 'flex',
                      flexDirection: 'column',
                      gap: '4px',
                    }}
                  >
                    {selectedCommit.parent_ids.map((id) => (
                      <code
                        key={id}
                        style={{
                          fontFamily: 'monospace',
                          fontSize: '12px',
                          color: 'var(--hc-primary)',
                          backgroundColor: 'var(--hc-bg)',
                          padding: '4px 8px',
                          borderRadius: '4px',
                          display: 'inline-block',
                          width: 'fit-content',
                        }}
                      >
                        {id.substring(0, 7)}
                      </code>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Actions Footer */}
          <div
            style={{
              padding: '16px',
              borderTop: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg)',
              display: 'flex',
              gap: '8px',
            }}
          >
            <button
              onClick={() => handleRollback(selectedCommit.id)}
              disabled={isRollingBack}
              style={{
                flex: 1,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                gap: '8px',
                padding: '10px 16px',
                fontSize: '14px',
                fontWeight: 500,
                border: 'none',
                borderRadius: '6px',
                backgroundColor: 'var(--hc-warning)',
                color: 'white',
                cursor: isRollingBack ? 'not-allowed' : 'pointer',
                opacity: isRollingBack ? 0.7 : 1,
              }}
            >
              <ArrowUturnLeftIcon style={{ width: '16px', height: '16px' }} />
              {isRollingBack ? 'Rolling back...' : 'Rollback to this commit'}
            </button>
          </div>
        </div>
      )}
        </div>
      )}
    </div>
  );
}

function formatTimestamp(timestamp: string): string {
  const date = new Date(timestamp);
  const now = new Date();
  const diff = now.getTime() - date.getTime();
  const seconds = Math.floor(diff / 1000);
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);

  if (seconds < 60) return 'just now';
  if (minutes < 60) return `${minutes}m ago`;
  if (hours < 24) return `${hours}h ago`;
  if (days < 7) return `${days}d ago`;
  if (days < 30) return `${Math.floor(days / 7)}w ago`;
  return date.toLocaleDateString();
}
