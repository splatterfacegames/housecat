import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { RestoreTranslationsDialog } from './RestoreTranslationsDialog';
import type { CommitInfo } from '../../types';

const mocks = vi.hoisted(() => ({
  compare: vi.fn(),
  extractTranslations: vi.fn(),
  applyHistoricalTranslations: vi.fn(),
  loadSegments: vi.fn(),
  project: {
    currentProject: { id: 'project', path: '/project' },
    currentFile: null,
    isTransitioning: false,
    files: [{ id: 'target', project_id: 'project', relative_path: 'locale\\target.xlf' }],
  },
}));

vi.mock('../../lib/api', () => ({ gitApi: mocks }));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => mocks.project, { getState: () => mocks.project }),
}));
vi.mock('../../stores/editorStore', () => ({
  useEditorStore: () => ({ loadSegments: mocks.loadSegments }),
}));

const commit = { id: 'commit', short_id: 'commit', message: 'Checkpoint', parent_ids: [] } as unknown as CommitInfo;

describe('restore translation controls', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.compare.mockResolvedValue({ files: [{ filename: 'source.xlf' }] });
    mocks.extractTranslations.mockResolvedValue({
      total_segments: 1, translated_segments: 1, translations: { source: 'translation' },
    });
    mocks.applyHistoricalTranslations.mockResolvedValue({ matched_count: 1, updated_count: 1, unmatched_count: 0 });
  });
  afterEach(cleanup);

  it('preserves the selected target and overwrite choice when applying', async () => {
    render(<RestoreTranslationsDialog commit={commit} onClose={vi.fn()} onComplete={vi.fn()} />);
    fireEvent.change(await screen.findByRole('combobox', { name: 'Source file from commit' }), { target: { value: 'source.xlf' } });
    fireEvent.change(await screen.findByRole('combobox', { name: 'Target file in current project' }), { target: { value: 'target' } });
    fireEvent.click(screen.getByRole('checkbox', { name: 'Overwrite existing translations' }));
    fireEvent.click(screen.getByRole('button', { name: 'Restore Translations' }));
    await waitFor(() => expect(mocks.applyHistoricalTranslations).toHaveBeenCalledWith('target', { source: 'translation' }, true));
  });

  it('allows clearing the source and disables apply after a target was selected', async () => {
    render(<RestoreTranslationsDialog commit={commit} onClose={vi.fn()} onComplete={vi.fn()} />);
    const source = await screen.findByRole('combobox', { name: 'Source file from commit' });
    fireEvent.change(source, { target: { value: 'source.xlf' } });
    fireEvent.change(await screen.findByRole('combobox', { name: 'Target file in current project' }), { target: { value: 'target' } });
    fireEvent.change(source, { target: { value: '' } });
    expect((screen.getByRole('button', { name: 'Restore Translations' }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByRole('combobox', { name: 'Target file in current project' })).toBeNull();
    expect(mocks.applyHistoricalTranslations).not.toHaveBeenCalled();
  });
});
