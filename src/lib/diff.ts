/**
 * Diff Utility
 * 
 * Computes word-level diffs between source text and TM match source
 * for fuzzy match highlighting in the TM panel.
 */

import type { DiffChunk, DiffResult } from '../types';

/**
 * Compute word-level diff between current source and TM source
 */
export function computeWordDiff(currentSource: string, tmSource: string): DiffResult {
  const currentWords = tokenize(currentSource);
  const tmWords = tokenize(tmSource);
  
  const lcs = longestCommonSubsequence(currentWords, tmWords);
  const chunks = buildDiffChunks(currentWords, tmWords, lcs);
  
  return {
    source_diff: chunks,
    target_suggestion: '', // Target remains unchanged
  };
}

/**
 * Tokenize text into words while preserving whitespace
 */
function tokenize(text: string): string[] {
  // Split on word boundaries but keep the delimiters
  const tokens: string[] = [];
  let current = '';
  
  for (let i = 0; i < text.length; i++) {
    const char = text[i]!;
    if (/\s/.test(char)) {
      if (current) {
        tokens.push(current);
        current = '';
      }
      tokens.push(char);
    } else if (/[.,!?;:()[\]{}""''«»]/.test(char)) {
      if (current) {
        tokens.push(current);
        current = '';
      }
      tokens.push(char);
    } else {
      current += char;
    }
  }
  
  if (current) {
    tokens.push(current);
  }
  
  return tokens;
}

/**
 * Compute longest common subsequence indices
 */
function longestCommonSubsequence(a: string[], b: string[]): Map<number, number> {
  const m = a.length;
  const n = b.length;
  
  // DP table
  const dp: number[][] = Array(m + 1).fill(null).map(() => Array(n + 1).fill(0));
  
  for (let i = 1; i <= m; i++) {
    for (let j = 1; j <= n; j++) {
      const dpRow = dp[i];
      const dpPrevRow = dp[i - 1];
      if (!dpRow || !dpPrevRow) continue;
      
      if (a[i - 1]?.toLowerCase() === b[j - 1]?.toLowerCase()) {
        dpRow[j] = (dpPrevRow[j - 1] ?? 0) + 1;
      } else {
        dpRow[j] = Math.max(dpPrevRow[j] ?? 0, dpRow[j - 1] ?? 0);
      }
    }
  }
  
  // Backtrack to find LCS indices
  const lcs = new Map<number, number>(); // Maps a index -> b index
  let i = m;
  let j = n;
  
  while (i > 0 && j > 0) {
    const aItem = a[i - 1];
    const bItem = b[j - 1];
    if (aItem && bItem && aItem.toLowerCase() === bItem.toLowerCase()) {
      lcs.set(i - 1, j - 1);
      i--;
      j--;
    } else {
      const dpAbove = dp[i - 1]?.[j] ?? 0;
      const dpLeft = dp[i]?.[j - 1] ?? 0;
      if (dpAbove > dpLeft) {
        i--;
      } else {
        j--;
      }
    }
  }
  
  return lcs;
}

/**
 * Build diff chunks from LCS
 */
function buildDiffChunks(
  current: string[],
  tm: string[],
  lcs: Map<number, number>
): DiffChunk[] {
  const chunks: DiffChunk[] = [];
  
  let currentIdx = 0;
  let tmIdx = 0;
  
  // Sort LCS entries by current index
  const lcsEntries = Array.from(lcs.entries()).sort((a, b) => a[0] - b[0]);
  
  for (const [cIdx, tIdx] of lcsEntries) {
    // Add removed tokens from TM (before match)
    while (tmIdx < tIdx) {
      const token = tm[tmIdx];
      if (token !== undefined) {
        addToChunks(chunks, token, 'removed');
      }
      tmIdx++;
    }
    
    // Add added tokens from current (before match)
    while (currentIdx < cIdx) {
      const token = current[currentIdx];
      if (token !== undefined) {
        addToChunks(chunks, token, 'added');
      }
      currentIdx++;
    }
    
    // Add matching token
    const token = tm[tIdx];
    if (token !== undefined) {
      addToChunks(chunks, token, 'equal');
    }
    
    currentIdx++;
    tmIdx++;
  }
  
  // Add remaining removed tokens from TM
  while (tmIdx < tm.length) {
    const token = tm[tmIdx];
    if (token !== undefined) {
      addToChunks(chunks, token, 'removed');
    }
    tmIdx++;
  }
  
  // Add remaining added tokens from current
  while (currentIdx < current.length) {
    const token = current[currentIdx];
    if (token !== undefined) {
      addToChunks(chunks, token, 'added');
    }
    currentIdx++;
  }
  
  return mergeAdjacentChunks(chunks);
}

/**
 * Add token to chunks, merging with previous if same type
 */
function addToChunks(chunks: DiffChunk[], text: string, type: DiffChunk['type']): void {
  const last = chunks[chunks.length - 1];
  
  if (last && last.type === type) {
    last.text += text;
  } else {
    chunks.push({ text, type });
  }
}

/**
 * Merge adjacent chunks of the same type
 */
function mergeAdjacentChunks(chunks: DiffChunk[]): DiffChunk[] {
  const result: DiffChunk[] = [];
  
  for (const chunk of chunks) {
    const last = result[result.length - 1];
    
    if (last && last.type === chunk.type) {
      last.text += chunk.text;
    } else if (chunk.text) {
      result.push({ ...chunk });
    }
  }
  
  return result;
}

/**
 * Generate diff for display in TM panel
 * This is called client-side when backend doesn't provide diff
 */
export function generateFuzzyDiff(
  currentSource: string,
  tmMatch: { source: string; match_percentage: number }
): DiffChunk[] | null {
  // Only generate diff for fuzzy matches (not exact)
  if (tmMatch.match_percentage >= 100) {
    return null;
  }
  
  // Skip if sources are identical
  if (currentSource.toLowerCase() === tmMatch.source.toLowerCase()) {
    return null;
  }
  
  const result = computeWordDiff(currentSource, tmMatch.source);
  return result.source_diff;
}
