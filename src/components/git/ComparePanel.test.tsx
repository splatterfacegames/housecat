import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ComparePanel } from './ComparePanel';
import type { BranchInfo } from '../../types';

const invoke = vi.fn();
const PROJ_PATH = 'C:\\proj';

vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const branches: BranchInfo[] = [
  { name: 'master', is_current: true, commit_id: 'a', commit_message: '', ahead: 0, behind: 0 },
  { name: 'feature', is_current: false, commit_id: 'b', commit_message: '', ahead: 1, behind: 0 },
];

const versionDiff = {
  from_ref: 'master',
  to_ref: 'feature',
  files: [
    {
      filename: 'strings.xlf',
      status: 'modified',
      additions: 3,
      deletions: 1,
      hunks: [],
    },
  ],
  stats: { files_changed: 1, insertions: 3, deletions: 1 },
};

const fileDiff = {
  path: 'strings.xlf',
  filename: 'strings.xlf',
  total_changes: 1,
  raw_diff: null,
  segments: [
    {
      index: 0,
      original_id: 'greet',
      source: 'Hello',
      old_target: 'Bonjour',
      new_target: 'Bonjour le monde',
      change_type: 'modified',
    },
  ],
};

beforeEach(() => {
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  invoke.mockReset();
  invoke.mockImplementation((cmd: string) => {
    if (cmd === 'git_compare') return Promise.resolve(versionDiff);
    if (cmd === 'git_get_file_diff') return Promise.resolve(fileDiff);
    return Promise.resolve(undefined);
  });
});

afterEach(cleanup);

it('compares two refs and lists changed files with stats', async () => {
  render(<ComparePanel projectPath={PROJ_PATH} branches={branches} />);

  fireEvent.change(screen.getByLabelText('From revision'), { target: { value: 'master' } });
  fireEvent.change(screen.getByLabelText('To revision'), { target: { value: 'feature' } });
  fireEvent.click(screen.getByText('Compare'));

  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith('git_compare', {
      path: PROJ_PATH,
      fromRef: 'master',
      toRef: 'feature',
    });
  });
  expect(await screen.findByText('strings.xlf')).toBeTruthy();
  // The stats header and the file row both carry the +/- counts.
  expect(screen.getAllByText('+3').length).toBeGreaterThan(0);
  expect(screen.getAllByText('−1').length).toBeGreaterThan(0);
});

it('expands a file to show the segment-level diff', async () => {
  render(<ComparePanel projectPath={PROJ_PATH} branches={branches} />);

  fireEvent.change(screen.getByLabelText('From revision'), { target: { value: 'master' } });
  fireEvent.change(screen.getByLabelText('To revision'), { target: { value: 'feature' } });
  fireEvent.click(screen.getByText('Compare'));
  fireEvent.click(await screen.findByText('strings.xlf'));

  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith('git_get_file_diff', {
      path: PROJ_PATH,
      filePath: 'strings.xlf',
      fromRef: 'master',
      toRef: 'feature',
    });
  });
  // The word diff splits the new target into equal/added chunks; the added
  // chunk carries the new text.
  expect(await screen.findByText(/le monde/)).toBeTruthy();
  expect(screen.getByText('greet')).toBeTruthy();
  // File status chip and segment badge both read "modified".
  expect(screen.getAllByText('modified').length).toBeGreaterThan(0);
});

it('requires a target revision', async () => {
  render(<ComparePanel projectPath={PROJ_PATH} branches={branches} />);
  fireEvent.click(screen.getByText('Compare'));
  expect(await screen.findByText('Enter a target revision (branch, tag, or commit)')).toBeTruthy();
  expect(invoke).not.toHaveBeenCalledWith('git_compare', expect.anything());
});
