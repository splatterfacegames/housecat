/**
 * Source Panel Component
 * 
 * Displays the source text with context and tag visualization.
 * Includes copy source button and character/word count.
 */

import { useMemo, useRef, useCallback, useEffect } from 'react';
import type { Segment, SegmentWithContext } from '../../types';
import { TagRenderer } from './TagRenderer';
import { useEditorStore } from '../../stores/editorStore';

// MUI Icons
import ContentCopyOutlinedIcon from '@mui/icons-material/ContentCopyOutlined';

interface SourcePanelProps {
  segment: Segment;
  context: SegmentWithContext | null;
}

/** Count words in text (handles CJK characters) */
function countWords(text: string): number {
  if (!text) return 0;
  // Remove tags for counting
  const cleanText = text.replace(/<[^>]+>/g, ' ').trim();
  if (!cleanText) return 0;
  
  // Count CJK characters as individual words
  const cjkChars = cleanText.match(/[\u4e00-\u9fff\u3040-\u309f\u30a0-\u30ff]/g)?.length ?? 0;
  // Count Western words
  const westernWords = cleanText
    .replace(/[\u4e00-\u9fff\u3040-\u309f\u30a0-\u30ff]/g, ' ')
    .split(/\s+/)
    .filter(w => w.length > 0).length;
  
  return cjkChars + westernWords;
}

/** Count characters (excluding tags) */
function countChars(text: string): number {
  if (!text) return 0;
  return text.replace(/<[^>]+>/g, '').length;
}

export function SourcePanel({ segment, context }: SourcePanelProps) {
  const { copySourceToTarget } = useEditorStore();
  const sourceTextRef = useRef<HTMLDivElement>(null);
  
  const stats = useMemo(() => ({
    words: countWords(segment.source),
    chars: countChars(segment.source),
  }), [segment.source]);
  
  const handleCopySource = () => {
    copySourceToTarget();
  };

  // Select source text for partial copying (Ctrl+Shift+A)
  const selectSourceText = useCallback(() => {
    if (!sourceTextRef.current) return;
    
    const selection = window.getSelection();
    const range = document.createRange();
    range.selectNodeContents(sourceTextRef.current);
    selection?.removeAllRanges();
    selection?.addRange(range);
  }, []);

  // Listen for select source text shortcut
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      // Ctrl/Cmd + Shift + A: Select source text
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key === 'A') {
        e.preventDefault();
        selectSourceText();
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [selectSourceText]);

  return (
    <div className="h-full flex flex-col overflow-hidden">
      {/* Header */}
      <div className="px-4 py-2 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600 flex items-center justify-between">
        <div className="flex items-center gap-3">
          <span className="text-sm font-medium text-surface-700 dark:text-surface-300">
            Source
          </span>
          <span className="text-[10px] text-surface-500 dark:text-surface-500 font-mono">
            {stats.words}w / {stats.chars}c
          </span>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={handleCopySource}
            className="p-1.5 rounded-full text-surface-600 dark:text-surface-400 hover:text-primary dark:hover:text-primary-300 hover:bg-primary-100 dark:hover:bg-primary-800 transition-colors"
            title="Copy source to target (Ctrl+Shift+C)"
          >
            <ContentCopyOutlinedIcon sx={{ fontSize: 16 }} />
          </button>
          <span className="text-xs text-surface-500 dark:text-surface-500">
            #{segment.segment_number + 1}
          </span>
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-4">
        {/* Previous segment context */}
        {context?.previous && (
          <div className="mb-4 pb-4 border-b border-surface-300 dark:border-surface-600">
            <div className="text-xs text-surface-500 dark:text-surface-500 mb-1">
              Previous segment
            </div>
            <div className="text-sm text-surface-700 dark:text-surface-300 opacity-60">
              <TagRenderer text={context.previous.source} />
            </div>
          </div>
        )}

        {/* Current segment */}
        <div 
          ref={sourceTextRef}
          className="text-base text-surface-900 dark:text-surface-100 editor-font leading-relaxed select-text focus:outline-none focus:ring-2 focus:ring-primary/30 rounded"
          data-source-text
          tabIndex={0}
        >
          <TagRenderer text={segment.source} />
        </div>

        {/* Segment metadata */}
        {segment.metadata.resname && (
          <div className="mt-4 pt-4 border-t border-surface-300 dark:border-surface-600">
            <div className="text-xs text-surface-500 dark:text-surface-500">
              ID: {segment.metadata.resname}
            </div>
          </div>
        )}

        {/* Next segment context */}
        {context?.next && (
          <div className="mt-4 pt-4 border-t border-surface-300 dark:border-surface-600">
            <div className="text-xs text-surface-500 dark:text-surface-500 mb-1">
              Next segment
            </div>
            <div className="text-sm text-surface-700 dark:text-surface-300 opacity-60">
              <TagRenderer text={context.next.source} />
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
