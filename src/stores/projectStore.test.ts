import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fileApi, projectApi } from '../lib/api';
import {
  deriveProjectProgress,
  prepareProjectTransition,
  registerBeforeProjectTransition,
  useProjectStore,
} from './projectStore';
import { useEditorStore } from './editorStore';
import { useTmStore } from './tmStore';
import type { ImportResult, ProjectFile } from '../types';

const project = {
  id: 'p1', name: 'Demo', source_lang: 'en', target_lang: 'fr', path: '/demo',
  created_at: '', modified_at: '',
  stats: { total_segments: 10, translated_segments: 2, reviewed_segments: 1, approved_segments: 0, total_words: 20, translated_words: 4 },
  settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 },
};

describe('project store', () => {
  beforeEach(() => {
    useProjectStore.setState({ projects: [], currentProject: null, currentFile: null, files: [], isLoading: false, error: null });
    vi.restoreAllMocks();
  });

  it('loads projects and opens one with its files', async () => {
    vi.spyOn(projectApi, 'list').mockResolvedValue([project]);
    vi.spyOn(projectApi, 'get').mockResolvedValue(project);
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    await useProjectStore.getState().loadProjects();
    await useProjectStore.getState().openProject('p1');
    expect(useProjectStore.getState().currentProject?.id).toBe('p1');
    expect(useProjectStore.getState().files).toEqual([]);
  });

  it('refreshes progress stats on current project and project list entry', async () => {
    const nextStats = { ...project.stats, translated_segments: 8 };
    useProjectStore.setState({ projects: [project], currentProject: project });
    vi.spyOn(projectApi, 'getStats').mockResolvedValue(nextStats);
    await useProjectStore.getState().refreshStats();
    expect(useProjectStore.getState().currentProject?.stats.translated_segments).toBe(8);
    expect(useProjectStore.getState().projects[0]?.stats.translated_segments).toBe(8);
  });

  it('keeps file selection idle when no operation is pending', () => {
    const file = { id: 'file-a', project_id: 'p1', filename: 'a.po' } as unknown as ProjectFile;
    useProjectStore.setState({ currentProject: project, isLoading: true });

    useProjectStore.getState().selectFile(file);

    expect(useProjectStore.getState().currentFile?.id).toBe('file-a');
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('keeps file selection loading while an import is pending, then settles it', async () => {
    const file = { id: 'file-a', project_id: 'p1', filename: 'a.po' } as unknown as ProjectFile;
    let resolveImport!: (result: ImportResult) => void;
    let resolveList!: (files: ProjectFile[]) => void;
    vi.spyOn(fileApi, 'import').mockImplementation(() => new Promise(resolve => { resolveImport = resolve; }));
    vi.spyOn(fileApi, 'list').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));
    useProjectStore.setState({ currentProject: project, files: [file] });

    const importing = useProjectStore.getState().importFile('/a.po');
    useProjectStore.getState().selectFile(file);
    expect(useProjectStore.getState().isLoading).toBe(true);
    resolveImport({ file_id: 'file-a', filename: 'a.po', segment_count: 1 });
    await Promise.resolve();
    resolveList([file]);
    await importing;

    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('invalidates TM results synchronously when project TM settings change', async () => {
    useProjectStore.setState({ currentProject: project });
    useTmStore.setState({
      currentMatches: [{} as never],
      concordanceResults: [{} as never],
      concordanceProjectId: 'p1',
      concordanceSettingsKey: 'old-settings',
    });
    vi.spyOn(projectApi, 'update').mockResolvedValue();

    const updated = { ...project, settings: { ...project.settings, tm_ids: ['tm-new'], match_threshold: 99 } };
    const updating = useProjectStore.getState().updateProject(updated);

    expect(useTmStore.getState().currentMatches).toEqual([]);
    expect(useTmStore.getState().concordanceResults).toEqual([]);
    await updating;
  });

  it('derives segment and word progress, including empty projects', () => {
    expect(deriveProjectProgress(project.stats)).toEqual({ segment: 20, word: 20 });
    expect(deriveProjectProgress({ ...project.stats, total_segments: 0, total_words: 0 })).toEqual({ segment: 0, word: 0 });
  });

  it('does not reopen a project when close supersedes an in-flight open', async () => {
    let resolveProject!: (value: typeof project) => void;
    vi.spyOn(projectApi, 'get').mockImplementation(() => new Promise(resolve => { resolveProject = resolve; }));
    const list = vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    const opening = useProjectStore.getState().openProject('p1');
    useProjectStore.getState().closeProject();
    resolveProject(project);
    await opening;
    expect(useProjectStore.getState().currentProject).toBeNull();
    expect(list).not.toHaveBeenCalled();
  });

  it('keeps the newest project open when older project loading completes later', async () => {
    const resolves = new Map<string, (value: typeof project) => void>();
    vi.spyOn(projectApi, 'get').mockImplementation((id: string) => new Promise(resolve => { resolves.set(id, resolve); }));
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    const openingP = useProjectStore.getState().openProject('p1');
    const projectQ = { ...project, id: 'p2' };
    const openingQ = useProjectStore.getState().openProject('p2');
    resolves.get('p2')!(projectQ);
    await openingQ;
    resolves.get('p1')!(project);
    await openingP;
    expect(useProjectStore.getState().currentProject?.id).toBe('p2');
  });

  it('keeps the newest project list when an older load completes later', async () => {
    const resolves: Array<(value: typeof project[]) => void> = [];
    vi.spyOn(projectApi, 'list').mockImplementation(() => new Promise(resolve => { resolves.push(resolve); }));
    const older = useProjectStore.getState().loadProjects();
    const newer = useProjectStore.getState().loadProjects();
    resolves[1]!([{ ...project, id: 'newer' }]);
    await newer;
    resolves[0]!([{ ...project, id: 'older' }]);
    await older;
    expect(useProjectStore.getState().projects.map(item => item.id)).toEqual(['newer']);
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('keeps a durable create in the project list after a newer project opens', async () => {
    let resolveCreateA!: (value: typeof project) => void;
    let resolveCreateB!: (value: typeof project) => void;
    vi.spyOn(projectApi, 'create').mockImplementationOnce(() => new Promise(resolve => { resolveCreateA = resolve; }))
      .mockImplementationOnce(() => new Promise(resolve => { resolveCreateB = resolve; }));
    vi.spyOn(projectApi, 'get').mockResolvedValue({ ...project, id: 'p2' });
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    const projectA = { ...project, id: 'created-a' };
    const projectB = { ...project, id: 'created-b' };

    const creatingA = useProjectStore.getState().createProject('A', 'en', 'fr', '/a');
    const creatingB = useProjectStore.getState().createProject('B', 'en', 'fr', '/b');
    resolveCreateB(projectB);
    await creatingB;
    resolveCreateA(projectA);
    await expect(creatingA).resolves.toMatchObject({ id: 'created-a' });

    expect(useProjectStore.getState().projects.map(item => item.id)).toEqual(['created-b', 'created-a']);
    expect(useProjectStore.getState().currentProject?.id).toBe('created-b');
  });

  it('does not let an older project list erase a durable create', async () => {
    let resolveList!: (value: typeof project[]) => void;
    vi.spyOn(projectApi, 'list').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));
    const created = { ...project, id: 'created' };
    vi.spyOn(projectApi, 'create').mockResolvedValue(created);
    const loading = useProjectStore.getState().loadProjects();
    await useProjectStore.getState().createProject('Created', 'en', 'fr', '/created');
    resolveList([]);
    await loading;
    expect(useProjectStore.getState().projects.map(item => item.id)).toEqual(['created']);
  });

  it('does not let a list started during create erase its later durable result', async () => {
    let resolveCreate!: (value: typeof project) => void;
    let resolveList!: (value: typeof project[]) => void;
    const created = { ...project, id: 'created' };
    vi.spyOn(projectApi, 'create').mockImplementation(() => new Promise(resolve => { resolveCreate = resolve; }));
    vi.spyOn(projectApi, 'list').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));
    const creating = useProjectStore.getState().createProject('Created', 'en', 'fr', '/created');
    const loading = useProjectStore.getState().loadProjects();
    resolveCreate(created);
    await creating;
    resolveList([]);
    await loading;
    expect(useProjectStore.getState().projects.map(item => item.id)).toEqual(['created']);
  });

  it('keeps loading owned while an overlapping project list fails before create succeeds', async () => {
    let resolveCreate!: (value: typeof project) => void;
    let rejectList!: (error: Error) => void;
    const created = { ...project, id: 'created' };
    vi.spyOn(projectApi, 'create').mockImplementation(() => new Promise(resolve => { resolveCreate = resolve; }));
    vi.spyOn(projectApi, 'list').mockImplementation(() => new Promise((_resolve, reject) => { rejectList = reject; }));

    const loading = useProjectStore.getState().loadProjects();
    const creating = useProjectStore.getState().createProject('Created', 'en', 'fr', '/created');
    rejectList(new Error('stale list failure'));
    await loading;
    expect(useProjectStore.getState().isLoading).toBe(true);
    resolveCreate(created);
    await creating;

    expect(useProjectStore.getState().projects.map(item => item.id)).toEqual(['created']);
    expect(useProjectStore.getState().error).toBeNull();
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('does not let an older project list revive a durably deleted project', async () => {
    let resolveList!: (value: typeof project[]) => void;
    vi.spyOn(projectApi, 'list').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));
    vi.spyOn(projectApi, 'delete').mockResolvedValue();
    useProjectStore.setState({ projects: [project] });
    const loading = useProjectStore.getState().loadProjects();
    await useProjectStore.getState().deleteProject(project.id);
    resolveList([project]);
    await loading;
    expect(useProjectStore.getState().projects).toEqual([]);
  });

  it('keeps a late update success out of the newer project loader while reconciling its list row', async () => {
    const updated = { ...project, name: 'Updated' };
    const projectB = { ...project, id: 'p2' };
    let resolveUpdate!: () => void;
    let resolveOpen!: (value: typeof project) => void;
    vi.spyOn(projectApi, 'update').mockImplementation(() => new Promise(resolve => { resolveUpdate = resolve; }));
    vi.spyOn(projectApi, 'get').mockImplementation(() => new Promise(resolve => { resolveOpen = resolve; }));
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    useProjectStore.setState({ projects: [project], currentProject: project });

    const updating = useProjectStore.getState().updateProject(updated);
    const opening = useProjectStore.getState().openProject('p2');
    resolveUpdate();
    await updating;
    expect(useProjectStore.getState().projects[0]?.name).toBe('Updated');
    expect(useProjectStore.getState().isLoading).toBe(true);
    resolveOpen(projectB);
    await opening;
    expect(useProjectStore.getState().currentProject?.id).toBe('p2');
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('suppresses a late delete failure while a newer project is opening', async () => {
    let rejectDelete!: (error: Error) => void;
    let resolveOpen!: (value: typeof project) => void;
    vi.spyOn(projectApi, 'delete').mockImplementation(() => new Promise((_resolve, reject) => { rejectDelete = reject; }));
    vi.spyOn(projectApi, 'get').mockImplementation(() => new Promise(resolve => { resolveOpen = resolve; }));
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    useProjectStore.setState({ projects: [project], currentProject: project });

    const deleting = useProjectStore.getState().deleteProject(project.id);
    const opening = useProjectStore.getState().openProject('p2');
    rejectDelete(new Error('late delete failure'));
    await deleting;
    expect(useProjectStore.getState().error).toBeNull();
    expect(useProjectStore.getState().isLoading).toBe(true);
    resolveOpen({ ...project, id: 'p2' });
    await opening;
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('does not publish an import file list after the project is closed', async () => {
    const current = { ...project, id: 'p1' };
    const imported = { id: 'file-a', project_id: 'p1', name: 'a', path: '/a', source_lang: 'en', target_lang: 'fr' };
    let resolveImport!: (value: ImportResult) => void;
    let resolveList!: (value: ProjectFile[]) => void;
    vi.spyOn(fileApi, 'import').mockImplementation(() => new Promise(resolve => { resolveImport = resolve; }));
    vi.spyOn(fileApi, 'list').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));
    useProjectStore.setState({ currentProject: current });
    const importing = useProjectStore.getState().importFile('/a');
    resolveImport(imported as unknown as ImportResult);
    await Promise.resolve();
    useProjectStore.getState().closeProject();
    resolveList([imported] as unknown as ProjectFile[]);
    await importing;
    expect(useProjectStore.getState().currentProject).toBeNull();
    expect(useProjectStore.getState().files).toEqual([]);
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('marks an old import callback stale after A→B→A and retains the backend file id', async () => {
    const projectA = { ...project, id: 'p1' };
    const fileA = { id: 'file-a', project_id: 'p1', filename: 'same.po' } as unknown as ProjectFile;
    let resolveImport!: (value: ImportResult) => void;
    vi.spyOn(fileApi, 'import').mockImplementation(() => new Promise(resolve => { resolveImport = resolve; }));
    vi.spyOn(fileApi, 'list').mockResolvedValue([fileA]);
    useProjectStore.setState({ currentProject: projectA });

    const importing = useProjectStore.getState().importFile('/old/same.po');
    useProjectStore.getState().closeProject();
    // Simulate reopening the same project identity: the open token is still
    // different, so the original modal continuation must remain stale.
    useProjectStore.setState({ currentProject: projectA });
    resolveImport({ file_id: 'file-a', filename: 'same.po', segment_count: 1 });
    const result = await importing;

    expect(result).toMatchObject({ file_id: 'file-a', owned: false });
    expect(useProjectStore.getState().files).toEqual([]);
  });

  it('does not let an unresolved old-session refresh block a new A session', async () => {
    const current = { ...project, id: 'p1' };
    const oldFile = { id: 'file-old', project_id: 'p1', filename: 'old.po' } as unknown as ProjectFile;
    const newFile = { id: 'file-new', project_id: 'p1', filename: 'new.po' } as unknown as ProjectFile;
    let resolveOldList!: (files: ProjectFile[]) => void;
    vi.spyOn(fileApi, 'import')
      .mockResolvedValueOnce({ file_id: 'file-old', filename: 'old.po', segment_count: 1 })
      .mockResolvedValueOnce({ file_id: 'file-new', filename: 'new.po', segment_count: 1 });
    vi.spyOn(fileApi, 'list')
      .mockImplementationOnce(() => new Promise(resolve => { resolveOldList = resolve; }))
      .mockResolvedValueOnce([newFile]);
    useProjectStore.setState({ currentProject: current });

    const oldImport = useProjectStore.getState().importFile('/old.po');
    await Promise.resolve();
    useProjectStore.getState().closeProject();
    // Reopen the same project identity with a new session while old A's
    // authoritative refresh is still unresolved.
    useProjectStore.setState({ currentProject: current, files: [] });
    const newImport = useProjectStore.getState().importFile('/new.po');
    const newResult = await newImport;

    expect(newResult.owned).toBe(true);
    expect(useProjectStore.getState().files).toEqual([newFile]);
    resolveOldList([oldFile]);
    await oldImport;
  });

  it('keeps an owned import continuation valid through its exact file selection', async () => {
    const current = { ...project, id: 'p1' };
    const fileA = { id: 'file-a', project_id: 'p1', filename: 'same.po' } as unknown as ProjectFile;
    const fileB = { id: 'file-b', project_id: 'p1', filename: 'other.po' } as unknown as ProjectFile;
    vi.spyOn(fileApi, 'import').mockResolvedValue({ file_id: 'file-a', filename: 'same.po', segment_count: 1 });
    vi.spyOn(fileApi, 'list').mockResolvedValue([fileA, fileB]);
    useProjectStore.setState({ currentProject: current });

    const result = await useProjectStore.getState().importFile('/same.po');
    expect(result.owned).toBe(true);
    expect(useProjectStore.getState().isImportOperationOwned(result.operationToken, 'p1')).toBe(true);
    useProjectStore.getState().selectFile(fileA, result.operationToken);
    expect(useProjectStore.getState().isImportOperationOwned(result.operationToken, 'p1', 'file-a')).toBe(true);
    useProjectStore.getState().selectFile(fileB);
    expect(useProjectStore.getState().isImportOperationOwned(result.operationToken, 'p1', 'file-a')).toBe(false);
  });

  it('revokes a selected import continuation when a newer background import starts', async () => {
    const current = { ...project, id: 'p1' };
    const fileA = { id: 'file-a', project_id: 'p1', filename: 'a.po' } as unknown as ProjectFile;
    let resolveSecond!: (result: ImportResult) => void;
    vi.spyOn(fileApi, 'import')
      .mockResolvedValueOnce({ file_id: 'file-a', filename: 'a.po', segment_count: 1 })
      .mockImplementationOnce(() => new Promise(resolve => { resolveSecond = resolve; }));
    vi.spyOn(fileApi, 'list').mockResolvedValue([fileA]);
    useProjectStore.setState({ currentProject: current, files: [fileA] });

    const first = await useProjectStore.getState().importFile('/a.po');
    useProjectStore.getState().selectFile(fileA, first.operationToken);
    expect(useProjectStore.getState().isImportOperationOwned(first.operationToken, 'p1', 'file-a')).toBe(true);

    const second = useProjectStore.getState().importFile('/background.po');
    expect(useProjectStore.getState().isImportOperationOwned(first.operationToken, 'p1', 'file-a')).toBe(false);
    resolveSecond({ file_id: 'file-b', filename: 'b.po', segment_count: 1 });
    await second;
  });

  it('does not report an owned import until its authoritative file refresh contains the result', async () => {
    const current = { ...project, id: 'p1' };
    const fileB = { id: 'file-b', project_id: 'p1', filename: 'b.po' } as unknown as ProjectFile;
    let resolveList!: (files: ProjectFile[]) => void;
    vi.spyOn(fileApi, 'import').mockResolvedValue({ file_id: 'file-b', filename: 'b.po', segment_count: 1 });
    vi.spyOn(fileApi, 'list').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));
    useProjectStore.setState({ currentProject: current });

    const importing = useProjectStore.getState().importFile('/b.po');
    await Promise.resolve();
    let settled = false;
    void importing.then(() => { settled = true; });
    await Promise.resolve();
    expect(settled).toBe(false);
    resolveList([fileB]);
    const result = await importing;
    expect(result.owned).toBe(true);
    expect(useProjectStore.getState().files).toEqual([fileB]);
  });

  it('keeps durable import success when the authoritative refresh fails', async () => {
    const current = { ...project, id: 'p1' };
    vi.spyOn(fileApi, 'import').mockResolvedValue({ file_id: 'file-a', filename: 'a.po', segment_count: 1 });
    vi.spyOn(fileApi, 'list').mockRejectedValue(new Error('refresh unavailable'));
    useProjectStore.setState({ currentProject: current });

    const result = await useProjectStore.getState().importFile('/a.po');

    expect(result).toMatchObject({ file_id: 'file-a', owned: false });
    expect(useProjectStore.getState().error).toBeNull();
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('does not authorize reimport when its refreshed file is omitted', async () => {
    const current = { ...project, id: 'p1' };
    const fileA = { id: 'file-a', project_id: 'p1', filename: 'a.po' } as unknown as ProjectFile;
    vi.spyOn(fileApi, 'reimport').mockResolvedValue({ file_id: 'file-a', filename: 'a.po', segment_count: 1 });
    vi.spyOn(fileApi, 'list').mockResolvedValue([]);
    useProjectStore.setState({ currentProject: current, currentFile: fileA, files: [fileA] });

    const result = await useProjectStore.getState().reimportFile('file-a');

    expect(result).toMatchObject({ file_id: 'file-a', owned: false });
    expect(useProjectStore.getState().files).toEqual([]);
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('does not let a detached old-session completion invalidate a new A refresh', async () => {
    const current = { ...project, id: 'p1' };
    const oldFile = { id: 'file-old', project_id: 'p1', filename: 'old.po' } as unknown as ProjectFile;
    const newFile = { id: 'file-new', project_id: 'p1', filename: 'new.po' } as unknown as ProjectFile;
    let resolveOldImport!: (result: ImportResult) => void;
    let resolveOldList!: (files: ProjectFile[]) => void;
    vi.spyOn(fileApi, 'import')
      .mockImplementationOnce(() => new Promise(resolve => { resolveOldImport = resolve; }))
      .mockResolvedValueOnce({ file_id: 'file-new', filename: 'new.po', segment_count: 1 });
    vi.spyOn(fileApi, 'list')
      .mockImplementationOnce(() => new Promise(resolve => { resolveOldList = resolve; }))
      .mockResolvedValueOnce([newFile]);
    useProjectStore.setState({ currentProject: current });

    const oldImport = useProjectStore.getState().importFile('/old.po');
    resolveOldImport({ file_id: oldFile.id, filename: oldFile.filename, segment_count: 1 });
    await Promise.resolve();
    useProjectStore.getState().closeProject();
    useProjectStore.setState({ currentProject: current, files: [] });
    const newImport = useProjectStore.getState().importFile('/new.po');
    const newResult = await newImport;

    expect(newResult.owned).toBe(true);
    expect(useProjectStore.getState().files).toEqual([newFile]);
    // The old A refresh settles after the new A session and must not poison it.
    resolveOldList([oldFile]);
    await oldImport;
  });

  it('does not publish a reimport file list after switching projects', async () => {
    const current = { ...project, id: 'p1' };
    const imported = { id: 'file-a', project_id: 'p1', name: 'a', path: '/a', source_lang: 'en', target_lang: 'fr' };
    let resolveReimport!: (value: ImportResult) => void;
    let resolveList!: (value: ProjectFile[]) => void;
    vi.spyOn(fileApi, 'reimport').mockImplementation(() => new Promise(resolve => { resolveReimport = resolve; }));
    vi.spyOn(fileApi, 'list').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));
    useProjectStore.setState({ currentProject: current });
    const reimporting = useProjectStore.getState().reimportFile('file-a');
    resolveReimport(imported as unknown as ImportResult);
    await Promise.resolve();
    useProjectStore.setState({ currentProject: { ...project, id: 'p2' }, currentFile: null, files: [] });
    useProjectStore.getState().closeProject();
    resolveList([imported] as unknown as ProjectFile[]);
    await reimporting;
    expect(useProjectStore.getState().files).toEqual([]);
    expect(useProjectStore.getState().currentProject).toBeNull();
  });

  it('reconciles both overlapping imports when A finishes before B', async () => {
    const current = { ...project, id: 'p1' };
    const fileA = { id: 'file-a', project_id: 'p1', filename: 'a', name: 'a' } as unknown as ProjectFile;
    const fileB = { id: 'file-b', project_id: 'p1', filename: 'b', name: 'b' } as unknown as ProjectFile;
    const resolveImports = new Map<string, (value: ImportResult) => void>();
    const resolveLists: Array<(value: ProjectFile[]) => void> = [];
    vi.spyOn(fileApi, 'import').mockImplementation((_projectId: string, path: string) => new Promise(resolve => { resolveImports.set(path, resolve); }));
    vi.spyOn(fileApi, 'list').mockImplementation(() => new Promise(resolve => { resolveLists.push(resolve); }));
    useProjectStore.setState({ currentProject: current });

    const importingA = useProjectStore.getState().importFile('/a');
    resolveImports.get('/a')!(fileA as never);
    await Promise.resolve();
    const importingB = useProjectStore.getState().importFile('/b');
    resolveImports.get('/b')!(fileB as never);
    await Promise.resolve();
    await Promise.resolve();
    resolveLists[0]!([fileA]);
    await Promise.resolve();
    await Promise.resolve();
    resolveLists[1]!([fileA, fileB]);
    await Promise.all([importingA, importingB]);

    expect(useProjectStore.getState().files.map(file => file.id)).toEqual(['file-a', 'file-b']);
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('reconciles the later durable import after B finishes before A', async () => {
    const current = { ...project, id: 'p1' };
    const fileA = { id: 'file-a', project_id: 'p1', filename: 'a', name: 'a' } as unknown as ProjectFile;
    const fileB = { id: 'file-b', project_id: 'p1', filename: 'b', name: 'b' } as unknown as ProjectFile;
    const resolveImports = new Map<string, (value: ImportResult) => void>();
    const resolveLists: Array<(value: ProjectFile[]) => void> = [];
    vi.spyOn(fileApi, 'import').mockImplementation((_projectId: string, path: string) => new Promise(resolve => { resolveImports.set(path, resolve); }));
    vi.spyOn(fileApi, 'list').mockImplementation(() => new Promise(resolve => { resolveLists.push(resolve); }));
    useProjectStore.setState({ currentProject: current });

    const importingA = useProjectStore.getState().importFile('/a');
    const importingB = useProjectStore.getState().importFile('/b');
    resolveImports.get('/b')!(fileB as never);
    await Promise.resolve();
    await Promise.resolve();
    resolveLists[0]!([fileB]);
    resolveImports.get('/a')!(fileA as never);
    await Promise.resolve();
    await Promise.resolve();
    resolveLists[1]!([fileA, fileB]);
    await Promise.all([importingA, importingB]);

    expect(useProjectStore.getState().files.map(file => file.id)).toEqual(['file-a', 'file-b']);
    expect(useProjectStore.getState().isLoading).toBe(false);
  });

  it('serializes reimport and import refreshes without losing either durable file', async () => {
    const current = { ...project, id: 'p1' };
    const fileA = { id: 'file-a', project_id: 'p1', filename: 'a', name: 'a' } as unknown as ProjectFile;
    const fileB = { id: 'file-b', project_id: 'p1', filename: 'b', name: 'b' } as unknown as ProjectFile;
    let resolveReimportCall!: (value: ImportResult) => void;
    let resolveImportCall!: (value: ImportResult) => void;
    const resolveLists: Array<(value: ProjectFile[]) => void> = [];
    vi.spyOn(fileApi, 'reimport').mockImplementation(() => new Promise(resolve => { resolveReimportCall = resolve; }));
    vi.spyOn(fileApi, 'import').mockImplementation(() => new Promise(resolve => { resolveImportCall = resolve; }));
    vi.spyOn(fileApi, 'list').mockImplementation(() => new Promise(resolve => { resolveLists.push(resolve); }));
    useProjectStore.setState({ currentProject: current, currentFile: fileA, files: [fileA] });

    const reimporting = useProjectStore.getState().reimportFile('file-a');
    resolveReimportCall(fileA as never);
    await Promise.resolve();
    const importing = useProjectStore.getState().importFile('/b');
    resolveImportCall(fileB as never);
    await Promise.resolve();
    await Promise.resolve();
    resolveLists[0]!([fileA]);
    await Promise.resolve();
    await Promise.resolve();
    resolveLists[1]!([fileA, fileB]);
    await Promise.all([reimporting, importing]);

    expect(useProjectStore.getState().files.map(file => file.id)).toEqual(['file-a', 'file-b']);
  });

  it('runs transition hooks before the project changes, and unregisters cleanly', async () => {
    useProjectStore.setState({ currentProject: project as never });
    const seen: string[] = [];
    const unregister = registerBeforeProjectTransition(async transition => {
      seen.push(`${transition.kind}:${transition.fromProjectId}->${transition.toProjectId}`);
    });

    await prepareProjectTransition('open', 'p2');
    expect(seen).toEqual(['open:p1->p2']);

    unregister();
    await prepareProjectTransition('close', null);
    expect(seen).toEqual(['open:p1->p2']);
  });

  it('refuses a transition whose hook cannot release, leaving the project open', async () => {
    useProjectStore.setState({ currentProject: project as never });
    const unregister = registerBeforeProjectTransition(async () => {
      throw new Error('a secondary window still owns the editor');
    });
    try {
      await expect(prepareProjectTransition('open', 'p2')).rejects.toThrow(
        'a secondary window still owns the editor',
      );
      // The caller aborts before touching the store, so the project stands.
      expect(useProjectStore.getState().currentProject?.id).toBe('p1');
    } finally {
      unregister();
    }
  });

  it('refuses a transition that would abandon a dirty draft', async () => {
    useProjectStore.setState({ currentProject: project as never });
    useEditorStore.setState({ isDirty: true, error: null });
    vi.spyOn(useEditorStore.getState(), 'saveSegment').mockResolvedValue(false);
    await expect(prepareProjectTransition('open', 'p2')).rejects.toThrow(/draft/i);
    useEditorStore.setState({ isDirty: false });
  });

  it('refreshFiles re-reads the open project and ignores a superseded session', async () => {
    const files = [{ id: 'f1', project_id: 'p1', filename: 'a.xlf' }] as unknown as ProjectFile[];
    useProjectStore.setState({ currentProject: project as never, files: [] });
    vi.spyOn(fileApi, 'list').mockResolvedValue(files);

    await useProjectStore.getState().refreshFiles();
    expect(useProjectStore.getState().files).toHaveLength(1);

    // A refresh whose project was closed underneath it must not publish.
    useProjectStore.setState({ files: [] });
    const pending = useProjectStore.getState().refreshFiles();
    useProjectStore.getState().closeProject();
    await pending;
    expect(useProjectStore.getState().files).toEqual([]);
  });
});
