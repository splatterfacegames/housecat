import { act, cleanup, render } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const getUntrackedFiles = vi.hoisted(() => vi.fn());
const createCheckpoint = vi.hoisted(() => vi.fn());
const importFile = vi.hoisted(() => vi.fn());
const projectState = vi.hoisted(() => ({
  currentProject: { id: 'project-a', path: '/project-a' } as { id: string; path: string } | null,
  files: [] as unknown[],
  sessionToken: 1,
}));

vi.mock('../../lib/api', () => ({ gitApi: { getUntrackedFiles, createCheckpoint } }));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({
    currentProject: projectState.currentProject,
    files: projectState.files,
    importFile,
    isImportOperationOwned: () => true,
    getProjectSessionToken: () => projectState.sessionToken,
  }), {
    getState: () => ({
      currentProject: projectState.currentProject,
      files: projectState.files,
      importFile,
      isImportOperationOwned: () => true,
      getProjectSessionToken: () => projectState.sessionToken,
    }),
  }),
}));

import { NewFilesNotification } from './NewFilesNotification';

beforeEach(() => {
  vi.useFakeTimers();
  projectState.currentProject = { id: 'project-a', path: '/project-a' };
  projectState.files = [];
  projectState.sessionToken = 1;
  getUntrackedFiles.mockReset();
  createCheckpoint.mockReset();
  importFile.mockReset();
});

afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });

it('does not import a stale scan result into the replacement project', async () => {
  let resolveScan!: (files: unknown[]) => void;
  getUntrackedFiles.mockReturnValueOnce(new Promise(resolve => { resolveScan = resolve; }));
  render(<NewFilesNotification />);
  projectState.currentProject = { id: 'project-b', path: '/project-b' };
  projectState.sessionToken = 2;
  await act(async () => {
    resolveScan([{ path: '/project-a/new.po', filename: 'new.po' }]);
    await Promise.resolve();
  });
  expect(importFile).not.toHaveBeenCalled();
});

it('does not create a stale checkpoint after switching projects', async () => {
  getUntrackedFiles.mockResolvedValueOnce([{ path: '/project-a/new.po', filename: 'new.po' }]);
  importFile.mockResolvedValueOnce({ file_id: 'file-a', filename: 'new.po', segment_count: 1, owned: true, operationToken: '1:1' });
  render(<NewFilesNotification />);
  await act(async () => { await Promise.resolve(); await Promise.resolve(); });
  projectState.currentProject = { id: 'project-b', path: '/project-b' };
  projectState.sessionToken = 2;
  await act(async () => { vi.advanceTimersByTime(15000); await Promise.resolve(); });
  expect(createCheckpoint).not.toHaveBeenCalled();
});

it('checkpoints every durable concurrent import while suppressing superseded UI', async () => {
  let resolveFirst!: (result: unknown) => void;
  let resolveSecond!: (result: unknown) => void;
  getUntrackedFiles.mockResolvedValueOnce([
    { path: '/project-a/first.po', filename: 'first.po' },
    { path: '/project-a/second.po', filename: 'second.po' },
  ]);
  importFile
    .mockReturnValueOnce(new Promise(resolve => { resolveFirst = resolve; }))
    .mockReturnValueOnce(new Promise(resolve => { resolveSecond = resolve; }));

  render(<NewFilesNotification />);
  await act(async () => { await Promise.resolve(); await Promise.resolve(); });

  await act(async () => {
    resolveSecond({ file_id: 'file-second', filename: 'second.po', segment_count: 1, owned: true, operationToken: '1:2' });
    await Promise.resolve();
    resolveFirst({ file_id: 'file-first', filename: 'first.po', segment_count: 1, owned: false, operationToken: '1:1' });
    await Promise.resolve();
  });

  await act(async () => { vi.advanceTimersByTime(15000); await Promise.resolve(); });

  expect(createCheckpoint).toHaveBeenCalledOnce();
  expect(createCheckpoint.mock.calls[0]?.[1]).toBe('Import 2 files');
});

it('keeps a durable checkpoint when a concurrent import fails', async () => {
  let rejectFailed!: (error: Error) => void;
  let resolveDurable!: (result: unknown) => void;
  getUntrackedFiles.mockResolvedValueOnce([
    { path: '/project-a/failing.po', filename: 'failing.po' },
    { path: '/project-a/durable.po', filename: 'durable.po' },
  ]);
  importFile
    .mockReturnValueOnce(new Promise((_resolve, reject) => { rejectFailed = reject; }))
    .mockReturnValueOnce(new Promise(resolve => { resolveDurable = resolve; }));

  render(<NewFilesNotification />);
  await act(async () => { await Promise.resolve(); await Promise.resolve(); });

  await act(async () => {
    resolveDurable({ file_id: 'file-durable', filename: 'durable.po', segment_count: 1, owned: false, operationToken: '1:2' });
    await Promise.resolve();
    rejectFailed(new Error('parse failed'));
    await Promise.resolve();
  });
  await act(async () => { vi.advanceTimersByTime(15000); await Promise.resolve(); });

  expect(createCheckpoint).toHaveBeenCalledOnce();
  expect(createCheckpoint.mock.calls[0]?.[1]).toBe('Import durable.po');
});
