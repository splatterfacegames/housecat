import { afterEach, describe, expect, it, vi } from 'vitest';
import { projectApi } from './api';

const tauriInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriInvoke }));

describe('projectApi.getStats', () => {
  afterEach(() => {
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    tauriInvoke.mockReset();
  });

  it('calculates current segment stats instead of reading the persisted project snapshot', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    tauriInvoke.mockResolvedValue({
      total_segments: 5,
      translated_segments: 3,
      reviewed_segments: 2,
      approved_segments: 1,
      locked_segments: 0,
      untranslated_segments: 2,
      total_source_words: 20,
      translated_source_words: 13,
      untranslated_source_words: 7,
      total_target_words: 15,
      total_source_chars: 100,
      total_target_chars: 80,
      segment_progress: 60,
      word_progress: 65,
      exact_match_words: 0,
      fuzzy_match_words: 0,
      no_match_words: 20,
      mt_words: 0,
    });

    await expect(projectApi.getStats('project-1')).resolves.toEqual({
      total_segments: 5,
      translated_segments: 3,
      reviewed_segments: 2,
      approved_segments: 1,
      total_words: 20,
      translated_words: 13,
    });
    expect(tauriInvoke).toHaveBeenCalledWith('calculate_project_stats', {
      projectId: 'project-1',
    });
  });
});
