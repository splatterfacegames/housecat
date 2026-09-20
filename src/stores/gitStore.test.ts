import { beforeEach, describe, expect, it, vi } from 'vitest';
import { gitApi } from '../lib/api';
import { useGitStore } from './gitStore';
import type { ChangeSummary } from '../types';
const summary = { changes: [
  { segment_id: 's1', file_id: 'f1', filename: 'a.xliff', segment_index: 0, source: 'Hello', old_target: '', new_target: 'Bonjour', staged: false },
  { segment_id: 's2', file_id: 'f1', filename: 'a.xliff', segment_index: 1, source: 'Bye', old_target: 'Au revoir', new_target: 'Salut', staged: true },
], files_changed: 1, segments_changed: 2 };
describe('git store', () => {
  beforeEach(() => { useGitStore.setState({ summary: null, summaryProjectId: null, isLoading: false, error: null }); vi.restoreAllMocks(); });
  it('loads the project change summary', async () => { vi.spyOn(gitApi, 'getUncommittedChanges').mockResolvedValue(summary); await useGitStore.getState().loadChanges('p1'); expect(useGitStore.getState().summary).toEqual(summary); });
  it('checkpoints unstaged changes, then refreshes the summary', async () => { const get = vi.spyOn(gitApi, 'getUncommittedChanges').mockResolvedValueOnce(summary).mockResolvedValueOnce({ ...summary, changes: [], files_changed: 0, segments_changed: 0 }); const stage = vi.spyOn(gitApi, 'stageSegments').mockResolvedValue(1); const commit = vi.spyOn(gitApi, 'commitTranslationChanges').mockResolvedValue('abc123'); await useGitStore.getState().checkpoint('p1', 'Checkpoint'); expect(stage).toHaveBeenCalledWith(['s1']); expect(commit).toHaveBeenCalledWith('p1', 'Checkpoint'); expect(get).toHaveBeenCalledTimes(2); expect(useGitStore.getState().summary?.changes).toEqual([]); });
  it('does not reuse project A summary when checkpointing project B', async () => {
    const projectB: ChangeSummary = { ...summary, changes: [{ ...summary.changes[0]!, segment_id: 'b1' }] };
    vi.spyOn(gitApi, 'getUncommittedChanges').mockResolvedValueOnce(summary).mockResolvedValueOnce(projectB);
    const stage = vi.spyOn(gitApi, 'stageSegments').mockResolvedValue(1);
    vi.spyOn(gitApi, 'commitTranslationChanges').mockResolvedValue('b-commit');
    await useGitStore.getState().loadChanges('project-a');
    await useGitStore.getState().checkpoint('project-b', 'B checkpoint');
    expect(stage).toHaveBeenCalledWith(['b1']);
  });
  it('reports load failures without touching the stored summary', async () => {
    vi.spyOn(gitApi, 'getUncommittedChanges').mockRejectedValue(new Error('not a repo'));
    await useGitStore.getState().loadChanges('p1');
    const state = useGitStore.getState();
    expect(state.error).toBe('not a repo');
    expect(state.summary).toBeNull();
    expect(state.isLoading).toBe(false);
  });
  it('returns null from checkpoint when there are no changes', async () => {
    const empty: ChangeSummary = { changes: [], files_changed: 0, segments_changed: 0 };
    vi.spyOn(gitApi, 'getUncommittedChanges').mockResolvedValue(empty);
    const stage = vi.spyOn(gitApi, 'stageSegments');
    const commit = vi.spyOn(gitApi, 'commitTranslationChanges');
    await expect(useGitStore.getState().checkpoint('p1', 'Nothing')).resolves.toBeNull();
    expect(stage).not.toHaveBeenCalled();
    expect(commit).not.toHaveBeenCalled();
    expect(useGitStore.getState().summary).toEqual(empty);
    expect(useGitStore.getState().summaryProjectId).toBe('p1');
  });
  it('surfaces checkpoint failures as an error and a null result', async () => {
    vi.spyOn(gitApi, 'getUncommittedChanges').mockResolvedValue(summary);
    vi.spyOn(gitApi, 'stageSegments').mockRejectedValue(new Error('stage failed'));
    const commit = vi.spyOn(gitApi, 'commitTranslationChanges');
    await expect(useGitStore.getState().checkpoint('p1', 'Checkpoint')).resolves.toBeNull();
    expect(useGitStore.getState().error).toBe('stage failed');
    expect(useGitStore.getState().isLoading).toBe(false);
    expect(commit).not.toHaveBeenCalled();
  });
  it('delegates stage and unstage to the api', async () => {
    const stage = vi.spyOn(gitApi, 'stageSegments').mockResolvedValue(2);
    const unstage = vi.spyOn(gitApi, 'unstageSegments').mockResolvedValue(1);
    await useGitStore.getState().stage(['s1', 's2']);
    await useGitStore.getState().unstage(['s1']);
    expect(stage).toHaveBeenCalledWith(['s1', 's2']);
    expect(unstage).toHaveBeenCalledWith(['s1']);
  });
});
