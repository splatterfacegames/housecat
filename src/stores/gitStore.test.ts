import { beforeEach, describe, expect, it, vi } from 'vitest';
import { gitApi } from '../lib/api';
import { useGitStore } from './gitStore';

const summary = {
  changes: [
    { segment_id: 's1', file_id: 'f1', filename: 'a.xliff', segment_index: 0, source: 'Hello', old_target: '', new_target: 'Bonjour', staged: false },
    { segment_id: 's2', file_id: 'f1', filename: 'a.xliff', segment_index: 1, source: 'Bye', old_target: 'Au revoir', new_target: 'Salut', staged: true },
  ], files_changed: 1, segments_changed: 2,
};

describe('git store', () => {
  beforeEach(() => { useGitStore.setState({ summary: null, isLoading: false, error: null }); vi.restoreAllMocks(); });

  it('loads the project change summary', async () => {
    vi.spyOn(gitApi, 'getUncommittedChanges').mockResolvedValue(summary);
    await useGitStore.getState().loadChanges('p1');
    expect(useGitStore.getState().summary).toEqual(summary);
    expect(useGitStore.getState().isLoading).toBe(false);
  });

  it('checkpoints unstaged changes, then refreshes the summary', async () => {
    const get = vi.spyOn(gitApi, 'getUncommittedChanges').mockResolvedValueOnce(summary).mockResolvedValueOnce({ ...summary, changes: [], files_changed: 0, segments_changed: 0 });
    const stage = vi.spyOn(gitApi, 'stageSegments').mockResolvedValue(1);
    const commit = vi.spyOn(gitApi, 'commitTranslationChanges').mockResolvedValue('abc123');
    await useGitStore.getState().checkpoint('p1', 'Checkpoint');
    expect(stage).toHaveBeenCalledWith(['s1']);
    expect(commit).toHaveBeenCalledWith('p1', 'Checkpoint');
    expect(get).toHaveBeenCalledTimes(2);
    expect(useGitStore.getState().summary?.changes).toEqual([]);
  });
});
