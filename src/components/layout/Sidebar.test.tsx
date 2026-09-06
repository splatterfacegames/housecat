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
it('opens file and folder actions from the keyboard without changing selection', () => {
  render(<Sidebar />);
  const fileButton = screen.getByText('two.txt').closest('button')!;
  fileButton.focus();
  fireEvent.keyDown(fileButton, { key: 'F10', shiftKey: true });
  expect(screen.getByRole('menu', { name: 'File actions' })).toBeTruthy();
  expect(useProjectStore.getState().currentFile?.id).toBe('f');
  fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
  const folderButton = screen.getByText('folder').closest('button')!;
  folderButton.focus();
  fireEvent.keyDown(folderButton, { key: 'ContextMenu' });
  expect(screen.getByRole('menu', { name: 'Folder actions' })).toBeTruthy();
  expect(load).not.toHaveBeenCalled();
});
it('exports the right-clicked file and closes its shared menu', () => {
  render(<Sidebar />);
  fireEvent.contextMenu(screen.getByText('two.txt'), { clientX: 40, clientY: 40 });
  expect(screen.getByRole('menu', { name: 'File actions' })).toBeTruthy();
  fireEvent.click(screen.getByRole('menuitem', { name: 'Export' }));
  expect(useUIStore.getState().exportFileContext).toEqual({ fileId: 'g', filename: 'two.txt' });
  expect(screen.queryByRole('menu')).toBeNull();
});
it('dismisses folder actions on Escape without reimporting', () => {
  const batch = vi.spyOn(fileApi, 'batchReimport');
  render(<Sidebar />);
  fireEvent.contextMenu(screen.getByText('folder'), { clientX: 40, clientY: 40 });
  fireEvent.keyDown(screen.getByRole('menu', { name: 'Folder actions' }), { key: 'Escape' });
  expect(screen.queryByRole('menu')).toBeNull();
  expect(batch).not.toHaveBeenCalled();
});
it('dismisses file actions on an outside pointer without invoking them', () => {
  const reimport = vi.fn();
  useProjectStore.setState({ reimportFile: reimport });
  render(<Sidebar />);
  fireEvent.contextMenu(screen.getByText('one.txt'), { clientX: 40, clientY: 40 });
  fireEvent.pointerDown(document.body);
  expect(screen.queryByRole('menu')).toBeNull();
  expect(reimport).not.toHaveBeenCalled();
});
it.each(['project', 'file'] as const)('does not reload a reimport after the %s changes', async change => {
  const pending = deferred<ImportResult>();
  useProjectStore.setState({ reimportFile: vi.fn().mockReturnValue(pending.promise) });
  render(<Sidebar />); fireEvent.contextMenu(screen.getByText('one.txt')); fireEvent.click(screen.getByRole('menuitem', { name: 'Reimport' }));
  act(() => useProjectStore.setState(change === 'project' ? { currentProject: { ...mockProjects[0]!, id: 'new' }, currentFile: nextFile } : { currentFile: nextFile }));
  await act(async () => { pending.resolve(result); await pending.promise; });
  expect(load).not.toHaveBeenCalled();
});
it('does not refresh or reload a batch reimport after switching projects', async () => {
  const pending = deferred<Awaited<ReturnType<typeof fileApi.batchReimport>>>();
  vi.spyOn(fileApi, 'batchReimport').mockReturnValue(pending.promise);
  const refresh = vi.fn().mockResolvedValue(undefined); useProjectStore.setState({ refreshFiles: refresh });
  render(<Sidebar />); fireEvent.contextMenu(screen.getByText('folder')); fireEvent.click(screen.getByRole('menuitem', { name: 'Reimport All (1)' }));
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
