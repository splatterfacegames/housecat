/**
 * Checkpoint Dialog
 *
 * Stages every uncommitted segment change and commits it as one checkpoint.
 * Triggered by Ctrl/Cmd+Shift+S or the command palette.
 */

import { useState, useEffect, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { gitApi } from '../../lib/api';
import type { ChangeSummary } from '../../types';

interface CheckpointDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
};

const labelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
  marginBottom: '8px',
};

const inputStyle: CSSProperties = {
  width: '100%',
  padding: '12px 16px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  color: 'var(--hc-text)',
  outline: 'none',
  boxSizing: 'border-box',
};

const helpTextStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  margin: 0,
};

const errorStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-error)',
  margin: 0,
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
};

function errorMessage(error: unknown, fallback: string): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return fallback;
}

export function CheckpointDialog({ isOpen, onClose }: CheckpointDialogProps) {
  const { currentProject } = useProjectStore();
  const notifyCheckpointCreated = useUIStore((s) => s.notifyCheckpointCreated);
  const [message, setMessage] = useState('');
  const [summary, setSummary] = useState<ChangeSummary | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [isCommitting, setIsCommitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [committed, setCommitted] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!isOpen || !currentProject) return;

    setMessage('');
    setError(null);
    setCommitted(null);
    setSummary(null);
    setIsLoading(true);

    let cancelled = false;
    gitApi
      .getUncommittedChanges(currentProject.id)
      .then((result) => {
        if (!cancelled) setSummary(result);
      })
      .catch((err) => {
        if (!cancelled) setError(errorMessage(err, 'Failed to load changes'));
      })
      .finally(() => {
        if (!cancelled) {
          setIsLoading(false);
          inputRef.current?.focus();
        }
      });

    return () => {
      cancelled = true;
    };
  }, [isOpen, currentProject?.id]);

  const changeCount = summary?.changes.length ?? 0;

  const handleCreate = async () => {
    if (!currentProject || isCommitting) return;

    const trimmed = message.trim();
    if (!trimmed) {
      setError('Enter a checkpoint message');
      return;
    }
    if (changeCount === 0) {
      setError('There is nothing to check point');
      return;
    }

    setError(null);
    setIsCommitting(true);
    try {
      const unstaged = (summary?.changes ?? [])
        .filter((c) => !c.staged)
        .map((c) => c.segment_id);
      if (unstaged.length > 0) {
        await gitApi.stageSegments(unstaged);
      }
      const commitId = await gitApi.commitTranslationChanges(
        currentProject.id,
        trimmed
      );
      setCommitted(commitId);
      notifyCheckpointCreated();
      setSummary({ ...(summary as ChangeSummary), changes: [] });
    } catch (err) {
      setError(errorMessage(err, 'Failed to create the checkpoint'));
    } finally {
      setIsCommitting(false);
    }
  };

  const canCreate =
    !isLoading && !isCommitting && !committed && changeCount > 0 && !!message.trim();

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Create Checkpoint"
      size="sm"
      footer={
        <>
          <button type="button" onClick={onClose} style={cancelButtonStyle}>
            {committed ? 'Close' : 'Cancel'}
          </button>
          {!committed && (
            <button
              type="button"
              onClick={handleCreate}
              disabled={!canCreate}
              style={{
                padding: '8px 16px',
                fontSize: '14px',
                fontWeight: 500,
                borderRadius: '8px',
                backgroundColor: canCreate
                  ? 'var(--hc-primary)'
                  : 'var(--hc-text-subtlest)',
                color: 'white',
                border: 'none',
                cursor: canCreate ? 'pointer' : 'not-allowed',
              }}
            >
              {isCommitting ? 'Creating…' : 'Create Checkpoint'}
            </button>
          )}
        </>
      }
    >
      <div style={containerStyle}>
        {!currentProject ? (
          <p style={helpTextStyle}>Open a project to create a checkpoint.</p>
        ) : committed ? (
          <p style={helpTextStyle}>
            Checkpoint created ({committed.slice(0, 8)}). It is listed under Version
            Control → History.
          </p>
        ) : (
          <>
            <div>
              <label htmlFor="checkpoint-message" style={labelStyle}>
                Checkpoint message
              </label>
              <input
                ref={inputRef}
                id="checkpoint-message"
                type="text"
                value={message}
                onChange={(e) => {
                  setMessage(e.target.value);
                  setError(null);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void handleCreate();
                  }
                }}
                placeholder="Reviewed chapter 1"
                style={inputStyle}
              />
            </div>

            <p style={helpTextStyle}>
              {isLoading
                ? 'Counting uncommitted changes…'
                : changeCount === 0
                  ? 'No uncommitted segment changes — nothing to check point.'
                  : `Commits ${changeCount} changed segment${changeCount === 1 ? '' : 's'}.`}
            </p>
          </>
        )}

        {error && <p style={errorStyle}>{error}</p>}
      </div>
    </Modal>
  );
}

export default CheckpointDialog;
