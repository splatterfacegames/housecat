/**
 * Glossary Context
 * 
 * Provides glossary terms to the editor components for highlighting.
 * This avoids prop drilling and allows efficient term fetching.
 */

import { createContext, useContext, type ReactNode } from 'react';
import { useGlossaryHighlight } from '../hooks/useGlossaryHighlight';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import type { GlossaryEntry, GlossaryTermHit } from '../types';

interface GlossaryContextValue {
  /** Current matching glossary terms */
  terms: GlossaryEntry[];
  /** Recognized occurrences, in UTF-16 offsets */
  hits: GlossaryTermHit[];
  /** Whether terms are being fetched */
  isLoading: boolean;
  /** Any error that occurred */
  error: string | null;
}

const GlossaryContext = createContext<GlossaryContextValue>({
  terms: [],
  hits: [],
  isLoading: false,
  error: null,
});

interface GlossaryProviderProps {
  children: ReactNode;
}

/**
 * Provider component that fetches glossary terms for the current segment
 */
export function GlossaryProvider({ children }: GlossaryProviderProps) {
  const { currentSegment } = useEditorStore();
  const { currentProject } = useProjectStore();
  
  const { terms, hits, isLoading, error } = useGlossaryHighlight(
    currentSegment?.source,
    currentProject?.settings?.glossary_ids,
    { enabled: true }
  );

  return (
    <GlossaryContext.Provider value={{ terms, hits, isLoading, error }}>
      {children}
    </GlossaryContext.Provider>
  );
}

/**
 * Hook to access glossary terms from context
 */
export function useGlossaryContext(): GlossaryContextValue {
  return useContext(GlossaryContext);
}

export default GlossaryContext;
