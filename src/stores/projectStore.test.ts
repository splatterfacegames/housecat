import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fileApi, projectApi } from '../lib/api';
import { deriveProjectProgress, useProjectStore } from './projectStore';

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
});
