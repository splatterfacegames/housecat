/**
 * Auto File Importer Component
 *
 * Polls for untracked files in the project git repository and auto-imports them.
 * Uses libgit2 status instead of file system watcher for reliability on all platforms.
 * Shows brief toast notifications when files are imported.
 * Batches commits with a grace period to avoid one commit per file.
 */

import { useEffect, useState, useCallback, useRef } from 'react';
import type { UntrackedFile } from '../../types/git';
import { useProjectStore } from '../../stores/projectStore';
import { gitApi, watcherApi } from '../../lib/api';
import { isTauri } from '../../lib/tauri';
import { Archive as ArchiveBoxIcon, CircleCheck as CheckCircleIcon, CircleX as XCircleIcon } from 'lucide-react';
// Poll interval in milliseconds
const POLL_INTERVAL = 5000; // 5 seconds
const TOAST_DURATION = 3000; // 3 seconds
const COMMIT_GRACE_PERIOD = 15000; // 15 seconds after last import before committing

interface ImportToast {
  id: string;
  filename: string;
  success: boolean;
  message?: string;
  isCommit?: boolean;
}

interface PendingCheckpointFile {
  filename: string;
  owner: { projectId: string; sessionToken: number; path: string };
}

export function NewFilesNotification() {
  const { currentProject, files, importFile, isImportOperationOwned, getProjectSessionToken } = useProjectStore();
  const [toasts, setToasts] = useState<ImportToast[]>([]);
  const importingRef = useRef<Set<string>>(new Set());
  const pollTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const commitTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingCheckpointFilesRef = useRef<PendingCheckpointFile[]>([]);
  const checkpointInFlightRef = useRef(false);
  const projectSessionToken = getProjectSessionToken();

  // Show a toast notification
  const showToast = useCallback((filename: string, success: boolean, message?: string, isCommit?: boolean) => {
    const id = `${filename}-${Date.now()}`;
    const toast: ImportToast = { id, filename, success };
    if (message) toast.message = message;
    if (isCommit) toast.isCommit = isCommit;
    setToasts(prev => [...prev, toast]);

    // Auto-remove after duration
    setTimeout(() => {
      setToasts(prev => prev.filter(t => t.id !== id));
    }, TOAST_DURATION);
  }, []);

  // Create a checkpoint commit for imported files
  const createCheckpoint = useCallback(async () => {
    if (checkpointInFlightRef.current) return;
    const pending = pendingCheckpointFilesRef.current;
    const owner = pending[0]?.owner;
    if (!owner) return;
    if (getProjectSessionToken() !== owner.sessionToken || useProjectStore.getState().currentProject?.id !== owner.projectId) {
      // A pending result belongs to a detached session. It must not leak into
      // a later project/session, even if that project has the same ID.
      pendingCheckpointFilesRef.current = [];
      return;
    }

    const files = pendingCheckpointFilesRef.current
      .filter(file => file.owner.projectId === owner.projectId && file.owner.sessionToken === owner.sessionToken);
    pendingCheckpointFilesRef.current = pendingCheckpointFilesRef.current.slice(files.length);
    checkpointInFlightRef.current = true;

    try {
      const message = files.length === 1
        ? `Import ${files[0]?.filename ?? 'file'}`
        : `Import ${files.length} files`;

      await gitApi.createCheckpoint(owner.path, message, {
        notification: 'silent',
        operation: 'auto-import-checkpoint',
      });
      if (getProjectSessionToken() !== owner.sessionToken || useProjectStore.getState().currentProject?.id !== owner.projectId) return;
      showToast(`${files.length} file${files.length > 1 ? 's' : ''}`, true, 'Checkpoint created', true);
    } catch {
      console.error('[AutoImport] checkpoint failed');
      // Don't show error toast for this - it's a background operation
    } finally {
      checkpointInFlightRef.current = false;
      // Results that settle while the checkpoint is in flight need their own
      // grace-period timer; never let an in-flight request consume them.
      if (pendingCheckpointFilesRef.current.length > 0 && !commitTimeoutRef.current) {
        commitTimeoutRef.current = setTimeout(() => {
          commitTimeoutRef.current = null;
          void createCheckpoint();
        }, COMMIT_GRACE_PERIOD);
      }
    }
  }, [getProjectSessionToken, showToast]);

  // Schedule a commit after grace period
  const scheduleCommit = useCallback(() => {
    // Clear existing timeout
    if (commitTimeoutRef.current) {
      clearTimeout(commitTimeoutRef.current);
    }

    // Schedule new commit
    commitTimeoutRef.current = setTimeout(() => {
      commitTimeoutRef.current = null;
      void createCheckpoint();
    }, COMMIT_GRACE_PERIOD);
  }, [createCheckpoint]);

  // Discard pending checkpoint work only when the project/session changes or
  // the component unmounts. Polling dependencies can change after a durable
  // import and must not cancel that import's checkpoint promise.
  useEffect(() => () => {
    if (commitTimeoutRef.current) {
      clearTimeout(commitTimeoutRef.current);
      commitTimeoutRef.current = null;
    }
    pendingCheckpointFilesRef.current = [];
  }, [currentProject?.id, projectSessionToken]);

  // Auto-import a file
  const autoImport = useCallback(async (file: UntrackedFile, expectedProjectId: string, expectedSessionToken: number) => {
    // Skip if already importing this file
    if (importingRef.current.has(file.path)) return;

    importingRef.current.add(file.path);
    const projectId = expectedProjectId;

    try {
      const result = await importFile(file.path, { projectId, sessionToken: expectedSessionToken });
      const activeProject = useProjectStore.getState().currentProject;
      if (!result.file_id || activeProject?.id !== projectId || getProjectSessionToken() !== expectedSessionToken) return;

      // UI ownership is intentionally separate from durable success. A newer
      // import may own selection/toasts while this result still needs its
      // checkpoint promise fulfilled.
      if (result.owned && isImportOperationOwned(result.operationToken, projectId)) {
        showToast(file.filename, true);
      }

      pendingCheckpointFilesRef.current.push({
        filename: file.filename,
        owner: { projectId, sessionToken: expectedSessionToken, path: activeProject.path },
      });
      scheduleCommit();
    } catch (error) {
      if (useProjectStore.getState().currentProject?.id !== projectId || getProjectSessionToken() !== expectedSessionToken) return;
      console.error('[AutoImport] import failed');
      showToast(file.filename, false, error instanceof Error ? error.message : 'Import failed');
    } finally {
      importingRef.current.delete(file.path);
    }
  }, [getProjectSessionToken, importFile, isImportOperationOwned, showToast, scheduleCommit]);

  // Check for untracked files and auto-import them
  const checkAndImport = useCallback(async () => {
    if (!currentProject?.path) return;

    const projectId = currentProject.id;
    const sessionToken = getProjectSessionToken();
    const projectPath = currentProject.path;

    try {
      const untracked = await gitApi.getUntrackedFiles(projectPath, {
        notification: 'silent',
        operation: 'auto-import-scan',
      });
      if (useProjectStore.getState().currentProject?.id !== projectId || getProjectSessionToken() !== sessionToken) return;
      const known = new Set(
        files.map((f) => f.relative_path.split(/[/\\]/).pop() || f.filename)
      );

      // Auto-import each file the project doesn't already track
      for (const file of untracked) {
        if (known.has(file.filename)) continue;
        void autoImport(file, projectId, sessionToken);
      }
    } catch {
      // Silently fail - project may not be a git repo
      console.debug('[AutoImport] scan failed');
    }
  }, [currentProject?.id, currentProject?.path, files, autoImport, getProjectSessionToken]);

  // Set up polling
  useEffect(() => {
    if (!currentProject?.path) {
      return;
    }

    // Initial check
    checkAndImport();

    // Set up periodic polling
    const poll = () => {
      pollTimeoutRef.current = setTimeout(() => {
        checkAndImport();
        poll();
      }, POLL_INTERVAL);
    };
    poll();

    // Also check on window focus
    const handleFocus = () => {
      checkAndImport();
    };
    window.addEventListener('focus', handleFocus);

    return () => {
      if (pollTimeoutRef.current) {
        clearTimeout(pollTimeoutRef.current);
      }
      window.removeEventListener('focus', handleFocus);
    };
  }, [currentProject?.path, currentProject?.id, checkAndImport]);

  // The folder watcher. The backend has always been able to watch a project
  // folder and emit `new-files-detected`, but nothing started it and nothing
  // listened, so a dropped file waited for the next poll. Start it for the open
  // project and rescan the moment it reports a file. Polling stays as the
  // fallback (browser mode, a folder the watcher cannot open).
  const checkAndImportRef = useRef(checkAndImport);
  useEffect(() => {
    checkAndImportRef.current = checkAndImport;
  }, [checkAndImport]);
  const watchedProjectId = currentProject?.id;
  const watchedProjectPath = currentProject?.path;
  useEffect(() => {
    if (!watchedProjectId || !watchedProjectPath || !isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void (async () => {
      try {
        const { listen } = await import('@tauri-apps/api/event');
        const stop = await listen('new-files-detected', () => {
          void checkAndImportRef.current();
        });
        if (disposed) {
          stop();
          return;
        }
        unlisten = stop;
        await watcherApi.startWatching(watchedProjectId, watchedProjectPath);
      } catch {
        console.debug('[AutoImport] folder watcher unavailable; polling only');
      }
    })();
    return () => {
      disposed = true;
      unlisten?.();
      void watcherApi.stopWatching(watchedProjectId).catch(() => {});
    };
  }, [watchedProjectId, watchedProjectPath]);

  // Don't render anything if no toasts
  if (toasts.length === 0) {
    return null;
  }

  return (
    <div
      style={{
        position: 'fixed',
        bottom: '24px',
        right: '24px',
        display: 'flex',
        flexDirection: 'column',
        gap: '8px',
        zIndex: 1000,
      }}
    >
      {toasts.map((toast) => (
        <div
          key={toast.id}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '10px',
            padding: '12px 16px',
            backgroundColor: toast.isCommit
              ? 'var(--hc-primary-subtle, #e0f2fe)'
              : toast.success
                ? 'var(--hc-success-subtle, #dcfce7)'
                : 'var(--hc-error-subtle, #fee2e2)',
            borderRadius: '8px',
            boxShadow: '0 4px 12px rgba(0, 0, 0, 0.1)',
            border: `1px solid ${
              toast.isCommit
                ? 'var(--hc-primary, #1a73e8)'
                : toast.success
                  ? 'var(--hc-success, #22c55e)'
                  : 'var(--hc-error, #ef4444)'
            }`,
            animation: 'slideIn 0.2s ease-out',
          }}
        >
          {toast.isCommit ? (
            <ArchiveBoxIcon
              style={{ width: '20px', height: '20px', color: 'var(--hc-primary, #1a73e8)', flexShrink: 0 }}
            />
          ) : toast.success ? (
            <CheckCircleIcon
              style={{ width: '20px', height: '20px', color: 'var(--hc-success, #22c55e)', flexShrink: 0 }}
            />
          ) : (
            <XCircleIcon
              style={{ width: '20px', height: '20px', color: 'var(--hc-error, #ef4444)', flexShrink: 0 }}
            />
          )}
          <div>
            <div
              style={{
                fontSize: '13px',
                fontWeight: 500,
                color: 'var(--hc-text)',
              }}
            >
              {toast.isCommit
                ? `Saved ${toast.filename}`
                : toast.success
                  ? `Imported ${toast.filename}`
                  : `Failed to import ${toast.filename}`}
            </div>
            {toast.message && (
              <div
                style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-subtle)',
                  marginTop: '2px',
                }}
              >
                {toast.message}
              </div>
            )}
          </div>
        </div>
      ))}
    </div>
  );
}
