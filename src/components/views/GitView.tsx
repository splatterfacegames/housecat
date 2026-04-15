/**
 * Git/Version History View
 *
 * Visual commit graph similar to GitKraken.
 */

import { useEffect, useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { gitApi } from '../../lib/api';
import type { CommitGraph, CommitInfo } from '../../types';
import {
  ArrowPathIcon,
  ArrowsRightLeftIcon,
} from '@heroicons/react/24/outline';

export function GitView() {
  const { currentProject } = useProjectStore();
  const [commitGraph, setCommitGraph] = useState<CommitGraph | null>(null);
  const [selectedCommit, setSelectedCommit] = useState<CommitInfo | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (currentProject) {
      loadCommitGraph();
    }
  }, [currentProject]);

  const loadCommitGraph = async () => {
    if (!currentProject) return;

    setIsLoading(true);
    setError(null);
    try {
      const graph = await gitApi.getCommitGraph(currentProject.path, 50);
      setCommitGraph(graph);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load history');
    } finally {
      setIsLoading(false);
    }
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

  return (
    <div style={{ height: '100%', display: 'flex' }}>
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
            onClick={loadCommitGraph}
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
          <div
            style={{
              padding: '16px',
              borderBottom: '1px solid var(--hc-border)',
            }}
          >
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
                flexWrap: 'wrap',
              }}
            >
              {commitGraph.branches.map((branch) => (
                <span
                  key={branch.name}
                  style={{
                    padding: '4px 8px',
                    fontSize: '12px',
                    borderRadius: '4px',
                    backgroundColor: branch.is_current
                      ? 'var(--hc-primary)'
                      : 'var(--hc-bg-card)',
                    color: branch.is_current
                      ? 'white'
                      : 'var(--hc-text-subtle)',
                  }}
                >
                  {branch.name}
                </span>
              ))}
            </div>
          </div>
        )}

        {/* Commit list */}
        <div style={{ flex: 1, overflowY: 'auto' }}>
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
                alignItems: 'center',
                justifyContent: 'center',
                height: '128px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              No version history yet
            </div>
          ) : (
            <div>
              {commitGraph.commits.map((node, index) => (
                <button
                  key={node.commit.id}
                  onClick={() => setSelectedCommit(node.commit)}
                  style={{
                    width: '100%',
                    textAlign: 'left',
                    padding: '16px',
                    backgroundColor: selectedCommit?.id === node.commit.id
                      ? 'var(--hc-primary-subtle)'
                      : 'transparent',
                    borderBottom: index < commitGraph.commits.length - 1
                      ? '1px solid var(--hc-border)'
                      : 'none',
                    border: 'none',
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
                  <div style={{ display: 'flex', alignItems: 'flex-start', gap: '16px' }}>
                    {/* Graph visualization placeholder */}
                    <div
                      style={{
                        width: '32px',
                        flexShrink: 0,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                      }}
                    >
                      <div
                        style={{
                          width: '12px',
                          height: '12px',
                          borderRadius: '50%',
                          backgroundColor: node.colors[0] || 'var(--hc-primary)',
                        }}
                      />
                    </div>

                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                        <span
                          style={{
                            fontFamily: 'monospace',
                            fontSize: '12px',
                            color: 'var(--hc-primary)',
                          }}
                        >
                          {node.commit.short_id}
                        </span>
                        {node.branch_name && (
                          <span
                            style={{
                              padding: '2px 6px',
                              fontSize: '12px',
                              backgroundColor: 'var(--hc-bg-card)',
                              borderRadius: '4px',
                              color: 'var(--hc-text-subtle)',
                            }}
                          >
                            {node.branch_name}
                          </span>
                        )}
                        {node.is_merge && (
                          <ArrowsRightLeftIcon
                            style={{
                              width: '16px',
                              height: '16px',
                              color: 'var(--hc-text-subtle)',
                            }}
                          />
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
                        {node.commit.message}
                      </div>
                      <div
                        style={{
                          fontSize: '12px',
                          color: 'var(--hc-text-subtlest)',
                          marginTop: '4px',
                        }}
                      >
                        {node.commit.author} · {formatTimestamp(node.commit.timestamp)}
                      </div>
                    </div>
                  </div>
                </button>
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
            padding: '16px',
            overflowY: 'auto',
          }}
        >
          <h3
            style={{
              fontWeight: 500,
              color: 'var(--hc-text)',
              marginBottom: '16px',
            }}
          >
            Commit Details
          </h3>

          <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label
                style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-subtlest)',
                  textTransform: 'uppercase',
                }}
              >
                SHA
              </label>
              <div
                style={{
                  fontFamily: 'monospace',
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  marginTop: '4px',
                }}
              >
                {selectedCommit.id}
              </div>
            </div>

            <div>
              <label
                style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-subtlest)',
                  textTransform: 'uppercase',
                }}
              >
                Message
              </label>
              <div
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  marginTop: '4px',
                  whiteSpace: 'pre-wrap',
                }}
              >
                {selectedCommit.message}
              </div>
            </div>

            <div>
              <label
                style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-subtlest)',
                  textTransform: 'uppercase',
                }}
              >
                Author
              </label>
              <div
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  marginTop: '4px',
                }}
              >
                {selectedCommit.author}
              </div>
            </div>

            <div>
              <label
                style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-subtlest)',
                  textTransform: 'uppercase',
                }}
              >
                Date
              </label>
              <div
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  marginTop: '4px',
                }}
              >
                {new Date(selectedCommit.timestamp).toLocaleString()}
              </div>
            </div>

            {selectedCommit.parent_ids.length > 0 && (
              <div>
                <label
                  style={{
                    fontSize: '12px',
                    color: 'var(--hc-text-subtlest)',
                    textTransform: 'uppercase',
                  }}
                >
                  Parents
                </label>
                <div
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    marginTop: '4px',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: '4px',
                  }}
                >
                  {selectedCommit.parent_ids.map((id) => (
                    <div
                      key={id}
                      style={{
                        fontFamily: 'monospace',
                        fontSize: '12px',
                      }}
                    >
                      {id.substring(0, 7)}
                    </div>
                  ))}
                </div>
              </div>
            )}

            <div
              style={{
                paddingTop: '16px',
                display: 'flex',
                gap: '8px',
              }}
            >
              <button
                style={{
                  flex: 1,
                  padding: '8px 12px',
                  fontSize: '14px',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  backgroundColor: 'transparent',
                  color: 'var(--hc-text)',
                  cursor: 'pointer',
                }}
                onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
              >
                Compare
              </button>
              <button
                style={{
                  flex: 1,
                  padding: '8px 12px',
                  fontSize: '14px',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  backgroundColor: 'transparent',
                  color: 'var(--hc-text)',
                  cursor: 'pointer',
                }}
                onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
              >
                Rollback
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function formatTimestamp(timestamp: string): string {
  const date = new Date(timestamp);
  const now = new Date();
  const diff = now.getTime() - date.getTime();
  const minutes = Math.floor(diff / 60000);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);

  if (minutes < 60) return `${minutes}m ago`;
  if (hours < 24) return `${hours}h ago`;
  if (days < 7) return `${days}d ago`;
  return date.toLocaleDateString();
}
