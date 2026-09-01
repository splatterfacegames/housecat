/**
 * QA Check Hook
 * 
 * Automatically runs QA checks when the current segment changes.
 */

import { useState, useEffect, useRef, useCallback } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { qaApi } from '../lib/api';
import type { QaResult } from '../types';

interface UseQaCheckOptions {
  debounceMs?: number;
  enabled?: boolean;
}

export function useQaCheck(options: UseQaCheckOptions = {}) {
  const { debounceMs = 500, enabled = true } = options;
  
  const { currentSegment, editingTarget } = useEditorStore();
  
  const [qaResult, setQaResult] = useState<QaResult | null>(null);
  const [isChecking, setIsChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  
  const debounceTimerRef = useRef<NodeJS.Timeout | null>(null);
  const lastCheckedRef = useRef<string>('');

  const runCheck = useCallback(async () => {
    if (!currentSegment) {
      setQaResult(null);
      return;
    }

    // Create a key for what we're checking
    const checkKey = `${currentSegment.id}:${editingTarget}`;
    
    // Skip if we just checked this
    if (checkKey === lastCheckedRef.current) {
      return;
    }
    lastCheckedRef.current = checkKey;

    setIsChecking(true);
    setError(null);

    try {
      const result = await qaApi.runCheck(currentSegment.id, undefined, {
        notification: 'silent',
        operation: 'qa-auto-check',
        context: { segmentId: currentSegment.id },
      });
      setQaResult(result);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'QA check failed');
      setQaResult(null);
    } finally {
      setIsChecking(false);
    }
  }, [currentSegment, editingTarget]);

  useEffect(() => {
    if (!enabled || !currentSegment) {
      setQaResult(null);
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
    };
  }, [enabled, currentSegment?.id, editingTarget, debounceMs, runCheck]);

  return {
    qaResult,
    isChecking,
    error,
    runCheck,
  };
}
