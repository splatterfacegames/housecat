import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { Sidebar } from './Sidebar';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import { mockProjects } from '../../lib/mockData';
import { fileApi } from '../../lib/api';
import type { ImportResult, ProjectFile } from '../../types';
function deferred<T>() { let resolve!: (value: T) => void; const promise = new Promise<T>(yes => { resolve = yes; }); return { promise, resolve }; }
const file = { id: 'f', project_id: 'p', filename: 'one.txt', relative_path: 'folder/one.txt' } as ProjectFile;
const nextFile = { ...file, id: 'g', filename: 'two.txt', relative_path: 'two.txt' };
const result = { filename: 'one.txt', segment_count: 1 } as ImportResult;
let load: ReturnType<typeof vi.fn>;
beforeEach(() => {
  vi.restoreAllMocks();
  useProjectStore.setState(useProjectStore.getInitialState(), true);
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useUIStore.setState(useUIStore.getInitialState(), true);
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'p' }, currentFile: file, files: [file, nextFile] });
  useUIStore.setState({ leftPanelOpen: true });
  load = vi.fn().mockResolvedValue(undefined); useEditorStore.setState({ loadSegments: load });
});
afterEach(cleanup);
it.each(['project', 'file'] as const)('does not reload a reimport after the %s changes', async change => {
  const pending = deferred<ImportResult>();
  useProjectStore.setState({ reimportFile: vi.fn().mockReturnValue(pending.promise) });
  render(<Sidebar />); fireEvent.contextMenu(screen.getByText('one.txt')); fireEvent.click(screen.getByRole('button', { name: 'Reimport' }));
  act(() => useProjectStore.setState(change === 'project' ? { currentProject: { ...mockProjects[0]!, id: 'new' }, currentFile: nextFile } : { currentFile: nextFile }));
  await act(async () => { pending.resolve(result); await pending.promise; });
  expect(load).not.toHaveBeenCalled();
});
it('does not refresh or reload a batch reimport after switching projects', async () => {
  const pending = deferred<Awaited<ReturnType<typeof fileApi.batchReimport>>>();
  vi.spyOn(fileApi, 'batchReimport').mockReturnValue(pending.promise);
  const refresh = vi.fn().mockResolvedValue(undefined); useProjectStore.setState({ refreshFiles: refresh });
  render(<Sidebar />); fireEvent.contextMenu(screen.getByText('folder')); fireEvent.click(screen.getByRole('button', { name: 'Reimport All (1)' }));
  act(() => useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'new' }, currentFile: nextFile }));
  await act(async () => { pending.resolve({ successful: [result], failed: [], total: 1 }); await pending.promise; });
  expect(refresh).not.toHaveBeenCalled(); expect(load).not.toHaveBeenCalled();
});
it('keeps selection and draft when saving before file selection fails', async () => {
  useEditorStore.setState({ editingTarget: 'Keep draft', isDirty: true, saveSegment: vi.fn().mockResolvedValue(false) });
  render(<Sidebar />); await act(async () => { fireEvent.click(screen.getByText('two.txt')); });
  expect(useProjectStore.getState().currentFile?.id).toBe('f'); expect(load).not.toHaveBeenCalled();
});
it('does not select an old file after the project changes during save', async () => {
  const pending = deferred<boolean>(); useEditorStore.setState({ saveSegment: vi.fn().mockReturnValue(pending.promise) });
  render(<Sidebar />); fireEvent.click(screen.getByText('two.txt'));
  act(() => useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'new' }, currentFile: null }));
  await act(async () => { pending.resolve(true); await pending.promise; });
  expect(load).not.toHaveBeenCalled(); expect(useProjectStore.getState().currentFile).toBeNull();
});
