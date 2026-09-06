import { beforeEach, describe, expect, it, vi } from 'vitest';
import { projectApi, fileApi } from '../lib/api';
import { useProjectStore } from './projectStore';

const project = { id: 'p1', name: 'Demo', source_lang: 'en', target_lang: 'fr', path: '/demo', created_at: '', modified_at: '', stats: { total_segments: 10, translated_segments: 2, reviewed_segments: 1, approved_segments: 0, total_words: 20, translated_words: 4 }, settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 } };
const importedFile = { id: 'f2', project_id: 'p1', filename: 'input.xlf', format: 'xliff' as const, relative_path: 'input.xlf', imported_at: '', modified_at: '', stats: { total_segments: 2, translated_segments: 0, total_words: 4, translated_words: 0 } };
describe('project store', () => {
  beforeEach(() => { useProjectStore.setState({ projects: [], currentProject: null, currentFile: null, files: [], isLoading: false, error: null }); vi.restoreAllMocks(); });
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
