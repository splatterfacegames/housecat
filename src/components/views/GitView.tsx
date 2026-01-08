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
      <div className="h-full flex items-center justify-center text-surface-500 dark:text-surface-500">
        No project open
      </div>
    );
  }

  return (
    <div className="h-full flex">
      {/* Commit Graph */}
      <div className="flex-1 flex flex-col overflow-hidden">
        {/* Header */}
        <div className="p-4 border-b border-surface-300 dark:border-surface-600 flex items-center justify-between">
          <h2 className="text-lg font-medium text-surface-900 dark:text-surface-100">
            Version History
          </h2>
          <button
            onClick={loadCommitGraph}
            disabled={isLoading}
            className="p-2 rounded hover:bg-surface-200 dark:hover:bg-surface-600 text-surface-700 dark:text-surface-300 disabled:opacity-50"
            title="Refresh"
          >
            <ArrowPathIcon className={`w-5 h-5 ${isLoading ? 'animate-spin' : ''}`} />
          </button>
        </div>

        {/* Branches */}
        {commitGraph && commitGraph.branches.length > 0 && (
          <div className="p-4 border-b border-surface-300 dark:border-surface-600">
            <div className="flex items-center gap-2 flex-wrap">
              {commitGraph.branches.map((branch) => (
                <span
                  key={branch.name}
                  className={`px-2 py-1 text-xs rounded ${
                    branch.is_current
                      ? 'bg-primary dark:bg-primary-300 text-white'
                      : 'bg-surface-200 dark:bg-surface-800 text-surface-700 dark:text-surface-300'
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
            <div className="flex items-center justify-center h-32 text-surface-500 dark:text-surface-500">
              Loading history...
            </div>
          ) : error ? (
            <div className="flex flex-col items-center justify-center h-32 text-surface-500 dark:text-surface-500">
              <p className="text-red-600 dark:text-red-400">{error}</p>
              <button
                onClick={loadCommitGraph}
                className="mt-2 text-primary dark:text-primary-300 hover:underline text-sm"
              >
                Try again
              </button>
            </div>
          ) : !commitGraph || commitGraph.commits.length === 0 ? (
            <div className="flex items-center justify-center h-32 text-surface-500 dark:text-surface-500">
              No version history yet
            </div>
          ) : (
            <div className="divide-y divide-surface-300 dark:divide-surface-600">
              {commitGraph.commits.map((node) => (
                <button
                  key={node.commit.id}
                  onClick={() => setSelectedCommit(node.commit)}
                  className={`w-full text-left p-4 hover:bg-surface-200 dark:hover:bg-surface-600 transition-colors ${
                    selectedCommit?.id === node.commit.id
                      ? 'bg-primary/10 dark:bg-primary-300/10'
                      : ''
                  }`}
                >
                  <div className="flex items-start gap-4">
                    {/* Graph visualization placeholder */}
                    <div className="w-8 flex-shrink-0 flex items-center justify-center">
                      <div 
                        className="w-3 h-3 rounded-full bg-primary dark:bg-primary-300"
                        style={node.colors[0] ? { backgroundColor: node.colors[0] } : undefined}
                      />
                    </div>

                    <div className="flex-1 min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="font-mono text-xs text-primary dark:text-primary-300">
                          {node.commit.short_id}
                        </span>
                        {node.branch_name && (
                          <span className="px-1.5 py-0.5 text-xs bg-surface-200 dark:bg-surface-800 rounded">
                            {node.branch_name}
                          </span>
                        )}
                        {node.is_merge && (
                          <ArrowsRightLeftIcon className="w-4 h-4 text-surface-500 dark:text-surface-500" />
                        )}
                      </div>
                      <div className="text-sm text-surface-900 dark:text-surface-100 mt-1 truncate">
                        {node.commit.message}
                      </div>
                      <div className="text-xs text-surface-500 dark:text-surface-500 mt-1">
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
        <div className="w-96 border-l border-surface-300 dark:border-surface-600 p-4 overflow-y-auto">
          <h3 className="font-medium text-surface-900 dark:text-surface-100 mb-4">
            Commit Details
          </h3>

          <div className="space-y-4">
            <div>
              <label className="text-xs text-surface-500 dark:text-surface-500 uppercase">
                SHA
              </label>
              <div className="font-mono text-sm text-surface-900 dark:text-surface-100 mt-1">
                {selectedCommit.id}
              </div>
            </div>

            <div>
              <label className="text-xs text-surface-500 dark:text-surface-500 uppercase">
                Message
              </label>
              <div className="text-sm text-surface-900 dark:text-surface-100 mt-1 whitespace-pre-wrap">
                {selectedCommit.message}
              </div>
            </div>

            <div>
              <label className="text-xs text-surface-500 dark:text-surface-500 uppercase">
                Author
              </label>
              <div className="text-sm text-surface-900 dark:text-surface-100 mt-1">
                {selectedCommit.author}
              </div>
            </div>

            <div>
              <label className="text-xs text-surface-500 dark:text-surface-500 uppercase">
                Date
              </label>
              <div className="text-sm text-surface-900 dark:text-surface-100 mt-1">
                {new Date(selectedCommit.timestamp).toLocaleString()}
              </div>
            </div>

            {selectedCommit.parent_ids.length > 0 && (
              <div>
                <label className="text-xs text-surface-500 dark:text-surface-500 uppercase">
                  Parents
                </label>
                <div className="text-sm text-surface-900 dark:text-surface-100 mt-1 space-y-1">
                  {selectedCommit.parent_ids.map((id) => (
                    <div key={id} className="font-mono text-xs">
                      {id.substring(0, 7)}
                    </div>
                  ))}
                </div>
              </div>
            )}

            <div className="pt-4 flex gap-2">
              <button className="flex-1 px-3 py-2 text-sm border border-surface-300 dark:border-surface-600 rounded hover:bg-surface-200 dark:hover:bg-surface-600">
                Compare
              </button>
              <button className="flex-1 px-3 py-2 text-sm border border-surface-300 dark:border-surface-600 rounded hover:bg-surface-200 dark:hover:bg-surface-600">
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
