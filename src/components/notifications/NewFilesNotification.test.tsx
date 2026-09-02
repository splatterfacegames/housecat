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
