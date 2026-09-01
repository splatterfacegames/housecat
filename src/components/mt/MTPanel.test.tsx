import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  translateWithDeepL: vi.fn(),
  getVoiceContext: vi.fn(),
  findMatchingTerms: vi.fn(),
  setResult: vi.fn(),
  setTranslating: vi.fn(),
  setError: vi.fn(),
  setProvider: vi.fn(),
}));

vi.mock('../../stores/editorStore', () => ({
  useEditorStore: () => ({ currentSegment: { id: 's1', source: 'Hello', target: '' }, insertMatch: vi.fn() }),
}));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: () => ({ currentProject: { id: 'p1', source_lang: 'EN', target_lang: 'JA', settings: { glossary_ids: [] } } }),
}));
vi.mock('../../stores/mtStore', () => ({
  useMtStore: () => ({ currentResult: null, lastTranslatedSource: null, isTranslating: false, error: null, provider: 'deepl', ...mocks }),
}));
vi.mock('../../lib/api', () => ({
  mtApi: { translateWithDeepL: mocks.translateWithDeepL },
  glossaryApi: { findMatchingTerms: mocks.findMatchingTerms },
  characterApi: { getVoiceContext: mocks.getVoiceContext, checkVoiceConsistency: vi.fn() },
}));

import { MTPanel } from './MTPanel';

beforeEach(() => {
  vi.clearAllMocks();
  mocks.getVoiceContext.mockResolvedValue({ character_name: 'Ada', brief: 'precise', card_revision: 2 });
  mocks.findMatchingTerms.mockResolvedValue([]);
  mocks.translateWithDeepL.mockResolvedValue({ translated_text: 'こんにちは', provider: 'deepl' });
});

it('enables character context for default DeepL and sends it on translation', async () => {
  render(<MTPanel />);
  const checkbox = await screen.findByRole('checkbox');
  expect((checkbox as HTMLInputElement).disabled).toBe(false);
  fireEvent.click(checkbox);
  fireEvent.click(screen.getByTitle('MT Settings'));
  fireEvent.change(screen.getByPlaceholderText('Enter DeepL API key...'), { target: { value: 'key' } });
  fireEvent.click(screen.getByRole('button', { name: /Translate with DeepL/i }));
  await waitFor(() => expect(mocks.translateWithDeepL).toHaveBeenCalledWith(
    'key', 'Hello', 'EN', 'JA', undefined, 'Ada is speaking.\nprecise',
  ));
});
