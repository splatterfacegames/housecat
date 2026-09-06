import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createElement } from 'react';
import { ChangesPanel } from '../components/git/ChangesPanel';
import { gitApi, mtApi, watcherApi } from '../lib/api';
import { useProjectStore } from './projectStore';
import type { Project } from '../types';

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => undefined),
}));

const project: Project = {
  id: 'p1',
  name: 'Demo',
  source_lang: 'en',
  target_lang: 'fr',
  path: '/demo',
  created_at: '',
  modified_at: '',
  stats: { total_segments: 1, translated_segments: 1, reviewed_segments: 0, approved_segments: 0, total_words: 1, translated_words: 1 },
  settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 },
};

describe('git checkpoint workflow', () => {
  beforeEach(() => {
    useProjectStore.setState({ currentProject: project });
    vi.spyOn(mtApi, 'listOpenAICompatibleModels').mockResolvedValue([]);
    vi.spyOn(watcherApi, 'startWatchingGit').mockResolvedValue();
    vi.spyOn(watcherApi, 'stopWatchingGit').mockResolvedValue();
    vi.spyOn(console, 'log').mockImplementation(() => undefined);
  });

  afterEach(() => {
    cleanup();
    localStorage.clear();
    vi.restoreAllMocks();
  });

  it('commits all working changes and reloads the list', async () => {
    const getWorkingChanges = vi.spyOn(gitApi, 'getWorkingChanges')
      .mockResolvedValueOnce([{ path: 'messages.xlf', filename: 'messages.xlf', status: 'modified', staged: false }])
      .mockResolvedValue([]);
    const createCheckpoint = vi.spyOn(gitApi, 'createCheckpoint').mockResolvedValue('abc123');
    const onCommitComplete = vi.fn();

    render(createElement(ChangesPanel, { onCommitComplete }));
    const openDialog = await screen.findByRole('button', { name: 'Commit All' });
    await waitFor(() => expect((openDialog as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(openDialog);
    fireEvent.change(screen.getByRole('textbox'), { target: { value: 'Translate greeting' } });
    fireEvent.click(screen.getByRole('button', { name: 'Commit' }));

    await screen.findByText('No uncommitted changes');
    await waitFor(() => {
      expect(createCheckpoint).toHaveBeenCalledWith('/demo', 'Translate greeting');
      expect(getWorkingChanges.mock.calls.length).toBeGreaterThan(1);
      expect(onCommitComplete).toHaveBeenCalledOnce();
    });
  });
});
