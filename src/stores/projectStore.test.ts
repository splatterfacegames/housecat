import { beforeEach, describe, expect, it, vi } from 'vitest';
import { projectApi, fileApi, segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import type { Segment } from '../types';
import { useProjectStore, registerBeforeProjectTransition } from './projectStore';

const project = { id: 'p1', name: 'Demo', source_lang: 'en', target_lang: 'fr', path: '/demo', created_at: '', modified_at: '', stats: { total_segments: 10, translated_segments: 2, reviewed_segments: 1, approved_segments: 0, total_words: 20, translated_words: 4 }, settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 } };
const importedFile = { id: 'f2', project_id: 'p1', filename: 'input.xlf', format: 'xliff' as const, relative_path: 'input.xlf', imported_at: '', modified_at: '', stats: { total_segments: 2, translated_segments: 0, total_words: 4, translated_words: 0 } };
describe('project store', () => {
  beforeEach(() => { useProjectStore.setState({ projects: [], currentProject: null, currentFile: null, files: [], isLoading: false, error: null }); useEditorStore.setState({ currentSegment: null, isDirty: false, editingTarget: '', error: null }); vi.restoreAllMocks(); });
  it('loads projects and opens one with its files', async () => {
    vi.spyOn(projectApi, 'list').mockResolvedValue([project]);
    vi.spyOn(projectApi, 'get').mockResolvedValue(project);
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    await useProjectStore.getState().loadProjects();
    await useProjectStore.getState().openProject('p1');
    expect(useProjectStore.getState().currentProject?.id).toBe('p1');
    expect(useProjectStore.getState().files).toEqual([]);
  });
  it('refreshes progress stats on both current project and project list entry', async () => {
    const nextStats = { ...project.stats, translated_segments: 8 };
    useProjectStore.setState({ projects: [project], currentProject: project });
    vi.spyOn(projectApi, 'getStats').mockResolvedValue(nextStats);
    await useProjectStore.getState().refreshStats();
    expect(useProjectStore.getState().currentProject?.stats.translated_segments).toBe(8);
    expect(useProjectStore.getState().projects[0]?.stats.translated_segments).toBe(8);
  });
  it('selects a newly imported file and refreshes its live project stats', async () => {
    const nextStats = { ...project.stats, total_segments: 2, translated_segments: 0 };
    useProjectStore.setState({ projects: [project], currentProject: project });
    vi.spyOn(fileApi, 'import').mockResolvedValue({ file_id: 'f2', filename: 'input.xlf', segment_count: 2 });
    vi.spyOn(fileApi, 'list').mockResolvedValue([importedFile]);
    vi.spyOn(projectApi, 'getStats').mockResolvedValue(nextStats);

    await useProjectStore.getState().importFile('B:\\fixtures\\input.xlf');

    expect(useProjectStore.getState().currentFile).toEqual(importedFile);
    expect(useProjectStore.getState().currentProject?.stats.total_segments).toBe(2);
    expect(useProjectStore.getState().projects[0]?.stats.total_segments).toBe(2);
  });
});

const draft: Segment = { id: 's1', revision: 0, file_id: 'f2', project_id: 'p1', segment_number: 1, source: 'Hello', target: '', status: 'draft', locked: false, staged: false, metadata: { properties: {} }, notes: [], created_at: '', modified_at: '' };
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: Error) => void;
  const promise = new Promise<T>((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
}

describe('project transitions', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useProjectStore.setState({ projects: [project], currentProject: project, currentFile: importedFile, files: [importedFile], isLoading: false, error: null });
    useEditorStore.setState({ currentSegment: draft, editingTarget: 'Unsaved work', isDirty: true, error: null });
    vi.spyOn(projectApi, 'get').mockResolvedValue({ ...project, id: 'p2' });
    vi.spyOn(projectApi, 'create').mockResolvedValue({ ...project, id: 'p2' });
    vi.spyOn(projectApi, 'delete').mockResolvedValue();
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    vi.spyOn(projectApi, 'getStats').mockResolvedValue(project.stats);
  });

  it.each(['open', 'create', 'close', 'delete'] as const)('preserves the draft and project when %s cannot save', async action => {
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('Disk full'));
    const state = useProjectStore.getState();
    const operation = action === 'open' ? state.openProject('p2') : action === 'create' ? state.createProject('New', 'en', 'fr', 'B:\\new') : action === 'close' ? state.closeProject() : state.deleteProject('p1');
    await Promise.resolve(operation).catch(() => {});
    expect(useProjectStore.getState().currentProject?.id).toBe('p1');
    expect(useProjectStore.getState().currentFile?.id).toBe('f2');
    expect(useEditorStore.getState().editingTarget).toBe('Unsaved work');
    expect(useEditorStore.getState().isDirty).toBe(true);
    expect(projectApi.delete).not.toHaveBeenCalled();
    expect(projectApi.create).not.toHaveBeenCalled();
  });

  it('waits for persistence and refuses a draft changed while saving', async () => {
    const save = deferred<void>();
    vi.spyOn(segmentApi, 'updateTarget').mockReturnValue(save.promise);
    const closing = useProjectStore.getState().closeProject();
    await vi.waitFor(() => expect(segmentApi.updateTarget).toHaveBeenCalled());
    expect(useProjectStore.getState().currentProject?.id).toBe('p1');
    useEditorStore.getState().setEditingTarget('Newer draft');
    save.resolve();
    await closing;
    expect(useProjectStore.getState().currentProject?.id).toBe('p1');
    expect(useEditorStore.getState().editingTarget).toBe('Newer draft');
  });

  it('serializes open and close so a late open cannot resurrect a closed project', async () => {
    useEditorStore.setState({ isDirty: false });
    const loading = deferred<typeof project>();
    vi.spyOn(projectApi, 'get').mockReturnValue(loading.promise);
    const opening = useProjectStore.getState().openProject('p2');
    await vi.waitFor(() => expect(projectApi.get).toHaveBeenCalled());
    const closing = useProjectStore.getState().closeProject();
    loading.resolve({ ...project, id: 'p2' });
    await Promise.all([opening, closing]);
    expect(useProjectStore.getState().currentProject).toBeNull();
    expect(useProjectStore.getState().files).toEqual([]);
  });

  it('clears files and selection when deleting the current project', async () => {
    useEditorStore.setState({ isDirty: false });
    await useProjectStore.getState().deleteProject('p1');
    expect(useProjectStore.getState().files).toEqual([]);
    expect(useProjectStore.getState().currentFile).toBeNull();
  });

  it('awaits session release after saving and blocks replacement if release fails', async () => {
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
    const release = deferred<void>();
    let entered = false;
    const unregister = registerBeforeProjectTransition(async () => {
      expect(useEditorStore.getState().isDirty).toBe(false);
      entered = true;
      await release.promise;
      throw new Error('Host still owns a panel');
    });
    try {
      const closing = useProjectStore.getState().closeProject();
      await vi.waitFor(() => expect(entered).toBe(true));
      expect(useProjectStore.getState().currentProject?.id).toBe('p1');
      release.resolve();
      await closing;
      expect(useProjectStore.getState().currentProject?.id).toBe('p1');
      expect(useProjectStore.getState().error).toBe('Host still owns a panel');
    } finally { unregister(); }
    await useProjectStore.getState().closeProject();
    expect(useProjectStore.getState().currentProject).toBeNull();
  });

  it('retains edits made while a session release is pending', async () => {
    useEditorStore.setState({ isDirty: false });
    const release = deferred<void>();
    let entered = false;
    const unregister = registerBeforeProjectTransition(async () => { entered = true; await release.promise; });
    try {
      const closing = useProjectStore.getState().closeProject();
      await vi.waitFor(() => expect(entered).toBe(true));
      useEditorStore.getState().setEditingTarget('Typed during release');
      release.resolve();
      await closing;
      expect(useProjectStore.getState().currentProject?.id).toBe('p1');
      expect(useEditorStore.getState().isDirty).toBe(true);
    } finally { unregister(); }
  });

  it('keeps the latest file refresh when requests finish out of order', async () => {
    const oldFiles = deferred<typeof importedFile[]>();
    vi.spyOn(fileApi, 'list').mockReturnValueOnce(oldFiles.promise).mockResolvedValue([]);
    const oldRefresh = useProjectStore.getState().refreshFiles();
    await useProjectStore.getState().refreshFiles();
    oldFiles.resolve([importedFile]);
    await oldRefresh;
    expect(useProjectStore.getState().files).toEqual([]);
  });

  it.each(['import', 'reimport'] as const)('keeps the new %s file list when an older refresh finishes', async action => {
    const oldFiles = deferred<typeof importedFile[]>();
    const newFile = { ...importedFile, filename: 'updated.xlf' };
    vi.spyOn(fileApi, 'list').mockReturnValueOnce(oldFiles.promise).mockResolvedValue([newFile]);
    vi.spyOn(fileApi, action).mockResolvedValue({ file_id: 'f2', filename: 'updated.xlf', segment_count: 2 });
    const refreshing = useProjectStore.getState().refreshFiles();
    await (action === 'import' ? useProjectStore.getState().importFile('B:\\updated.xlf') : useProjectStore.getState().reimportFile('f2'));
    oldFiles.resolve([importedFile]);
    await refreshing;
    expect(useProjectStore.getState().files[0]?.filename).toBe('updated.xlf');
  });

  it.each(['import', 'reimport'] as const)('ignores an old %s list response after a newer refresh', async action => {
    const oldFiles = deferred<typeof importedFile[]>();
    const newFile = { ...importedFile, filename: 'updated.xlf' };
    vi.spyOn(fileApi, 'list').mockReturnValueOnce(oldFiles.promise).mockResolvedValue([newFile]);
    vi.spyOn(fileApi, action).mockResolvedValue({ file_id: 'f2', filename: 'input.xlf', segment_count: 2 });
    const importing = action === 'import' ? useProjectStore.getState().importFile('B:\\input.xlf') : useProjectStore.getState().reimportFile('f2');
    await vi.waitFor(() => expect(fileApi.list).toHaveBeenCalled());
    await useProjectStore.getState().refreshFiles();
    oldFiles.resolve([importedFile]);
    await importing;
    expect(useProjectStore.getState().files[0]?.filename).toBe('updated.xlf');
  });

  it('leaves the current project and native session intact when opening it again', async () => {
    let released = false;
    const unregister = registerBeforeProjectTransition(async () => { released = true; });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
    vi.spyOn(projectApi, 'get').mockResolvedValue(project);
    try {
      await useProjectStore.getState().openProject('p1');
      expect(released).toBe(false);
      expect(useProjectStore.getState().currentFile?.id).toBe('f2');
      expect(useEditorStore.getState().isDirty).toBe(true);
      expect(projectApi.get).not.toHaveBeenCalled();
    } finally { unregister(); }
  });

  it('keeps the latest stats when requests finish out of order', async () => {
    const oldStats = deferred<typeof project.stats>();
    vi.spyOn(projectApi, 'getStats').mockReturnValueOnce(oldStats.promise).mockResolvedValue({ ...project.stats, translated_segments: 9 });
    const oldRefresh = useProjectStore.getState().refreshStats();
    await useProjectStore.getState().refreshStats();
    oldStats.resolve(project.stats);
    await oldRefresh;
    expect(useProjectStore.getState().currentProject?.stats.translated_segments).toBe(9);
  });

  it('keeps a newly created project when an older project-list request completes', async () => {
    useEditorStore.setState({ isDirty: false });
    const oldProjects = deferred<typeof project[]>();
    vi.spyOn(projectApi, 'list').mockReturnValue(oldProjects.promise);
    const loading = useProjectStore.getState().loadProjects();
    await useProjectStore.getState().createProject('New', 'en', 'fr', 'B:\\new');
    oldProjects.resolve([project]);
    await loading;
    expect(useProjectStore.getState().projects.map(item => item.id)).toEqual(['p1', 'p2']);
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('does not release the old session when the next project fails to load', async () => {
    vi.spyOn(projectApi, 'get').mockRejectedValue(new Error('Missing project'));
    let released = false;
    const unregister = registerBeforeProjectTransition(async () => { released = true; });
    try {
      await useProjectStore.getState().openProject('p2');
      expect(released).toBe(false);
      expect(useProjectStore.getState().currentProject?.id).toBe('p1');
      expect(useEditorStore.getState().isDirty).toBe(true);
      expect(useProjectStore.getState().isTransitioning).toBe(false);
    } finally { unregister(); }
  });

  it.each(['import', 'reimport'] as const)('finishes stale %s loading without clearing another pending operation', async action => {
    useEditorStore.setState({ isDirty: false });
    const importResult = deferred<{ file_id: string; filename: string; segment_count: number }>();
    vi.spyOn(fileApi, action).mockReturnValue(importResult.promise);
    const importing = action === 'import' ? useProjectStore.getState().importFile('B:\\input.xlf') : useProjectStore.getState().reimportFile('f2');
    await useProjectStore.getState().closeProject();
    const projects = deferred<typeof project[]>();
    vi.spyOn(projectApi, 'list').mockReturnValue(projects.promise);
    const loading = useProjectStore.getState().loadProjects();
    importResult.resolve({ file_id: 'f2', filename: 'input.xlf', segment_count: 2 });
    await importing;
    expect(useProjectStore.getState().isLoading).toBe(true);
    projects.resolve([project]);
    await loading;
    expect(useProjectStore.getState().isLoading).toBe(false);
    expect(useProjectStore.getState().files).toEqual([]);
  });

  it.each(['import', 'reimport'] as const)('clears loading after a stale %s failure without replacing the new error', async action => {
    useEditorStore.setState({ isDirty: false });
    const importResult = deferred<{ file_id: string; filename: string; segment_count: number }>();
    vi.spyOn(fileApi, action).mockReturnValue(importResult.promise);
    const importing = action === 'import' ? useProjectStore.getState().importFile('B:\\input.xlf') : useProjectStore.getState().reimportFile('f2');
    await useProjectStore.getState().closeProject();
    useProjectStore.setState({ error: 'Current error' });
    importResult.reject(new Error('Old import failed'));
    await expect(importing).rejects.toThrow('Old import failed');
    expect(useProjectStore.getState().isLoading).toBe(false);
    expect(useProjectStore.getState().error).toBe('Current error');
  });

  it.each(['refresh', 'reimport'] as const)('ignores an old %s after closing and reopening the same project', async action => {
    useEditorStore.setState({ isDirty: false });
    const files = deferred<typeof importedFile[]>();
    vi.spyOn(fileApi, 'reimport').mockResolvedValue({ file_id: 'f2', filename: 'input.xlf', segment_count: 2 });
    vi.spyOn(fileApi, 'list').mockReturnValueOnce(files.promise).mockResolvedValue([]);
    const refreshing = action === 'refresh' ? useProjectStore.getState().refreshFiles() : useProjectStore.getState().reimportFile('f2');
    await vi.waitFor(() => expect(fileApi.list).toHaveBeenCalled());
    await useProjectStore.getState().closeProject();
    vi.spyOn(projectApi, 'get').mockResolvedValue(project);
    await useProjectStore.getState().openProject('p1');
    files.resolve([importedFile]);
    await refreshing;
    expect(useProjectStore.getState().files).toEqual([]);
    expect(useProjectStore.getState().currentFile).toBeNull();
    expect(useProjectStore.getState().isLoading).toBe(false);
  });
});
