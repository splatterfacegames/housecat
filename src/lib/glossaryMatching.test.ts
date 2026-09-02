import { expect, it } from 'vitest';
import { glossaryEntryMatchesText } from './glossaryMatching';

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
