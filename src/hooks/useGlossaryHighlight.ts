/**
 * useGlossaryHighlight Hook
 * 
 * Fetches matching glossary terms for the current segment source text.
 * Used to highlight terms in the editor.
 */

import { useState, useEffect, useRef } from 'react';
import { glossaryApi } from '../lib/api';
import type { GlossaryEntry } from '../types';

interface UseGlossaryHighlightOptions {
  /** Enable/disable fetching */
  enabled?: boolean;
  /** Debounce delay in ms */
  debounceMs?: number;
}

interface UseGlossaryHighlightResult {
  /** Matching glossary terms */
  terms: GlossaryEntry[];
  /** Whether terms are being fetched */
  isLoading: boolean;
  /** Any error that occurred */
  error: string | null;
}

/**
 * Hook to fetch glossary terms for highlighting in source text
 */
export function useGlossaryHighlight(
  sourceText: string | undefined,
  glossaryIds: string[] | undefined,
  options: UseGlossaryHighlightOptions = {}
): UseGlossaryHighlightResult {
  const { enabled = true, debounceMs = 150 } = options;
  
  const [terms, setTerms] = useState<GlossaryEntry[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  
  // Track request to avoid race conditions
  const requestIdRef = useRef(0);
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    // Clear previous timer
    if (debounceTimerRef.current) {
      clearTimeout(debounceTimerRef.current);
    }

    // Skip if disabled or no data
    if (!enabled || !sourceText?.trim() || !glossaryIds?.length) {
      setTerms([]);
      setError(null);
      return;
    }

    // Debounce the request
    debounceTimerRef.current = setTimeout(async () => {
      const currentRequestId = ++requestIdRef.current;
      setIsLoading(true);
      setError(null);

      try {
        const result = await glossaryApi.findMatchingTerms(sourceText, glossaryIds);
        
        // Only update if this is the latest request
        if (currentRequestId === requestIdRef.current) {
          setTerms(result);
        }
      } catch (err) {
        if (currentRequestId === requestIdRef.current) {
          setError(err instanceof Error ? err.message : 'Failed to fetch glossary terms');
          setTerms([]);
        }
      } finally {
        if (currentRequestId === requestIdRef.current) {
          setIsLoading(false);
        }
      }
    }, debounceMs);

    return () => {
      if (debounceTimerRef.current) {
        clearTimeout(debounceTimerRef.current);
      }
    };
  }, [sourceText, glossaryIds, enabled, debounceMs]);

  return { terms, isLoading, error };
}

export default useGlossaryHighlight;
