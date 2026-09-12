import { expect, it } from 'vitest';
import {
  admittedTermUsedInText,
  forbiddenTermUsedInText,
  glossaryEntryMatchesText,
} from './glossaryMatching';

const entry = (overrides: Partial<Parameters<typeof glossaryEntryMatchesText>[0]> = {}) => ({
  source_term: '猫',
  case_sensitive: false,
  match_type: 'exact' as const,
  ...overrides,
});

it('uses Unicode-aware exact boundaries and honours case/mode', () => {
  expect(glossaryEntryMatchesText(entry(), '猫です')).toBe(false);
  expect(glossaryEntryMatchesText(entry(), '猫')).toBe(true);
  expect(glossaryEntryMatchesText(entry({ match_type: 'contains' }), '黒猫です')).toBe(true);
  expect(glossaryEntryMatchesText(entry({ source_term: 'API' }), 'api')).toBe(true);
  expect(glossaryEntryMatchesText(entry({ source_term: 'API', case_sensitive: true }), 'api')).toBe(false);
});

it('matches admitted source synonyms under the same rules', () => {
  const e = entry({ source_term: 'server', source_synonyms: ['host', 'backend'] });
  expect(glossaryEntryMatchesText(e, 'Restart the host')).toBe(true);
  expect(glossaryEntryMatchesText(e, 'No backend configured')).toBe(true);
  expect(glossaryEntryMatchesText(e, 'No candidate')).toBe(false);
  // Exact matching still applies to synonyms — "hostage" is not "host".
  expect(glossaryEntryMatchesText(e, 'hostage situation')).toBe(false);
});

it('flags forbidden target forms and accepts admitted ones', () => {
  const e = {
    case_sensitive: false,
    match_type: 'exact' as const,
    target_term: 'サーバー',
    target_synonyms: ['ホスト'],
    forbidden_terms: ['サーバ', '役サーバ'],
  };
  // CJK forbidden terms match without word boundaries — Japanese has none —
  // but a forbidden form covered by the preferred term is not a violation.
  expect(forbiddenTermUsedInText(e, 'これはサーバです')).toBe('サーバ');
  expect(forbiddenTermUsedInText(e, '役サーバを使う')).toBe('役サーバ');
  expect(forbiddenTermUsedInText(e, 'これはサーバーです')).toBeNull();
  expect(forbiddenTermUsedInText(e, '')).toBeNull();

  expect(admittedTermUsedInText(e, 'これはサーバーです')).toBe(true);
  expect(admittedTermUsedInText(e, 'これはホストです')).toBe(true);
  expect(admittedTermUsedInText(e, 'これはサーバです')).toBe(false);
  expect(admittedTermUsedInText(e, '')).toBe(false);
});

it('keeps word boundaries for latin forbidden forms', () => {
  const e = {
    case_sensitive: false,
    match_type: 'exact' as const,
    target_term: 'server',
    forbidden_terms: ['host'],
  };
  expect(forbiddenTermUsedInText(e, 'use host here')).toBe('host');
  expect(forbiddenTermUsedInText(e, 'the hostage ran')).toBeNull();
  expect(forbiddenTermUsedInText(e, 'use the server')).toBeNull();
});
