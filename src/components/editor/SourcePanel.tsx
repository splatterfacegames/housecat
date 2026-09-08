/**
 * Source Panel Component
 *
 * Displays the source text with context and tag visualization.
 * Includes copy source button and character/word count.
 */

import { useMemo, useRef, useCallback, useEffect } from 'react';
import type { Segment } from '../../types';
import { TagRenderer } from './TagRenderer';
import { useEditorStore } from '../../stores/editorStore';
import { Copy as ContentCopyOutlinedIcon } from 'lucide-react';

// MUI Icons

interface SourcePanelProps {
  segment: Segment;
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

export function SourcePanel({ segment }: SourcePanelProps) {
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
    <div
      style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        minHeight: 0,
        minWidth: 0,
        overflow: 'hidden',
      }}
    >
      {/* Header */}
      <div
        style={{
          flexShrink: 0,
          padding: '6px 12px',
          backgroundColor: 'var(--hc-bg-subtle)',
          borderBottom: '1px solid var(--hc-border)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
          <span
            style={{
              fontSize: '14px',
              fontWeight: 500,
              color: 'var(--hc-text)',
            }}
          >
            Source
          </span>
          <span
            style={{
              fontSize: '10px',
              color: 'var(--hc-text-subtle)',
              fontFamily: 'monospace',
            }}
          >
            {stats.words}w / {stats.chars}c
          </span>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <button
            onClick={handleCopySource}
            aria-label="Copy source to target"
            style={{
              width: '32px',
              height: '32px',
              padding: '8px',
              borderRadius: '9999px',
              border: 'none',
              backgroundColor: 'transparent',
              color: 'var(--hc-text-subtle)',
              cursor: 'pointer',
              transition: 'all 0.15s',
            }}
            title="Copy source to target (Ctrl+Shift+C)"
          >
            <ContentCopyOutlinedIcon size={16} />
          </button>
          <span
            style={{
              fontSize: '11px',
              color: 'var(--hc-text-subtle)',
              fontFamily: 'monospace',
              maxWidth: '120px',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
            title={segment.metadata?.original_id || segment.metadata?.resname || String(segment.segment_number + 1)}
          >
            {segment.metadata?.original_id || segment.metadata?.resname || (Number.isFinite(segment.segment_number) ? `#${segment.segment_number + 1}` : '')}
          </span>
        </div>
      </div>

      {/* Content */}
      <div
        style={{
          flex: 1,
          minHeight: 0,
          overflowY: 'auto',
          padding: '8px 12px',
        }}
      >
        {/* Current segment */}
        <div
          ref={sourceTextRef}
          style={{
            fontSize: '16px',
            color: 'var(--hc-text)',
            lineHeight: 1.625,
            userSelect: 'text',
            outline: 'none',
            borderRadius: '4px',
          }}
          data-source-text
          tabIndex={0}
        >
          <TagRenderer text={segment.source} />
        </div>

        {/* Segment metadata */}
        {segment.metadata.resname && (
          <div
            style={{
              marginTop: '16px',
              paddingTop: '16px',
              borderTop: '1px solid var(--hc-border)',
            }}
          >
            <div
              style={{
                fontSize: '12px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              ID: {segment.metadata.resname}
            </div>
          </div>
        )}

      </div>
    </div>
  );
}
