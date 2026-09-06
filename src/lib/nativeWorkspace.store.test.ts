import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createStoreNativeWorkspaceDomain } from './nativeWorkspace';
import { segmentApi } from './api';
import { mockProjects } from './mockData';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import type { ProjectFile, Segment } from '../types';
const row = (id: string): Segment => ({ id, revision: 1, project_id: 'p', file_id: 'f', segment_number: 1, source: id, target: 'Committed', status: 'draft', locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' });
function deferred<T>() { let resolve!: (value: T) => void; const promise = new Promise<T>(done => { resolve = done; }); return { promise, resolve }; }
beforeEach(() => {
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  const file = { id: 'f', project_id: 'p' } as ProjectFile;
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'p' }, currentFile: file, files: [file], isTransitioning: false });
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
