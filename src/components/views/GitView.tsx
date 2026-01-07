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
      <div className="h-full flex items-center justify-center text-[var(--text-muted)]">
        No project open
      </div>
    );
  }

  return (
    <div className="h-full flex">
      {/* Commit Graph */}
      <div className="flex-1 flex flex-col overflow-hidden">
        {/* Header */}
        <div className="p-4 border-b border-[var(--border-color)] flex items-center justify-between">
          <h2 className="text-lg font-medium text-[var(--text-primary)]">
            Version History
          </h2>
          <button
            onClick={loadCommitGraph}
            disabled={isLoading}
            className="p-2 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] disabled:opacity-50"
            title="Refresh"
          >
            <ArrowPathIcon className={`w-5 h-5 ${isLoading ? 'animate-spin' : ''}`} />
          </button>
        </div>

        {/* Branches */}
        {commitGraph && commitGraph.branches.length > 0 && (
          <div className="p-4 border-b border-[var(--border-color)]">
            <div className="flex items-center gap-2 flex-wrap">
              {commitGraph.branches.map((branch) => (
                <span
                  key={branch.name}
                  className={`px-2 py-1 text-xs rounded ${
                    branch.is_current
                      ? 'bg-[var(--accent-primary)] text-white'
                      : 'bg-[var(--bg-tertiary)] text-[var(--text-secondary)]'
                  }`}
                >
                  {branch.name}
                </span>
              ))}
            </div>
          </div>
        )}

        {/* Commit list */}
        <div className="flex-1 overflow-y-auto">
          {isLoading ? (
            <div className="flex items-center justify-center h-32 text-[var(--text-muted)]">
              Loading history...
            </div>
          ) : error ? (
            <div className="flex flex-col items-center justify-center h-32 text-[var(--text-muted)]">
              <p className="text-[var(--accent-error)]">{error}</p>
              <button
                onClick={loadCommitGraph}
                className="mt-2 text-[var(--accent-primary)] hover:underline text-sm"
              >
                Try again
              </button>
            </div>
          ) : !commitGraph || commitGraph.commits.length === 0 ? (
            <div className="flex items-center justify-center h-32 text-[var(--text-muted)]">
              No version history yet
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-color)]">
              {commitGraph.commits.map((node) => (
                <button
                  key={node.commit.id}
                  onClick={() => setSelectedCommit(node.commit)}
                  className={`w-full text-left p-4 hover:bg-[var(--bg-hover)] transition-colors ${
                    selectedCommit?.id === node.commit.id
                      ? 'bg-[var(--accent-primary)] bg-opacity-10'
                      : ''
                  }`}
                >
                  <div className="flex items-start gap-4">
                    {/* Graph visualization placeholder */}
                    <div className="w-8 flex-shrink-0 flex items-center justify-center">
                      <div 
                        className="w-3 h-3 rounded-full"
                        style={{ 
                          backgroundColor: node.colors[0] || 'var(--accent-primary)'
                        }}
                      />
                    </div>

                    <div className="flex-1 min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="font-mono text-xs text-[var(--accent-primary)]">
                          {node.commit.short_id}
                        </span>
                        {node.branch_name && (
                          <span className="px-1.5 py-0.5 text-xs bg-[var(--bg-tertiary)] rounded">
                            {node.branch_name}
                          </span>
                        )}
                        {node.is_merge && (
                          <ArrowsRightLeftIcon className="w-4 h-4 text-[var(--text-muted)]" />
                        )}
                      </div>
                      <div className="text-sm text-[var(--text-primary)] mt-1 truncate">
                        {node.commit.message}
                      </div>
                      <div className="text-xs text-[var(--text-muted)] mt-1">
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
        <div className="w-96 border-l border-[var(--border-color)] p-4 overflow-y-auto">
          <h3 className="font-medium text-[var(--text-primary)] mb-4">
            Commit Details
          </h3>

          <div className="space-y-4">
            <div>
              <label className="text-xs text-[var(--text-muted)] uppercase">
                SHA
              </label>
              <div className="font-mono text-sm text-[var(--text-primary)] mt-1">
                {selectedCommit.id}
              </div>
            </div>

            <div>
              <label className="text-xs text-[var(--text-muted)] uppercase">
                Message
              </label>
              <div className="text-sm text-[var(--text-primary)] mt-1 whitespace-pre-wrap">
                {selectedCommit.message}
              </div>
            </div>

            <div>
              <label className="text-xs text-[var(--text-muted)] uppercase">
                Author
              </label>
              <div className="text-sm text-[var(--text-primary)] mt-1">
                {selectedCommit.author}
              </div>
            </div>

            <div>
              <label className="text-xs text-[var(--text-muted)] uppercase">
                Date
              </label>
              <div className="text-sm text-[var(--text-primary)] mt-1">
                {new Date(selectedCommit.timestamp).toLocaleString()}
              </div>
            </div>

            {selectedCommit.parent_ids.length > 0 && (
              <div>
                <label className="text-xs text-[var(--text-muted)] uppercase">
                  Parents
                </label>
                <div className="text-sm text-[var(--text-primary)] mt-1 space-y-1">
                  {selectedCommit.parent_ids.map((id) => (
                    <div key={id} className="font-mono text-xs">
                      {id.substring(0, 7)}
                    </div>
                  ))}
                </div>
              </div>
            )}

            <div className="pt-4 flex gap-2">
              <button className="flex-1 px-3 py-2 text-sm border border-[var(--border-color)] rounded hover:bg-[var(--bg-hover)]">
                Compare
              </button>
              <button className="flex-1 px-3 py-2 text-sm border border-[var(--border-color)] rounded hover:bg-[var(--bg-hover)]">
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
