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
import { gitApi } from '../../lib/api';
import {
  CheckCircleIcon,
  XCircleIcon,
  ArchiveBoxIcon,
} from '@heroicons/react/24/outline';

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

export function NewFilesNotification() {
  const { currentProject, files, importFile, isImportOperationOwned } = useProjectStore();
  const [toasts, setToasts] = useState<ImportToast[]>([]);
  const importingRef = useRef<Set<string>>(new Set());
  const pollTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const commitTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const importedFilesRef = useRef<string[]>([]);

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
    if (!currentProject?.path || importedFilesRef.current.length === 0) return;

    const files = importedFilesRef.current;
    importedFilesRef.current = [];

    try {
      const message = files.length === 1
        ? `Import ${files[0]}`
        : `Import ${files.length} files`;

      console.log('[AutoImport] Creating checkpoint:', message);
      await gitApi.createCheckpoint(currentProject.path, message, {
        notification: 'silent',
        operation: 'auto-import-checkpoint',
      });
      showToast(`${files.length} file${files.length > 1 ? 's' : ''}`, true, 'Checkpoint created', true);
    } catch (error) {
      console.error('[AutoImport] Failed to create checkpoint:', error);
      // Don't show error toast for this - it's a background operation
    }
  }, [currentProject?.path, showToast]);

  // Schedule a commit after grace period
  const scheduleCommit = useCallback(() => {
    // Clear existing timeout
    if (commitTimeoutRef.current) {
      clearTimeout(commitTimeoutRef.current);
    }

    // Schedule new commit
    commitTimeoutRef.current = setTimeout(() => {
      createCheckpoint();
    }, COMMIT_GRACE_PERIOD);
  }, [createCheckpoint]);

  // Auto-import a file
  const autoImport = useCallback(async (file: UntrackedFile) => {
    // Skip if already importing this file
    if (importingRef.current.has(file.path)) return;

    importingRef.current.add(file.path);
    const projectId = currentProject?.id;

    try {
      console.log('[AutoImport] Importing:', file.filename);
      const result = await importFile(file.path);
      if (!result.owned || !isImportOperationOwned(result.operationToken, projectId ?? '')) return;
      showToast(file.filename, true);

      // Track this file for batched commit
      importedFilesRef.current.push(file.filename);
      scheduleCommit();
    } catch (error) {
      if (useProjectStore.getState().currentProject?.id !== projectId) return;
      console.error('[AutoImport] Failed to import:', file.filename, error);
      showToast(file.filename, false, error instanceof Error ? error.message : 'Import failed');
    } finally {
      importingRef.current.delete(file.path);
    }
  }, [currentProject?.id, importFile, isImportOperationOwned, showToast, scheduleCommit]);

  // Check for untracked files and auto-import them
  const checkAndImport = useCallback(async () => {
    if (!currentProject?.path) return;

    try {
      const untracked = await gitApi.getUntrackedFiles(currentProject.path, {
        notification: 'silent',
        operation: 'auto-import-scan',
      });
      const known = new Set(
        files.map((f) => f.relative_path.split(/[/\\]/).pop() || f.filename)
      );

      // Auto-import each file the project doesn't already track
      for (const file of untracked) {
        if (known.has(file.filename)) continue;
        autoImport(file);
      }
    } catch (error) {
      // Silently fail - project may not be a git repo
      console.debug('[AutoImport] Error checking untracked files:', error);
    }
  }, [currentProject?.path, files, autoImport]);

  // Set up polling
  useEffect(() => {
    if (!currentProject?.path) {
      return;
    }

    console.log('[AutoImport] Starting auto-import polling for project:', currentProject.id);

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
      console.log('[AutoImport] Window focused, checking for new files');
      checkAndImport();
    };
    window.addEventListener('focus', handleFocus);

    return () => {
      if (pollTimeoutRef.current) {
        clearTimeout(pollTimeoutRef.current);
      }
      if (commitTimeoutRef.current) {
        clearTimeout(commitTimeoutRef.current);
      }
      window.removeEventListener('focus', handleFocus);
    };
  }, [currentProject?.path, currentProject?.id, checkAndImport]);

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
