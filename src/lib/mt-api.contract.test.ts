import { expect, it } from 'vitest';
import { buildOpenAiTranslationInvokePayload } from './api';

it('uses camelCase glossaryHints in the OpenAI invoke payload', () => {
  const payload = buildOpenAiTranslationInvokePayload(
    'key', 'Hello', 'en', 'ja', 'gpt-4o-mini',
    [{ source: 'term', target: '用語', notes: 'inert' }],
  );

  expect(payload).toEqual(expect.objectContaining({
    apiKey: 'key',
    sourceLang: 'en',
    targetLang: 'ja',
    glossaryHints: [{ source: 'term', target: '用語', notes: 'inert' }],
  }));
  expect(payload).not.toHaveProperty('glossary_hints');
});
