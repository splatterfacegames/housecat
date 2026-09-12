import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Glossary, Project } from '../../types';
import { useGlossaryStore } from '../../stores/glossaryStore';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';

const mocks = vi.hoisted(() => ({
  projectUpdate: vi.fn(),
  glossaryList: vi.fn(),
}));

vi.mock('../../lib/api', async () => {
  const actual = await vi.importActual<typeof import('../../lib/api')>('../../lib/api');
  return {
    ...actual,
    projectApi: {
      ...actual.projectApi,
      update: mocks.projectUpdate,
    },
    glossaryApi: {
      ...actual.glossaryApi,
      list: mocks.glossaryList,
    },
  };
});

import { ProjectSettingsView, restoreChildName } from './ProjectSettingsView';

describe('restore destination naming', () => {
  it('derives a safe new child directory from the selected archive', () => {
    expect(restoreChildName('C:\\Backups\\Client:Demo.housecat')).toBe(
      'Client-Demo-restored',
    );
    expect(restoreChildName('/tmp/.housecat')).toBe('.housecat-restored');
  });
});

function project(glossaryIds: string[] = []): Project {
  return {
    id: 'project-a',
    name: 'Project A',
    source_lang: 'en',
    target_lang: 'fr',
    path: 'C:\\project-a',
    created_at: '',
    modified_at: '',
    stats: {
      total_segments: 0,
      translated_segments: 0,
      reviewed_segments: 0,
      approved_segments: 0,
      total_words: 0,
      translated_words: 0,
    },
    settings: {
      tm_ids: [],
      glossary_ids: glossaryIds,
      mt_enabled: false,
      auto_propagate: false,
      match_threshold: 70,
    },
  };
}

function glossary(id: string, sourceLang = 'en', targetLang = 'fr'): Glossary {
  return {
    id,
    name: `Glossary ${id}`,
    source_lang: sourceLang,
    target_lang: targetLang,
    entry_count: 3,
    created_at: '',
    modified_at: '',
  };
}

async function renderSettings() {
  render(<ProjectSettingsView />);
  await waitFor(() => expect(useGlossaryStore.getState().isLoading).toBe(false));
}

describe('ProjectSettingsView glossary selection', () => {
  beforeEach(() => {
    mocks.projectUpdate.mockReset().mockResolvedValue(undefined);
    mocks.glossaryList.mockReset().mockResolvedValue([]);
    useProjectStore.setState({
      currentProject: project(),
      isLoading: false,
      error: null,
    });
    useTmStore.setState({ tms: [] });
    useGlossaryStore.setState({
      glossaries: [],
      entries: [],
      selectedGlossaryId: null,
      isLoading: false,
      error: null,
    });
  });

  afterEach(() => {
    cleanup();
  });

  it('persists selected compatible glossaries to settings.glossary_ids', async () => {
    mocks.glossaryList.mockResolvedValue([glossary('g1'), glossary('g2')]);

    await renderSettings();

    fireEvent.click(screen.getByText('Glossary g1'));
    fireEvent.click(screen.getByRole('button', { name: 'Save Changes' }));

    await waitFor(() => expect(mocks.projectUpdate).toHaveBeenCalledTimes(1));
    const saved = mocks.projectUpdate.mock.calls[0]?.[0] as Project;
    expect(saved.settings.glossary_ids).toEqual(['g1']);
    expect(useProjectStore.getState().currentProject?.settings.glossary_ids).toEqual(['g1']);
  });

  it('disables glossaries whose language pair does not match the project', async () => {
    mocks.glossaryList.mockResolvedValue([glossary('g1'), glossary('g-de', 'en', 'de')]);

    await renderSettings();

    const incompatibleRow = screen.getByText('Glossary g-de').closest('label');
    const checkbox = incompatibleRow?.querySelector('input[type="checkbox"]');
    expect((checkbox as HTMLInputElement | null)?.disabled).toBe(true);

    fireEvent.click(screen.getByText('Glossary g-de'));
    fireEvent.click(screen.getByRole('button', { name: 'Save Changes' }));

    await waitFor(() => expect(mocks.projectUpdate).toHaveBeenCalledTimes(1));
    const saved = mocks.projectUpdate.mock.calls[0]?.[0] as Project;
    expect(saved.settings.glossary_ids).toEqual([]);
  });

  it('drops stored glossary ids that no longer resolve to a compatible glossary', async () => {
    useProjectStore.setState({ currentProject: project(['gone', 'g1', 'g-de']) });
    mocks.glossaryList.mockResolvedValue([glossary('g1'), glossary('g-de', 'en', 'de')]);

    await renderSettings();

    expect((await screen.findByRole('status')).textContent).toContain('2 selected glossaries');

    fireEvent.click(screen.getByRole('button', { name: 'Save Changes' }));

    await waitFor(() => expect(mocks.projectUpdate).toHaveBeenCalledTimes(1));
    const saved = mocks.projectUpdate.mock.calls[0]?.[0] as Project;
    expect(saved.settings.glossary_ids).toEqual(['g1']);
  });
});
