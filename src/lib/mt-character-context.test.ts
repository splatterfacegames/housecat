import { beforeEach, expect, it, vi } from 'vitest';
import { mtApi } from './api';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  invoke.mockResolvedValue({ translated_text: 'ok', provider: 'deepl' });
});

it('passes opted-in character context to DeepL', async () => {
  await mtApi.translateWithDeepL('key', 'Hello', 'EN', 'JA', undefined, 'Ada is speaking.');
  expect(invoke).toHaveBeenCalledWith('translate_with_deepl', expect.objectContaining({
    characterContext: 'Ada is speaking.',
  }));
});
