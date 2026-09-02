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

it('omits optional OpenAI fields instead of sending explicit undefined values', () => {
  const payload = buildOpenAiTranslationInvokePayload('key', 'Hello', 'en', 'ja');
  expect(payload).toEqual({ apiKey: 'key', text: 'Hello', sourceLang: 'en', targetLang: 'ja' });
  expect(Object.prototype.hasOwnProperty.call(payload, 'model')).toBe(false);
  expect(Object.prototype.hasOwnProperty.call(payload, 'glossaryHints')).toBe(false);
  expect(Object.prototype.hasOwnProperty.call(payload, 'characterContext')).toBe(false);
});
