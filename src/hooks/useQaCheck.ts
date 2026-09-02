/**
 * QA Check Hook
 * 
 * Automatically runs QA checks when the current segment changes.
 */

import { useState, useEffect, useRef, useCallback } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { qaApi } from '../lib/api';
import type { QaResult } from '../types';

interface UseQaCheckOptions {
  debounceMs?: number;
  enabled?: boolean;
}

export function useQaCheck(options: UseQaCheckOptions = {}) {
  const { debounceMs = 500, enabled = true } = options;
  
  const { currentSegment, editingTarget, selectionGeneration, selectionToken } = useEditorStore();
  
  const [qaResult, setQaResult] = useState<QaResult | null>(null);
  const [qaResultOwnerToken, setQaResultOwnerToken] = useState<string | null>(null);
  const [isChecking, setIsChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  
  const debounceTimerRef = useRef<NodeJS.Timeout | null>(null);
  const lastCheckedRef = useRef<string>('');
  const requestRef = useRef(0);

  const runCheck = useCallback(async () => {
    const requestId = ++requestRef.current;
    if (!currentSegment) {
      setQaResult(null);
      return;
    }

    // Create a key for what we're checking
    const owner = { ...currentSegment, generation: useEditorStore.getState().selectionGeneration, token: useEditorStore.getState().selectionToken };
    const checkKey = `${owner.project_id}\u0000${owner.file_id}\u0000${owner.id}:${owner.generation}:${owner.token}:${editingTarget}`;
    
    // Skip if we just checked this
    if (checkKey === lastCheckedRef.current) {
      return;
    }
    lastCheckedRef.current = checkKey;

    setIsChecking(true);
    setError(null);

    try {
      const result = await qaApi.runCheck(owner.id, undefined, {
        notification: 'silent',
        operation: 'qa-auto-check',
        context: { segmentId: currentSegment.id },
      });
      const latest = useEditorStore.getState();
      const activeProject = useProjectStore.getState().currentProject;
      const activeFile = useProjectStore.getState().currentFile;
      if (requestId === requestRef.current && activeProject?.id === owner.project_id && (!activeFile || (activeFile.project_id === owner.project_id && activeFile.id === owner.file_id)) && latest.selectionGeneration === owner.generation && latest.selectionToken === owner.token && latest.currentSegment?.project_id === owner.project_id && latest.currentSegment.file_id === owner.file_id && latest.currentSegment.id === owner.id && latest.currentSegment.target === owner.target) {
        setQaResult(result);
        setQaResultOwnerToken(owner.token);
      }
    } catch (err) {
      if (requestId === requestRef.current) {
        setError(err instanceof Error ? err.message : 'QA check failed');
        setQaResult(null);
      }
    } finally {
      if (requestId === requestRef.current) setIsChecking(false);
    }
  }, [currentSegment, editingTarget]);

  useEffect(() => {
    requestRef.current += 1;
    setQaResult(null);
    setQaResultOwnerToken(null);
    setError(null);
    if (!enabled || !currentSegment) {
      return;
    }

    // Clear existing timer
    if (debounceTimerRef.current) {
      clearTimeout(debounceTimerRef.current);
    }

    // Debounce the check
    debounceTimerRef.current = setTimeout(runCheck, debounceMs);

    return () => {
      if (debounceTimerRef.current) {
        clearTimeout(debounceTimerRef.current);
      }
      requestRef.current += 1;
    };
  }, [enabled, currentSegment, currentSegment?.id, currentSegment?.project_id, currentSegment?.file_id, editingTarget, selectionGeneration, selectionToken, debounceMs, runCheck]);

  return {
    qaResult: qaResultOwnerToken === selectionToken ? qaResult : null,
    isChecking,
    error,
    runCheck,
  };
}
