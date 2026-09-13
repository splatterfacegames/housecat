/**
 * Branches Panel — branch management for the project repository.
 *
 * Shows each branch with its divergence from the current HEAD and exposes
 * create / switch / merge / rename / delete. Switch and merge refuse a dirty
 * working tree on the backend; the panel pre-checks so the user gets the
 * reason before the call rather than an error toast after it.
 */

import { useState } from 'react';
import { gitApi } from '../../lib/api';
import { notifyGitChanged } from '../../lib/gitEvents';
import { errorMessage } from '../../lib/errors';
import { toast } from '../ui/Toast';
import type { BranchInfo } from '../../types';
import {
  GitBranch as GitBranchIcon,
  GitMerge as GitMergeIcon,
  Pencil as PencilIcon,
  Plus as PlusIcon,
  Trash2 as TrashIcon,
} from 'lucide-react';

interface BranchesPanelProps {
  projectPath: string;
  branches: BranchInfo[];
  /** A merge with unresolved conflicts is in progress. */
  mergeInProgress: boolean;
  onError: (message: string) => void;
}

const actionButtonStyle: React.CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: '4px',
  padding: '3px 8px',
  fontSize: '11px',
  fontWeight: 500,
  backgroundColor: 'transparent',
  color: 'var(--hc-text-subtle)',
  border: '1px solid var(--hc-border)',
  borderRadius: '4px',
  cursor: 'pointer',
};

const disabledActionStyle: React.CSSProperties = {
  ...actionButtonStyle,
  cursor: 'not-allowed',
  opacity: 0.5,
};

export function BranchesPanel({
  projectPath,
  branches,
  mergeInProgress,
  onError,
}: BranchesPanelProps) {
  const [showNewBranch, setShowNewBranch] = useState(false);
  const [newBranchName, setNewBranchName] = useState('');
  const [checkpointMessage, setCheckpointMessage] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState('');

  const run = async (action: string, fn: () => Promise<unknown>) => {
    if (busy) return;
    setBusy(action);
    try {
      await fn();
      // Listeners (the commit graph, the changes panel) reload themselves.
      notifyGitChanged();
    } catch (err) {
      onError(errorMessage(err, 'Git operation failed'));
    } finally {
      setBusy(null);
    }
  };

  const handleCreate = () => {
    const name = newBranchName.trim();
    if (!name) return;
    // The backend commits pending changes with this message before creating
    // the branch; fall back to something honest when the field is empty.
    const message = checkpointMessage.trim() || `Checkpoint before creating branch ${name}`;
    void run(`create:${name}`, async () => {
      await gitApi.createBranch(projectPath, name, message);
      toast.success(`Created branch ${name}`);
      setShowNewBranch(false);
      setNewBranchName('');
      setCheckpointMessage('');
    });
  };

  const handleSwitch = (name: string) => {
    void run(`switch:${name}`, async () => {
      if (await gitApi.hasChanges(projectPath)) {
        throw new Error(
          'Cannot switch branches with uncommitted changes. Commit or discard them first.'
        );
      }
      await gitApi.switchBranch(projectPath, name);
      toast.success(`Switched to ${name}`);
    });
  };

  const handleMerge = (name: string) => {
    void run(`merge:${name}`, async () => {
      if (await gitApi.hasChanges(projectPath)) {
        throw new Error(
          'Cannot merge with uncommitted changes. Commit or discard them first.'
        );
      }
      const result = await gitApi.mergeBranch(projectPath, name);
      if (result === 'conflict') {
        toast.warning(`Merge of ${name} has conflicts — resolve or abort below`);
      } else if (result === 'up_to_date') {
        toast.info(`${name} is already merged`);
      } else {
        toast.success(`Merged ${name}`);
      }
    });
  };

  const handleRename = (oldName: string) => {
    const newName = renameValue.trim();
    if (!newName || newName === oldName) {
      setRenaming(null);
      return;
    }
    void run(`rename:${oldName}`, async () => {
      await gitApi.renameBranch(projectPath, oldName, newName);
      toast.success(`Renamed ${oldName} to ${newName}`);
      setRenaming(null);
    });
  };

  const handleDelete = (branch: BranchInfo) => {
    const warning =
      branch.ahead > 0
        ? `Branch "${branch.name}" has ${branch.ahead} commit${branch.ahead === 1 ? '' : 's'} that are not in the current branch. Deleting it may lose that work. Continue?`
        : `Delete branch "${branch.name}"?`;
    if (!confirm(warning)) return;
    void run(`delete:${branch.name}`, async () => {
      await gitApi.deleteBranch(projectPath, branch.name);
      toast.success(`Deleted ${branch.name}`);
    });
  };

  return (
    <div
      style={{
        padding: '12px 16px',
        borderBottom: '1px solid var(--hc-border)',
        backgroundColor: 'var(--hc-bg-subtle)',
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
        <span style={{ fontSize: '12px', color: 'var(--hc-text-subtlest)', marginRight: '4px' }}>
          Branches:
        </span>
        {branches.map((branch) => (
          <span
            key={branch.name}
            title={
              branch.is_current
                ? 'Current branch'
                : `${branch.ahead} ahead, ${branch.behind} behind current`
            }
            style={{
              padding: '4px 10px',
              fontSize: '12px',
              fontWeight: 500,
              borderRadius: '12px',
              backgroundColor: branch.is_current ? 'var(--hc-primary)' : 'var(--hc-bg-card)',
              color: branch.is_current ? 'white' : 'var(--hc-text)',
              border: branch.is_current ? 'none' : '1px solid var(--hc-border)',
            }}
          >
            {branch.name}
            {branch.is_current && ' ✓'}
            {!branch.is_current && (branch.ahead > 0 || branch.behind > 0) && (
              <span style={{ marginLeft: '6px', opacity: 0.8, fontWeight: 400 }}>
                {branch.ahead > 0 && `↑${branch.ahead}`}
                {branch.ahead > 0 && branch.behind > 0 && ' '}
                {branch.behind > 0 && `↓${branch.behind}`}
              </span>
            )}
          </span>
        ))}
        <button
          onClick={() => setShowNewBranch((v) => !v)}
          disabled={mergeInProgress}
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: '4px',
            padding: '4px 10px',
            fontSize: '12px',
            fontWeight: 500,
            backgroundColor: 'transparent',
            color: 'var(--hc-primary)',
            border: '1px dashed var(--hc-border)',
            borderRadius: '12px',
            cursor: mergeInProgress ? 'not-allowed' : 'pointer',
            opacity: mergeInProgress ? 0.5 : 1,
          }}
        >
          <PlusIcon style={{ width: '12px', height: '12px' }} />
          New branch
        </button>
      </div>

      {/* New branch form */}
      {showNewBranch && (
        <div
          style={{
            marginTop: '10px',
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            flexWrap: 'wrap',
          }}
        >
          <input
            value={newBranchName}
            onChange={(e) => setNewBranchName(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && handleCreate()}
            placeholder="branch name"
            aria-label="New branch name"
            style={{
              padding: '6px 10px',
              fontSize: '13px',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              backgroundColor: 'var(--hc-bg)',
              color: 'var(--hc-text)',
              width: '180px',
            }}
          />
          <input
            value={checkpointMessage}
            onChange={(e) => setCheckpointMessage(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && handleCreate()}
            placeholder="checkpoint message for pending changes (optional)"
            aria-label="Checkpoint message"
            style={{
              padding: '6px 10px',
              fontSize: '13px',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              backgroundColor: 'var(--hc-bg)',
              color: 'var(--hc-text)',
              flex: 1,
              minWidth: '220px',
            }}
          />
          <button
            onClick={handleCreate}
            disabled={!newBranchName.trim() || busy !== null}
            style={{
              padding: '6px 14px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: 'var(--hc-primary)',
              color: 'white',
              border: 'none',
              borderRadius: '4px',
              cursor: !newBranchName.trim() || busy ? 'not-allowed' : 'pointer',
              opacity: !newBranchName.trim() || busy ? 0.6 : 1,
            }}
          >
            Create
          </button>
          <button
            onClick={() => setShowNewBranch(false)}
            style={{
              padding: '6px 10px',
              fontSize: '13px',
              backgroundColor: 'transparent',
              color: 'var(--hc-text-subtle)',
              border: 'none',
              cursor: 'pointer',
            }}
          >
            Cancel
          </button>
        </div>
      )}

      {/* Per-branch actions */}
      {branches.length > 1 && (
        <div style={{ marginTop: '10px', display: 'flex', flexDirection: 'column', gap: '6px' }}>
          {branches
            .filter((b) => !b.is_current)
            .map((branch) => (
              <div
                key={branch.name}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '8px',
                  fontSize: '12px',
                }}
              >
                <GitBranchIcon
                  style={{ width: '14px', height: '14px', color: 'var(--hc-text-subtlest)' }}
                />
                {renaming === branch.name ? (
                  <>
                    <input
                      value={renameValue}
                      onChange={(e) => setRenameValue(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') handleRename(branch.name);
                        if (e.key === 'Escape') setRenaming(null);
                      }}
                      aria-label={`Rename ${branch.name}`}
                      autoFocus
                      style={{
                        padding: '3px 8px',
                        fontSize: '12px',
                        border: '1px solid var(--hc-primary)',
                        borderRadius: '4px',
                        backgroundColor: 'var(--hc-bg)',
                        color: 'var(--hc-text)',
                        width: '160px',
                      }}
                    />
                    <button
                      onClick={() => handleRename(branch.name)}
                      disabled={busy !== null}
                      style={busy ? disabledActionStyle : actionButtonStyle}
                    >
                      Save
                    </button>
                    <button onClick={() => setRenaming(null)} style={actionButtonStyle}>
                      Cancel
                    </button>
                  </>
                ) : (
                  <>
                    <span
                      style={{
                        color: 'var(--hc-text)',
                        fontWeight: 500,
                        minWidth: '140px',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {branch.name}
                    </span>
                    <button
                      onClick={() => handleSwitch(branch.name)}
                      disabled={mergeInProgress || busy !== null}
                      title={
                        mergeInProgress
                          ? 'Finish or abort the merge first'
                          : `Switch working files to ${branch.name}`
                      }
                      style={
                        mergeInProgress || busy !== null ? disabledActionStyle : actionButtonStyle
                      }
                    >
                      Switch
                    </button>
                    <button
                      onClick={() => handleMerge(branch.name)}
                      disabled={mergeInProgress || busy !== null}
                      title={
                        mergeInProgress
                          ? 'Finish or abort the merge first'
                          : `Merge ${branch.name} into the current branch`
                      }
                      style={
                        mergeInProgress || busy !== null ? disabledActionStyle : actionButtonStyle
                      }
                    >
                      <GitMergeIcon style={{ width: '12px', height: '12px' }} />
                      Merge
                    </button>
                    <button
                      onClick={() => {
                        setRenaming(branch.name);
                        setRenameValue(branch.name);
                      }}
                      disabled={busy !== null}
                      title={`Rename ${branch.name}`}
                      style={busy ? disabledActionStyle : actionButtonStyle}
                    >
                      <PencilIcon style={{ width: '12px', height: '12px' }} />
                      Rename
                    </button>
                    <button
                      onClick={() => handleDelete(branch)}
                      disabled={mergeInProgress || busy !== null}
                      title={
                        mergeInProgress ? 'Finish or abort the merge first' : `Delete ${branch.name}`
                      }
                      style={{
                        ...(mergeInProgress || busy !== null
                          ? disabledActionStyle
                          : actionButtonStyle),
                        color: 'var(--hc-danger)',
                      }}
                    >
                      <TrashIcon style={{ width: '12px', height: '12px' }} />
                      Delete
                    </button>
                  </>
                )}
              </div>
            ))}
        </div>
      )}
    </div>
  );
}
