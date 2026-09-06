import { beforeEach, describe, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { mockProjects } from '../lib/mockData';
import { useEditorStore } from './editorStore';
import { useProjectStore } from './projectStore';
import type { ProjectFile, Segment } from '../types';

const row = (id: string): Segment => ({ id, revision: 0, project_id: 'p', file_id: 'f', segment_number: 1, source: id, target: '', status: 'draft', locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' });
function deferred<T>() { let resolve!: (value: T) => void; let reject!: (error: Error) => void; const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; }); return { promise, resolve, reject }; }
beforeEach(() => {
  vi.restoreAllMocks();
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'p' }, currentFile: { id: 'f', project_id: 'p' } as ProjectFile, isTransitioning: false });
  vi.spyOn(segmentApi, 'getWithContext').mockImplementation(async id => ({ current: row(id) }));
});

describe.each(['file', 'project'] as const)('%s loading', kind => {
  beforeEach(() => { if (kind === 'project') useProjectStore.setState({ currentFile: null }); });
  const load = () => kind === 'file' ? useEditorStore.getState().loadSegments('f') : useEditorStore.getState().loadProjectSegments('p');
  const mockList = () => vi.spyOn(segmentApi, kind === 'file' ? 'listByFile' : 'listByProject');
  it('ignores a superseded response', async () => {
    const old = deferred<Segment[]>();
    mockList().mockReturnValueOnce(old.promise).mockResolvedValueOnce([row('new')]);
    const loading = load(); await load(); old.resolve([row('old')]); await loading;
    expect(useEditorStore.getState().currentSegment?.id).toBe('new');
  });
  it('preserves typing that starts while the request is pending', async () => {
    const response = deferred<Segment[]>(); mockList().mockReturnValue(response.promise);
    useEditorStore.setState({ currentSegment: row('draft') });
    const loading = load(); useEditorStore.getState().setEditingTarget('Keep me'); response.resolve([row('old')]); await loading;
    expect(useEditorStore.getState().editingTarget).toBe('Keep me');
    expect(useEditorStore.getState().isDirty).toBe(true);
    expect(useEditorStore.getState().isLoading).toBe(false);
  });
  it('does not replace an existing unsaved draft', async () => {
    mockList().mockResolvedValue([row('old')]);
    useEditorStore.setState({ currentSegment: row('draft'), editingTarget: 'Keep me', isDirty: true });
    await load(); expect(useEditorStore.getState().editingTarget).toBe('Keep me');
  });
  it('clears the loading state when a draft cancels an overlapping reload', async () => {
    const response = deferred<Segment[]>(); mockList().mockReturnValue(response.promise);
    useEditorStore.setState({ currentSegment: row('draft') });
    const first = load(); useEditorStore.getState().setEditingTarget('Keep me'); await load();
    response.resolve([row('old')]); await first;
    expect(useEditorStore.getState().isLoading).toBe(false);
    expect(useEditorStore.getState().editingTarget).toBe('Keep me');
  });
  it('ignores a response after the project changes', async () => {
    const response = deferred<Segment[]>(); mockList().mockReturnValue(response.promise);
    const loading = load(); useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'other' }, currentFile: null });
    useEditorStore.setState({ currentSegment: row('new'), editingTarget: 'New project draft', isDirty: true });
    response.resolve([row('old')]); await loading;
    expect(useEditorStore.getState().currentSegment?.id).toBe('new');
    expect(useEditorStore.getState().editingTarget).toBe('New project draft');
  });
  it('ignores a stale failure while a newer request is loading', async () => {
    const old = deferred<Segment[]>(); const next = deferred<Segment[]>(); mockList().mockReturnValueOnce(old.promise).mockReturnValueOnce(next.promise);
    const first = load(); const second = load(); old.reject(new Error('Old failure')); await first;
    expect(useEditorStore.getState().error).toBeNull(); expect(useEditorStore.getState().isLoading).toBe(true);
    next.resolve([row('new')]); await second;
  });
});
it('does not replace a newer selected row context', async () => {
  const response = deferred<{ current: Segment }>();
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('first'), row('second')]);
  vi.mocked(segmentApi.getWithContext).mockReturnValueOnce(response.promise);
  const loading = useEditorStore.getState().loadSegments('f'); await Promise.resolve();
  await useEditorStore.getState().selectSegment(1);
  response.resolve({ current: row('first') }); await loading;
  expect(useEditorStore.getState().segmentContext?.current.id).toBe('second');
});
it('ignores old selection context after a new file load', async () => {
  const first = row('first'); const second = row('second');
  useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first });
  const response = deferred<{ current: Segment }>(); vi.mocked(segmentApi.getWithContext).mockReturnValueOnce(response.promise);
  const selection = useEditorStore.getState().selectSegment(1);
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('new')]);
  await useEditorStore.getState().loadSegments('f'); response.resolve({ current: second }); await selection;
  expect(useEditorStore.getState().segmentContext?.current.id).toBe('new');
});
it('rejects a late file load invoked after selecting a different file', async () => {
  useProjectStore.setState({ currentFile: { id: 'new-file', project_id: 'p' } as ProjectFile });
  const current = row('new'); useEditorStore.setState({ currentSegment: current, segments: [current] });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('old')]);
  await useEditorStore.getState().loadSegments('f');
  expect(useEditorStore.getState().currentSegment).toBe(current);
});
it('rejects a late project load invoked after switching projects', async () => {
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, id: 'other' }, currentFile: null });
  const current = row('new'); useEditorStore.setState({ currentSegment: current, segments: [current] });
  vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([row('old')]);
  await useEditorStore.getState().loadProjectSegments('p');
  expect(useEditorStore.getState().currentSegment).toBe(current);
});

it('rejects a late whole-project load while a file is selected', async () => {
  const current = row('selected-file'); useEditorStore.setState({ currentSegment: current });
  vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([row('project-row')]);
  await useEditorStore.getState().loadProjectSegments('p');
  expect(useEditorStore.getState().currentSegment).toBe(current);
});
it.each(['file', 'project'] as const)('rejects a late %s load after the project is closed', async kind => {
  useProjectStore.setState({ currentProject: null, currentFile: null });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('old')]);
  vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([row('old')]);
  if (kind === 'file') await useEditorStore.getState().loadSegments('f');
  else await useEditorStore.getState().loadProjectSegments('p');
  expect(useEditorStore.getState().currentSegment).toBeNull();
  expect(useEditorStore.getState().segments).toEqual([]);
});
