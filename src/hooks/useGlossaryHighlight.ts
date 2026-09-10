/**
 * useGlossaryHighlight Hook
 *
 * Carries one backend recognition result for the current segment: the entries
 * it activated and the occurrences it found, with UTF-16 offsets already
 * converted at the IPC boundary. Nothing downstream matches text.
 */

import { useState, useLayoutEffect, useRef } from 'react';
import { glossaryApi } from '../lib/api';
import { useProjectStore } from '../stores/projectStore';
import type { GlossaryEntry, GlossaryTermHit } from '../types';

interface UseGlossaryHighlightOptions {
  /** Enable/disable fetching */
  enabled?: boolean;
  /** Debounce delay in ms */
  debounceMs?: number;
}

interface UseGlossaryHighlightResult {
  /** Entries the source text activated */
  terms: GlossaryEntry[];
  /** Recognized occurrences, in UTF-16 offsets */
  hits: GlossaryTermHit[];
  /** Whether terms are being fetched */
  isLoading: boolean;
  /** Any error that occurred */
  error: string | null;
}

/**
 * Hook to fetch recognized glossary terms for the current source text.
 *
 * `glossaryIds` is the project's selection. It is not passed to the backend —
 * recognition is project-scoped, so the project's own settings decide the
 * snapshot, exactly as QA sees it — but a change to it must still refetch, and
 * an empty selection still means there is nothing to look up.
 */
export function useGlossaryHighlight(
  sourceText: string | undefined,
  glossaryIds: string[] | undefined,
  options: UseGlossaryHighlightOptions = {}
): UseGlossaryHighlightResult {
  const { enabled = true, debounceMs = 150 } = options;
  const projectId = useProjectStore(state => state.currentProject?.id);

  const [terms, setTerms] = useState<GlossaryEntry[]>([]);
  const [hits, setHits] = useState<GlossaryTermHit[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Track request to avoid race conditions
  const requestIdRef = useRef(0);
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useLayoutEffect(() => {
    // Invalidate the previous owner before debounce/API work starts. This
    // closes the render-to-effect gap where old terms could remain visible.
    const currentRequestId = ++requestIdRef.current;
    // Clear previous timer
    if (debounceTimerRef.current) {
      clearTimeout(debounceTimerRef.current);
    }

    // Skip if disabled or no data
    if (!enabled || !projectId || !sourceText?.trim() || !glossaryIds?.length) {
      setTerms([]);
      setHits([]);
      setError(null);
      setIsLoading(false);
      return;
    }

    setTerms([]);
    setHits([]);
    setError(null);

    // Debounce the request
    debounceTimerRef.current = setTimeout(async () => {
      if (currentRequestId !== requestIdRef.current) return;
      setIsLoading(true);
      setError(null);

      try {
        const result = await glossaryApi.recognizeTerms(projectId, sourceText);

        // Only update if this is the latest request
        if (currentRequestId === requestIdRef.current) {
          setTerms(result.entries);
          setHits(result.sourceHits);
        }
      } catch (err) {
        if (currentRequestId === requestIdRef.current) {
          setError(err instanceof Error ? err.message : 'Failed to fetch glossary terms');
          setTerms([]);
          setHits([]);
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
  }, [projectId, sourceText, glossaryIds, enabled, debounceMs]);

  return { terms, hits, isLoading, error };
}

export default useGlossaryHighlight;
