import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { BranchesPanel } from './BranchesPanel';
import type { BranchInfo } from '../../types';

const invoke = vi.fn();
const onError = vi.fn();
const PROJ_PATH = 'C:\\proj';

vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const branches: BranchInfo[] = [
  {
    name: 'master',
    is_current: true,
    commit_id: 'aaa111',
    commit_message: 'base',
    ahead: 0,
    behind: 0,
  },
  {
    name: 'feature',
    is_current: false,
    commit_id: 'bbb222',
    commit_message: 'wip',
    ahead: 2,
    behind: 1,
  },
];

const renderPanel = (mergeInProgress = false) =>
  render(
    <BranchesPanel
      projectPath={PROJ_PATH}
      branches={branches}
      mergeInProgress={mergeInProgress}
      onError={onError}
    />
  );

beforeEach(() => {
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  invoke.mockReset();
  invoke.mockResolvedValue(undefined);
  onError.mockReset();
});

afterEach(cleanup);

it('renders divergence counts for non-current branches', () => {
  renderPanel();
  expect(screen.getAllByText('feature').length).toBeGreaterThan(0);
  // The divergence badge renders "↑2 ↓1" inside one element.
  expect(screen.getByText(/↑2/)).toBeTruthy();
  expect(screen.getByText(/↓1/)).toBeTruthy();
});

it('creates a branch with the checkpoint message', async () => {
  renderPanel();
  fireEvent.click(screen.getByText('New branch'));
  fireEvent.change(screen.getByLabelText('New branch name'), { target: { value: 'release-1' } });
  fireEvent.click(screen.getByText('Create'));

  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith('git_create_branch', {
      path: PROJ_PATH,
      name: 'release-1',
      message: 'Checkpoint before creating branch release-1',
    });
  });
});

it('switches branches when the working tree is clean', async () => {
  invoke.mockImplementation((cmd: string) =>
    cmd === 'git_has_changes' ? Promise.resolve(false) : Promise.resolve(undefined)
  );
  renderPanel();
  fireEvent.click(screen.getByText('Switch'));

  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith('git_switch_branch', {
      path: PROJ_PATH,
      name: 'feature',
    });
  });
});

it('refuses to switch with uncommitted changes and explains why', async () => {
  invoke.mockImplementation((cmd: string) =>
    cmd === 'git_has_changes' ? Promise.resolve(true) : Promise.resolve(undefined)
  );
  renderPanel();
  fireEvent.click(screen.getByText('Switch'));

  await waitFor(() => {
    expect(onError).toHaveBeenCalledWith(expect.stringContaining('uncommitted changes'));
  });
  expect(invoke).not.toHaveBeenCalledWith('git_switch_branch', expect.anything());
});

it('merges a branch and reports the result', async () => {
  invoke.mockImplementation((cmd: string) => {
    if (cmd === 'git_has_changes') return Promise.resolve(false);
    if (cmd === 'git_merge_branch') return Promise.resolve('merged');
    return Promise.resolve(undefined);
  });
  renderPanel();
  fireEvent.click(screen.getByText('Merge'));

  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith('git_merge_branch', {
      path: PROJ_PATH,
      branchName: 'feature',
    });
  });
});

it('confirms before deleting and warns about unmerged commits', async () => {
  const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValue(true);
  renderPanel();
  fireEvent.click(screen.getByText('Delete'));

  expect(confirmSpy).toHaveBeenCalledWith(expect.stringContaining('2 commits'));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith('git_delete_branch', {
      path: PROJ_PATH,
      name: 'feature',
    });
  });
  confirmSpy.mockRestore();
});

it('does not delete when the confirm is declined', () => {
  const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValue(false);
  renderPanel();
  fireEvent.click(screen.getByText('Delete'));

  expect(confirmSpy).toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalledWith('git_delete_branch', expect.anything());
  confirmSpy.mockRestore();
});

it('disables branch actions while a merge is in progress', () => {
  renderPanel(true);
  const switchBtn = screen.getByText('Switch').closest('button')!;
  const mergeBtn = screen.getByText('Merge').closest('button')!;
  const deleteBtn = screen.getByText('Delete').closest('button')!;
  expect(switchBtn.disabled).toBe(true);
  expect(mergeBtn.disabled).toBe(true);
  expect(deleteBtn.disabled).toBe(true);
});
