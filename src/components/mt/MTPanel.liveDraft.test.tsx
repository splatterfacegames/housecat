import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Project, Segment, TranslationResponse, VoiceConsistencyResult, VoiceContext } from '../../types';
import { useEditorStore } from '../../stores/editorStore';
import { useMtStore } from '../../stores/mtStore';
import { useProjectStore } from '../../stores/projectStore';
import { resetMtApiConfiguration } from '../../stores/mtConfigStore';

const mocks = vi.hoisted(() => ({
  translateWithDeepL: vi.fn(),
  findMatchingTerms: vi.fn(),
  getVoiceContext: vi.fn(),
  checkVoiceConsistency: vi.fn(),
}));

vi.mock('../../lib/api', async () => {
  const actual = await vi.importActual<typeof import('../../lib/api')>('../../lib/api');
  return {
    ...actual,
    mtApi: {
      ...actual.mtApi,
      translateWithDeepL: mocks.translateWithDeepL,
    },
    glossaryApi: {
      ...actual.glossaryApi,
      findMatchingTerms: mocks.findMatchingTerms,
    },
    characterApi: {
      ...actual.characterApi,
      getVoiceContext: mocks.getVoiceContext,
      checkVoiceConsistency: mocks.checkVoiceConsistency,
    },
  };
});

import { MTPanel } from './MTPanel';

const segment: Segment = {
  id: 'live-s1',
  file_id: 'live-f1',
  project_id: 'live-p1',
  segment_number: 0,
  source: 'Hello',
  target: 'saved target',
  target_present: true,
  status: 'draft',
  locked: false,
  staged: false,
  match_info: null,
  metadata: {
    original_id: null,
    context_group: null,
    resname: null,
    max_length: null,
    size_unit: null,
    state_qualifier: null,
    properties: { speaker: 'ADA' },
  },
  notes: [],
  created_at: '2026-09-01T00:00:00Z',
  modified_at: '2026-09-01T00:00:00Z',
  modified_by: null, revision: 0, speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null,
};

const project: Project = {
  id: 'live-p1',
  name: 'Live draft test',
  source_lang: 'EN',
  target_lang: 'JA',
  path: 'C:\\live-draft-test',
  created_at: '2026-09-01T00:00:00Z',
  modified_at: '2026-09-01T00:00:00Z',
  stats: {
    total_segments: 1,
    translated_segments: 1,
    reviewed_segments: 0,
    approved_segments: 0,
    total_words: 1,
    translated_words: 1,
  },
  settings: {
    tm_ids: [],
    glossary_ids: [],
    mt_enabled: true,
    auto_propagate: false,
    match_threshold: 70,
  },
};

const voiceContext: VoiceContext = {
  card_id: 'card-live',
  character_name: 'Ada',
  card_revision: 2,
  brief: 'precise',
};

const voiceResult: VoiceConsistencyResult = {
  verdict: 'in_voice',
  rationale: 'Voice matches the character',
  character_name: 'Ada',
  card_revision: 2,
  checked_by: 'test',
};

beforeEach(() => {
  vi.clearAllMocks();
  resetMtApiConfiguration();
  useEditorStore.setState({
    currentSegment: segment,
    editingTarget: segment.target,
    isDirty: false,
  });
  useProjectStore.setState({ currentProject: project });
  useMtStore.setState({
    currentResult: null,
    lastTranslatedSource: null,
    resultIdentity: null,
    resultOwned: false,
    resultOwnerToken: null,
    resultOwner: null,
    isTranslating: false,
    error: null,
    provider: 'deepl',
    configurationRevision: 0,
  });
  mocks.findMatchingTerms.mockResolvedValue([]);
  mocks.getVoiceContext.mockResolvedValue(voiceContext);
  mocks.checkVoiceConsistency.mockResolvedValue(voiceResult);
  mocks.translateWithDeepL.mockResolvedValue({ translated_text: 'こんにちは', provider: 'deepl' } satisfies TranslationResponse);
});

afterEach(cleanup);

it('uses the live editing target for voice checks and replaces an old verdict after a draft edit', async () => {
  render(<MTPanel />);
  await screen.findByRole('checkbox');

  act(() => useEditorStore.getState().setEditingTarget('draft target'));
  expect(useEditorStore.getState().editingTarget).toBe('draft target');
  fireEvent.click(screen.getByRole('button', { name: /check voice consistency/i }));

  await waitFor(() => expect(mocks.checkVoiceConsistency).toHaveBeenCalledWith(
    segment.id,
    segment.source,
    'draft target',
    'http://localhost:11434',
    'translategemma:12b',
  ));
  await waitFor(() => expect(screen.queryByText('Voice matches the character')).not.toBeNull());

  act(() => useEditorStore.getState().setEditingTarget('second draft'));
  await waitFor(() => expect(screen.queryByText('Voice matches the character')).toBeNull());

  fireEvent.click(screen.getByRole('button', { name: /check voice consistency/i }));
  await waitFor(() => expect(mocks.checkVoiceConsistency).toHaveBeenLastCalledWith(
    segment.id,
    segment.source,
    'second draft',
    'http://localhost:11434',
    'translategemma:12b',
  ));
});

it('marks an accepted MT result stale when the live editing target changes', async () => {
  render(<MTPanel />);
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.change(screen.getByPlaceholderText('Enter DeepL API key...'), { target: { value: 'key' } });
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));

  await waitFor(() => expect(mocks.translateWithDeepL).toHaveBeenCalled());
  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', false));

  act(() => useEditorStore.getState().setEditingTarget('draft target'));
  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', true));
});

it('does not revalidate an accepted result when credentials change during a no-segment remount', async () => {
  const firstPanel = render(<MTPanel />);
  await screen.findByRole('checkbox');
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.change(screen.getByPlaceholderText('Enter DeepL API key...'), { target: { value: 'key-one' } });
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));

  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', false));
  firstPanel.unmount();

  act(() => useEditorStore.setState({ currentSegment: null, editingTarget: '' }));
  render(<MTPanel />);
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.change(screen.getByPlaceholderText('Enter DeepL API key...'), { target: { value: 'key-two' } });

  act(() => useEditorStore.setState({ currentSegment: segment, editingTarget: segment.target }));

  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', true));
});
