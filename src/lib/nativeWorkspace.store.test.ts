import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createStoreNativeWorkspaceDomain } from './nativeWorkspace';
import { fileApi, segmentApi } from './api';
import { mockProjects } from './mockData';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import type { ProjectFile, Segment } from '../types';
const row = (id: string): Segment => ({ id, revision: 1, project_id: 'p', file_id: 'f', segment_number: 1, source: id, target: 'Committed', status: 'draft', locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' });
function deferred<T>() { let resolve!: (value: T) => void; const promise = new Promise<T>(done => { resolve = done; }); return { promise, resolve }; }
beforeEach(() => {
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  const file = { id: 'f', project_id: 'p' } as ProjectFile;
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'p' }, currentFile: file, files: [file], isTransitioning: false, isLoading: false });
  vi.spyOn(fileApi, 'list').mockResolvedValue([file]);
  vi.spyOn(segmentApi, 'getWithContext').mockImplementation(async id => ({ current: row(id) }));
});
afterEach(() => vi.restoreAllMocks());
it('hydrates authoritative selection even when absent from stale filters, using only database values', async () => {
  useEditorStore.setState({ searchQuery: 'stale', filteredSegments: [] });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('a'), row('b')]);
  const domain = createStoreNativeWorkspaceDomain();
  await domain.hydrateSelection('p', { fileId: 'f', segmentId: 'b' }, () => true);
  expect(useEditorStore.getState()).toMatchObject({ currentSegment: { id: 'b' }, editingTarget: 'Committed', isDirty: false });
});
it('uses the current file for fresh main selection instead of resetting to all project segments', async () => {
  const list = vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('first')]);
  vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([]);
  await createStoreNativeWorkspaceDomain().hydrateSelection('p', null, () => true);
  expect(list).toHaveBeenCalledWith('f'); expect(useEditorStore.getState().currentSegment?.id).toBe('first');
});
it('does not apply a late selection when a newer clean selection was made', async () => {
  const response = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValue(response.promise);
  const pending = createStoreNativeWorkspaceDomain().hydrateSelection('p', { fileId: 'f', segmentId: 'old' }, () => true);
  useEditorStore.setState({ currentSegment: row('new'), editingTarget: 'Newer committed' });
  response.resolve([row('old')]);
  await expect(pending).rejects.toThrow('changed');
  expect(useEditorStore.getState().currentSegment?.id).toBe('new');
});
it('never clears a draft created while a committed hydration is pending', async () => {
  const response = deferred<Segment[]>(); vi.spyOn(segmentApi, 'listByFile').mockReturnValue(response.promise);
  const pending = createStoreNativeWorkspaceDomain().hydrateSelection('p', { fileId: 'f', segmentId: 'old' }, () => true);
  useEditorStore.setState({ isDirty: true, editingTarget: 'Recoverable draft' });
  response.resolve([row('old')]); await expect(pending).rejects.toThrow('dirty');
  expect(useEditorStore.getState()).toMatchObject({ isDirty: true, editingTarget: 'Recoverable draft' });
});
it('does not reuse selection IDs from the previous project during main bootstrap', () => {
  useEditorStore.setState({ currentSegment: { ...row('old'), project_id: 'previous' } });
  expect(createStoreNativeWorkspaceDomain().snapshot().selection.segmentId).toBeNull();
});

it('hydrates an observer selection for a file imported in the other window despite its stale local file list', async () => {
  const imported = { id: 'remote-file', project_id: 'p' } as ProjectFile;
  vi.mocked(fileApi.list).mockResolvedValue([imported]);
  const committed = { ...row('remote-segment'), file_id: imported.id };
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([committed]);
  vi.mocked(segmentApi.getWithContext).mockResolvedValue({ current: committed });
  await createStoreNativeWorkspaceDomain().hydrateSelection('p', { fileId: imported.id, segmentId: committed.id }, () => true);
  expect(useProjectStore.getState().files).toEqual([imported]);
  expect(useProjectStore.getState().currentFile?.id).toBe(imported.id);
  expect(useEditorStore.getState()).toMatchObject({ currentSegment: { id: committed.id }, editingTarget: 'Committed', isDirty: false });
});

it('refreshes imported project files during committed polling while preserving the current file and dirty draft', async () => {
  const selectedFile = useProjectStore.getState().currentFile;
  const imported = { id: 'imported', project_id: 'p' } as ProjectFile;
  vi.mocked(fileApi.list).mockResolvedValue([selectedFile!, imported]);
  useEditorStore.setState({ currentSegment: row('a'), isDirty: true, editingTarget: 'Local draft' });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('a')]);
  await createStoreNativeWorkspaceDomain().refreshCommitted();
  expect(useProjectStore.getState().files).toEqual([selectedFile, imported]);
  expect(useProjectStore.getState().currentFile).toBe(selectedFile);
  expect(useEditorStore.getState()).toMatchObject({ isDirty: true, editingTarget: 'Local draft' });
});

it('does not apply a file list or refresh rows after the active project changes', async () => {
  const response = deferred<ProjectFile[]>(); vi.mocked(fileApi.list).mockReturnValue(response.promise);
  const rows = vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([]);
  const pending = createStoreNativeWorkspaceDomain().refreshCommitted();
  const replacement = { id: 'replacement', project_id: 'other' } as ProjectFile;
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'other' }, currentFile: replacement, files: [replacement] });
  response.resolve([{ id: 'stale', project_id: 'p' } as ProjectFile]); await pending;
  expect(useProjectStore.getState().files).toEqual([replacement]); expect(rows).not.toHaveBeenCalled();
});

it('keeps the latest file-list response when committed refreshes overlap', async () => {
  const older = deferred<ProjectFile[]>(); const newer = deferred<ProjectFile[]>();
  vi.mocked(fileApi.list).mockReturnValueOnce(older.promise).mockReturnValueOnce(newer.promise);
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([]);
  const domain = createStoreNativeWorkspaceDomain(); const first = domain.refreshCommitted(); const second = domain.refreshCommitted();
  const latest = [{ id: 'newest', project_id: 'p' } as ProjectFile];
  newer.resolve(latest); await second; older.resolve([]); await first;
  expect(useProjectStore.getState().files).toEqual(latest);
});

it('waits for late auto-import selection to settle and refetches only initial committed hydration', async () => {
  const firstRows = deferred<Segment[]>();
  const imported = { id: 'late-file', project_id: 'p' } as ProjectFile;
  const importedRow = { ...row('late-row'), file_id: imported.id };
  const list = vi.spyOn(segmentApi, 'listByFile').mockReturnValueOnce(firstRows.promise).mockResolvedValue([importedRow]);
  vi.mocked(segmentApi.getWithContext).mockResolvedValue({ current: importedRow });
  const pending = createStoreNativeWorkspaceDomain().hydrateSelection('p', null, () => true);
  void pending.catch(() => {});
  await vi.waitFor(() => expect(list).toHaveBeenCalledOnce());
  vi.mocked(fileApi.list).mockResolvedValue([imported]);
  useProjectStore.setState({ currentFile: imported, files: [imported], isLoading: true });
  firstRows.resolve([row('obsolete')]);
  await new Promise(resolve => setTimeout(resolve, 60));
  expect(list).toHaveBeenCalledOnce();
  useProjectStore.setState({ isLoading: false }); await pending;
  expect(list).toHaveBeenLastCalledWith(imported.id);
  expect(useEditorStore.getState()).toMatchObject({ currentSegment: { id: importedRow.id }, editingTarget: 'Committed', isDirty: false });
});

it('never retries an initial hydration over a draft created during the read', async () => {
  const firstRows = deferred<Segment[]>(); const list = vi.spyOn(segmentApi, 'listByFile').mockReturnValue(firstRows.promise);
  const pending = createStoreNativeWorkspaceDomain().hydrateSelection('p', null, () => true);
  await vi.waitFor(() => expect(list).toHaveBeenCalledOnce());
  useEditorStore.setState({ isDirty: true, editingTarget: 'Preserve this draft' });
  firstRows.resolve([row('obsolete')]); await expect(pending).rejects.toThrow('dirty');
  expect(list).toHaveBeenCalledOnce(); expect(useEditorStore.getState().editingTarget).toBe('Preserve this draft');
});

it('preserves a newer clean segment choice when an initial read is superseded', async () => {
  const firstRows = deferred<Segment[]>();
  const list = vi.spyOn(segmentApi, 'listByFile').mockReturnValueOnce(firstRows.promise).mockResolvedValue([row('a'), row('b')]);
  const pending = createStoreNativeWorkspaceDomain().hydrateSelection('p', null, () => true);
  await vi.waitFor(() => expect(list).toHaveBeenCalledOnce());
  useEditorStore.setState({ currentSegment: row('b'), editingTarget: 'Committed' });
  firstRows.resolve([row('a'), row('b')]); await pending;
  expect(useEditorStore.getState().currentSegment?.id).toBe('b');
});
