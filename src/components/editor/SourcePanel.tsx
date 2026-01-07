/**
 * Source Panel Component
 * 
 * Displays the source text with context.
 */

import type { Segment, SegmentWithContext } from '../../types';

interface SourcePanelProps {
  segment: Segment;
  context: SegmentWithContext | null;
}

export function SourcePanel({ segment, context }: SourcePanelProps) {
  return (
    <div className="h-full flex flex-col overflow-hidden">
      {/* Header */}
      <div className="px-4 py-2 bg-[var(--bg-secondary)] border-b border-[var(--border-color)] flex items-center justify-between">
        <span className="text-sm font-medium text-[var(--text-secondary)]">
          Source
        </span>
        <span className="text-xs text-[var(--text-muted)]">
          Segment {segment.segment_number + 1}
        </span>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-4">
        {/* Previous segment context */}
        {context?.previous && (
          <div className="mb-4 pb-4 border-b border-[var(--border-color)]">
            <div className="text-xs text-[var(--text-muted)] mb-1">
              Previous segment
            </div>
            <div className="text-sm text-[var(--text-secondary)] opacity-60">
              {context.previous.source}
            </div>
          </div>
        )}

        {/* Current segment */}
        <div className="text-base text-[var(--text-primary)] editor-font leading-relaxed">
          {highlightTagsEnhanced(segment.source)}
        </div>

        {/* Segment metadata */}
        {segment.metadata.resname && (
          <div className="mt-4 pt-4 border-t border-[var(--border-color)]">
            <div className="text-xs text-[var(--text-muted)]">
              ID: {segment.metadata.resname}
            </div>
          </div>
        )}

        {/* Next segment context */}
        {context?.next && (
          <div className="mt-4 pt-4 border-t border-[var(--border-color)]">
            <div className="text-xs text-[var(--text-muted)] mb-1">
              Next segment
            </div>
            <div className="text-sm text-[var(--text-secondary)] opacity-60">
              {context.next.source}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

function highlightTagsEnhanced(text: string): React.ReactNode {
  // Enhanced tag highlighting with different colors for different tag types
  const tagRegex = /(<[^>]+>|\{[^}]+\}|\[[^\]]+\]|%[ds@]|\$\{[^}]+\})/g;
  const parts = text.split(tagRegex);

  return parts.map((part, index) => {
    if (part.match(/^<[^>]+>$/)) {
      // XML-like tags
      return (
        <span key={index} className="inline-tag bg-blue-500 bg-opacity-10 text-blue-400">
          {part}
        </span>
      );
    }
    if (part.match(/^\{[^}]+\}$/) || part.match(/^\$\{[^}]+\}$/)) {
      // Curly brace placeholders
      return (
        <span key={index} className="inline-tag bg-purple-500 bg-opacity-10 text-purple-400">
          {part}
        </span>
      );
    }
    if (part.match(/^\[[^\]]+\]$/)) {
      // Square bracket placeholders
      return (
        <span key={index} className="inline-tag bg-green-500 bg-opacity-10 text-green-400">
          {part}
        </span>
      );
    }
    if (part.match(/^%[ds@]$/)) {
      // Printf-style placeholders
      return (
        <span key={index} className="inline-tag bg-orange-500 bg-opacity-10 text-orange-400">
          {part}
        </span>
      );
    }
    return part;
  });
}
