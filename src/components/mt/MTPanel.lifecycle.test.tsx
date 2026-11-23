import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { StrictMode, useLayoutEffect } from 'react';
import type {
  Project,
  ProjectFile,
  Segment,
  TranslationResponse,
  VoiceConsistencyResult,
  VoiceContext,
} from '../../types';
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

import { useKeyboardShortcuts } from '../../hooks/useKeyboardShortcuts';
import { MTPanel } from './MTPanel';

const segmentOne: Segment = {
  id: 'lifecycle-s1',
  file_id: 'lifecycle-f1',
  project_id: 'lifecycle-p1',
  segment_number: 0,
  source: 'Hello',
  target: 'first target',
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

const segmentTwo: Segment = {
  ...segmentOne,
  id: 'lifecycle-s2',
  source: 'World',
  target: 'second target',
  target_present: true,
  metadata: {
    ...segmentOne.metadata,
    properties: { speaker: 'BOB' },
  },
};

const project: Project = {
  id: 'lifecycle-p1',
  name: 'Lifecycle test',
  source_lang: 'EN',
  target_lang: 'JA',
  path: 'C:\\lifecycle-test',
  created_at: '2026-09-01T00:00:00Z',
  modified_at: '2026-09-01T00:00:00Z',
  stats: {
    total_segments: 2,
    translated_segments: 2,
    reviewed_segments: 0,
    approved_segments: 0,
    total_words: 2,
    translated_words: 2,
  },
  settings: {
    tm_ids: [],
    glossary_ids: [],
    mt_enabled: true,
    auto_propagate: false,
    match_threshold: 70,
  },
};

const fileOne: ProjectFile = {
  id: 'lifecycle-f1', project_id: 'lifecycle-p1', filename: 'test.xliff', format: 'xliff',
  relative_path: 'test.xliff', imported_at: '2026-09-01T00:00:00Z', modified_at: '2026-09-01T00:00:00Z',
  stats: { total_segments: 2, translated_segments: 2, total_words: 2, translated_words: 2 },
};

const voiceContext: VoiceContext = {
  card_id: 'lifecycle-card',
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

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((promiseResolve, promiseReject) => {
    resolve = promiseResolve;
    reject = promiseReject;
  });
  return { promise, resolve, reject };
}

function ReplacementTree({
  panelKey,
  onReplacementLayout,
}: {
  panelKey: 'A' | 'B';
  onReplacementLayout: () => void;
}) {
  useLayoutEffect(() => {
    if (panelKey === 'B') onReplacementLayout();
  }, [panelKey, onReplacementLayout]);
  useKeyboardShortcuts();
  return (
    <>
      <MTPanel key={panelKey} />
      <textarea aria-label="replacement-shortcut-target" />
    </>
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  // API keys persist now (the credential store; localStorage in this
  // browser-mode test). Start each test with none stored, or a key an earlier
  // test typed would be loaded back and "typing" it again would change nothing.
  for (const name of ["deepl_api_key", "openai_api_key"]) {
    localStorage.removeItem(`housecat_secret_${name}`);
  }
  resetMtApiConfiguration();
  useEditorStore.setState({
    currentSegment: segmentOne,
    editingTarget: segmentOne.target,
    isDirty: false,
  });
  useProjectStore.setState({ currentProject: project, currentFile: fileOne });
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
  mocks.translateWithDeepL.mockResolvedValue({
    translated_text: 'こんにちは',
    provider: 'deepl',
  } satisfies TranslationResponse);
  mocks.checkVoiceConsistency.mockResolvedValue(voiceResult);
});

afterEach(cleanup);

it('invalidates old translation and shortcut ownership in a keyed replacement layout', async () => {
  const secondTranslation = deferred<TranslationResponse>();
  mocks.translateWithDeepL
    .mockResolvedValueOnce({ translated_text: 'accepted', provider: 'deepl' })
    .mockReturnValueOnce(secondTranslation.promise);

  const onReplacementLayout = () => {
    secondTranslation.resolve({ translated_text: 'stale', provider: 'deepl' });
    fireEvent.keyDown(screen.getByLabelText('replacement-shortcut-target'), {
      key: 'm',
      ctrlKey: true,
    });
  };
  const { rerender } = render(
    <ReplacementTree panelKey="A" onReplacementLayout={onReplacementLayout} />
  );

  await screen.findByRole('checkbox');
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.change(screen.getByPlaceholderText('Enter DeepL API key...'), {
    target: { value: 'key-one' },
  });
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));
  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', false));

  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));
  await waitFor(() => expect(mocks.translateWithDeepL).toHaveBeenCalledTimes(2));

  await act(async () => {
    useEditorStore.setState({ currentSegment: segmentTwo, editingTarget: segmentTwo.target });
    rerender(<ReplacementTree panelKey="B" onReplacementLayout={onReplacementLayout} />);
    await Promise.resolve();
    await Promise.resolve();
  });

  await waitFor(() => expect(useMtStore.getState().isTranslating).toBe(false));
  await waitFor(() => expect(useMtStore.getState().currentResult).toEqual({
    translated_text: 'accepted',
    provider: 'deepl',
  }));

  expect(useMtStore.getState().lastTranslatedSource).toBe(segmentOne.source);
  expect(useMtStore.getState().resultOwned).toBe(false);
  expect(useEditorStore.getState().editingTarget).toBe(segmentTwo.target);
});

it('settles an old voice callback without surfacing it after keyed replacement', async () => {
  const oldVoiceCheck = deferred<VoiceConsistencyResult>();
  mocks.checkVoiceConsistency.mockReturnValueOnce(oldVoiceCheck.promise);

  const onReplacementLayout = () => {
    oldVoiceCheck.reject(new Error('old voice failure'));
    fireEvent.keyDown(screen.getByLabelText('replacement-shortcut-target'), {
      key: 'm',
      ctrlKey: true,
    });
  };
  const { rerender } = render(
    <ReplacementTree panelKey="A" onReplacementLayout={onReplacementLayout} />
  );

  await screen.findByRole('checkbox');
  fireEvent.click(screen.getByRole('button', { name: /check voice consistency/i }));
  await waitFor(() => expect(mocks.checkVoiceConsistency).toHaveBeenCalledTimes(1));

  await act(async () => {
    useEditorStore.setState({ currentSegment: segmentTwo, editingTarget: segmentTwo.target });
    rerender(<ReplacementTree panelKey="B" onReplacementLayout={onReplacementLayout} />);
    await Promise.resolve();
    await Promise.resolve();
  });

  await screen.findByRole('checkbox');
  expect(screen.queryByText('old voice failure')).toBeNull();
  expect(screen.queryByText('Voice matches the character')).toBeNull();
});

it('retains the configured credential across an identity-equivalent keyed remount', async () => {
  const onReplacementLayout = vi.fn();
  const remountTranslation = deferred<TranslationResponse>();
  mocks.translateWithDeepL.mockResolvedValueOnce({
    translated_text: 'accepted',
    provider: 'deepl',
  });
  mocks.translateWithDeepL.mockReturnValueOnce(remountTranslation.promise);
  const { rerender } = render(
    <ReplacementTree panelKey="A" onReplacementLayout={onReplacementLayout} />
  );

  await screen.findByRole('checkbox');
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.change(screen.getByPlaceholderText('Enter DeepL API key...'), {
    target: { value: 'key-one' },
  });
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));
  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', false));

  rerender(<ReplacementTree panelKey="B" onReplacementLayout={onReplacementLayout} />);
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));

  await waitFor(() => expect(mocks.translateWithDeepL).toHaveBeenCalledTimes(2));
  remountTranslation.resolve({ translated_text: 'rechecked', provider: 'deepl' });
  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', false));
  expect(mocks.translateWithDeepL.mock.calls[1]?.[0]).toBe('key-one');

  fireEvent.keyDown(screen.getByLabelText('replacement-shortcut-target'), {
    key: 'm',
    ctrlKey: true,
  });
  expect(useEditorStore.getState().editingTarget).toBe('rechecked');
});

it('keeps credential and revision lifetimes stable through StrictMode effect replay', async () => {
  let responseNumber = 0;
  mocks.translateWithDeepL.mockImplementation((() => {
    responseNumber += 1;
    return Promise.resolve({
      translated_text: `result-${responseNumber}`,
      provider: 'deepl',
    });
  }) as typeof mocks.translateWithDeepL);

  const onReplacementLayout = vi.fn();
  const { rerender } = render(
    <StrictMode>
      <ReplacementTree panelKey="A" onReplacementLayout={onReplacementLayout} />
    </StrictMode>
  );

  await screen.findByRole('checkbox');
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.change(screen.getByPlaceholderText('Enter DeepL API key...'), {
    target: { value: 'key-one' },
  });
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));
  await waitFor(() => expect(screen.getByRole('button', { name: /insert translation/i })).toHaveProperty('disabled', false));
  expect(useMtStore.getState().configurationRevision).toBe(1);

  rerender(
    <StrictMode>
      <ReplacementTree panelKey="B" onReplacementLayout={onReplacementLayout} />
    </StrictMode>
  );
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));

  await waitFor(() => expect(mocks.translateWithDeepL).toHaveBeenCalledTimes(2));
  expect(mocks.translateWithDeepL.mock.calls[1]?.[0]).toBe('key-one');
  expect(useMtStore.getState().configurationRevision).toBe(1);
});
