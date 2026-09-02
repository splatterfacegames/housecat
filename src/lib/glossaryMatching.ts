import type { GlossaryEntry } from '../types';

const isWordCharacter = (value: string | undefined): boolean =>
  value !== undefined && /[\p{L}\p{N}_]/u.test(value);

/** Match the same two glossary modes exposed by the native adapter. */
export function glossaryEntryMatchesText(entry: Pick<GlossaryEntry, 'source_term' | 'case_sensitive' | 'match_type'>, text: string): boolean {
  if (!entry.source_term) return false;
  const haystack = entry.case_sensitive ? text : text.toLocaleLowerCase();
  const needle = entry.case_sensitive ? entry.source_term : entry.source_term.toLocaleLowerCase();
  let offset = 0;
  while (offset <= haystack.length - needle.length) {
    const index = haystack.indexOf(needle, offset);
    if (index < 0) return false;
    if (entry.match_type !== 'exact' ||
      (!isWordCharacter(Array.from(haystack)[Array.from(haystack.slice(0, index)).length - 1]) &&
       !isWordCharacter(Array.from(haystack.slice(index + needle.length))[0]))) {
      return true;
    }
    offset = index + Math.max(needle.length, 1);
  }
  return false;
}
