/**
 * Fuzzy subsequence matching for the command palette.
 *
 * Scores how well a query matches a candidate string, rewarding matches at
 * word boundaries and consecutive runs so that "gl" ranks "Glossary" above
 * "Toggle left panel".
 */

export interface FuzzyResult {
  /** Higher is better. */
  score: number;
  /** Indices in the candidate that the query matched, for highlighting. */
  indices: number[];
}

const CONSECUTIVE_BONUS = 8;
const WORD_START_BONUS = 12;
const PREFIX_BONUS = 20;
const GAP_PENALTY = 1;

const isBoundary = (candidate: string, index: number): boolean => {
  if (index === 0) return true;
  const previous = candidate[index - 1];
  return previous === ' ' || previous === '-' || previous === '_' || previous === ':' || previous === '/';
};

/**
 * Match `query` against `candidate` as a case-insensitive subsequence.
 * Returns null when the query is not a subsequence of the candidate.
 */
export function fuzzyMatch(query: string, candidate: string): FuzzyResult | null {
  const trimmed = query.trim();
  if (!trimmed) return { score: 0, indices: [] };

  const needle = trimmed.toLowerCase();
  const haystack = candidate.toLowerCase();

  const indices: number[] = [];
  let score = 0;
  let cursor = 0;
  let previousIndex = -1;

  for (const char of needle) {
    if (char === ' ') continue;

    const found = haystack.indexOf(char, cursor);
    if (found === -1) return null;

    if (previousIndex === found - 1) {
      score += CONSECUTIVE_BONUS;
    } else if (previousIndex !== -1) {
      score -= Math.min(found - previousIndex - 1, 10) * GAP_PENALTY;
    }

    if (isBoundary(candidate, found)) {
      score += found === 0 ? PREFIX_BONUS : WORD_START_BONUS;
    }

    indices.push(found);
    previousIndex = found;
    cursor = found + 1;
  }

  // Shorter candidates are better targets for the same query.
  score -= Math.floor(candidate.length / 10);

  return { score, indices };
}

export interface FuzzyCandidate {
  /** Primary text shown to the user and matched first. */
  title: string;
  /** Extra searchable text (group name, aliases) matched at a discount. */
  keywords?: string[];
}

export interface FuzzyRanking {
  score: number;
  /** Indices into `title`, empty when the match came from a keyword. */
  indices: number[];
}

/**
 * Rank a candidate by its title, falling back to its keywords at a penalty so
 * that a title match always outranks an alias match.
 */
export function rankCandidate(query: string, candidate: FuzzyCandidate): FuzzyRanking | null {
  const titleMatch = fuzzyMatch(query, candidate.title);
  if (titleMatch) return titleMatch;

  for (const keyword of candidate.keywords ?? []) {
    const keywordMatch = fuzzyMatch(query, keyword);
    if (keywordMatch) {
      return { score: keywordMatch.score - 30, indices: [] };
    }
  }

  return null;
}
