/**
 * Auto-save Hook
 * 
 * Automatically saves the current segment at configured intervals.
 */

import { useEffect, useRef } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { useSettingsStore } from '../stores/settingsStore';

export function useAutoSave() {
  const { isDirty, saveSegment } = useEditorStore();
  const { settings } = useSettingsStore();
  const timerRef = useRef<NodeJS.Timeout | null>(null);

  useEffect(() => {
    if (!settings.auto_save) {
      return;
    }

    // Clear existing timer
    if (timerRef.current) {
      clearInterval(timerRef.current);
    }

    // Set up new timer
    timerRef.current = setInterval(() => {
      if (isDirty) {
        saveSegment();
      }
    }, settings.auto_save_interval * 1000);

    return () => {
      if (timerRef.current) {
        clearInterval(timerRef.current);
      }
    };
  }, [settings.auto_save, settings.auto_save_interval, isDirty, saveSegment]);

  // Also save on window blur
  useEffect(() => {
    const handleBlur = () => {
      if (isDirty && settings.auto_save) {
        saveSegment();
      }
    };

    window.addEventListener('blur', handleBlur);
    return () => window.removeEventListener('blur', handleBlur);
  }, [isDirty, settings.auto_save, saveSegment]);

  // Save on beforeunload
  useEffect(() => {
    const handleBeforeUnload = (e: BeforeUnloadEvent) => {
      if (isDirty) {
        e.preventDefault();
        e.returnValue = '';
        return '';
      }
    };

    window.addEventListener('beforeunload', handleBeforeUnload);
    return () => window.removeEventListener('beforeunload', handleBeforeUnload);
  }, [isDirty]);
}
