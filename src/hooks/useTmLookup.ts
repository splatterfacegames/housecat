/**
 * TM Lookup Hook
 * 
 * Automatically finds TM matches when the current segment changes.
 */

import { useEffect, useRef } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { useTmStore } from '../stores/tmStore';

interface UseTmLookupOptions {
  debounceMs?: number;
  enabled?: boolean;
}

export function useTmLookup(options: UseTmLookupOptions = {}) {
  const { debounceMs = 200, enabled = true } = options;
  
  const { currentSegment, segmentContext } = useEditorStore();
  const { currentProject } = useProjectStore();
  const { findMatches, clearMatches, isSearching } = useTmStore();
  
  const debounceTimerRef = useRef<NodeJS.Timeout | null>(null);
  const lastSegmentIdRef = useRef<string | null>(null);

  useEffect(() => {
    if (!enabled || !currentSegment || !currentProject) {
      clearMatches();
      return;
    }

    // Skip if same segment
    if (currentSegment.id === lastSegmentIdRef.current) {
      return;
    }
    lastSegmentIdRef.current = currentSegment.id;

    // Clear existing timer
    if (debounceTimerRef.current) {
      clearTimeout(debounceTimerRef.current);
    }

    // Debounce the lookup
    debounceTimerRef.current = setTimeout(() => {
      const tmIds = currentProject.settings.tm_ids || [];
      
      if (tmIds.length === 0) {
        clearMatches();
        return;
      }

      findMatches(
        currentSegment.source,
        currentProject.source_lang,
        currentProject.target_lang,
        tmIds,
        currentProject.id,
        segmentContext?.previous?.source,
        segmentContext?.next?.source,
        // Lets the engine demote a match that is the right words in the wrong
        // voice. Harmless for segments with no speaker.
        currentSegment.id
      );
    }, debounceMs);

    return () => {
      if (debounceTimerRef.current) {
        clearTimeout(debounceTimerRef.current);
      }
    };
  }, [
    enabled,
    currentSegment,
    currentSegment?.id,
    currentSegment?.source,
    currentProject?.id,
    currentProject,
    currentProject?.settings.tm_ids,
    segmentContext?.previous?.source,
    segmentContext?.next?.source,
    findMatches,
    clearMatches,
    debounceMs,
  ]);

  return { isSearching };
}
