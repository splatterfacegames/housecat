import type { GlossaryEntry } from '../types';

const isWordCharacter = (value: string | undefined): boolean =>
  value !== undefined && /[\p{L}\p{N}_]/u.test(value);

type MatchShape = Pick<GlossaryEntry, 'case_sensitive' | 'match_type'>;

/**
 * Whether one surface form appears in `text` under the entry's own
 * case/exactness rules — the same two modes the native recognizer applies
 * to every term form it scans.
 */
export function termFormMatchesText(entry: MatchShape, term: string, text: string): boolean {
  if (!term) return false;
  const haystack = entry.case_sensitive ? text : text.toLocaleLowerCase();
  const needle = entry.case_sensitive ? term : term.toLocaleLowerCase();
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

/**
 * Match the canonical source term or any admitted source synonym — the
 * same surfaces `GlossaryEntry::matches_in` accepts natively.
 */
export function glossaryEntryMatchesText(
  entry: Pick<GlossaryEntry, 'source_term' | 'source_synonyms' | 'case_sensitive' | 'match_type'>,
  text: string,
): boolean {
  return [entry.source_term, ...(entry.source_synonyms ?? [])].some(
    (term) => termFormMatchesText(entry, term, text),
  );
}

const CJK_CHAR = /[\u3040-\u30ff\u3400-\u9fff\u31f0-\u31ff\uff66-\uff9f]/;

const charBefore = (text: string, index: number) =>
  Array.from(text.slice(0, index)).at(-1);
const charAt = (text: string, index: number) => Array.from(text.slice(index))[0];

/**
 * The first forbidden target form present in `text`, if any — the same
 * surfaces the native `forbidden_terminology` QA rule flags. Returns the
 * matched term so callers can name it in the warning.
 *
 * Boundary matching only applies to non-CJK terms: for CJK there are no
 * space-separated word edges (the native recognizer tokenizes instead), so
 * a boundary test would miss `サーバです` entirely. In exchange a forbidden
 * term covered at the same position by a longer admitted form is not a
 * violation — `サーバ` inside `サーバー` is the preferred term, not misuse.
 */
export function forbiddenTermUsedInText(
  entry: Pick<
    GlossaryEntry,
    'forbidden_terms' | 'target_term' | 'target_synonyms' | 'case_sensitive' | 'match_type'
  >,
  text: string,
): string | null {
  const forbidden = entry.forbidden_terms ?? [];
  if (!text || forbidden.length === 0) return null;

  const fold = (value: string) => (entry.case_sensitive ? value : value.toLocaleLowerCase());
  const haystack = fold(text);
  const admitted = [entry.target_term ?? '', ...(entry.target_synonyms ?? [])]
    .map(fold)
    .filter(Boolean);
  // Longest first: report the most specific forbidden form found.
  const needles = forbidden
    .map((term) => ({ term, folded: fold(term) }))
    .filter(({ folded }) => folded.length > 0)
    .sort((a, b) => b.folded.length - a.folded.length);

  for (const { term, folded } of needles) {
    const needBoundary = entry.match_type === 'exact' && !CJK_CHAR.test(folded);
    let offset = 0;
    for (;;) {
      const index = haystack.indexOf(folded, offset);
      if (index < 0) break;
      const shadowed = admitted.some(
        (form) => form.length > folded.length && haystack.startsWith(form, index),
      );
      const bounded =
        !needBoundary ||
        (!isWordCharacter(charBefore(haystack, index)) &&
          !isWordCharacter(charAt(haystack, index + folded.length)));
      if (!shadowed && bounded) return term;
      offset = index + Math.max(folded.length, 1);
    }
  }
  return null;
}

/**
 * Whether any admitted target form — preferred term or admitted synonym —
 * is present in `text`. The mirror of what the `missing_terminology` QA
 * rule accepts. CJK admitted forms match as substrings for the same
 * boundary-less reason as forbidden forms.
 */
export function admittedTermUsedInText(
  entry: Pick<GlossaryEntry, 'target_term' | 'target_synonyms' | 'case_sensitive' | 'match_type'>,
  text: string,
): boolean {
  if (!text) return false;
  return [entry.target_term, ...(entry.target_synonyms ?? [])].some((term) => {
    if (!term) return false;
    if (entry.match_type === 'exact' && CJK_CHAR.test(term)) {
      const haystack = entry.case_sensitive ? text : text.toLocaleLowerCase();
      const needle = entry.case_sensitive ? term : term.toLocaleLowerCase();
      return haystack.includes(needle);
    }
    return termFormMatchesText(entry, term, text);
  });
}
