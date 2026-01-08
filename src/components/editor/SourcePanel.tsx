/**
 * Source Panel Component
 * 
 * Displays the source text with context and tag visualization.
 */

import type { Segment, SegmentWithContext } from '../../types';
import { TagRenderer } from './TagRenderer';

interface SourcePanelProps {
  segment: Segment;
  context: SegmentWithContext | null;
}

export function SourcePanel({ segment, context }: SourcePanelProps) {
  return (
    <div className="h-full flex flex-col overflow-hidden">
      {/* Header */}
      <div className="px-4 py-2 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600 flex items-center justify-between">
        <span className="text-sm font-medium text-surface-700 dark:text-surface-300">
          Source
        </span>
        <span className="text-xs text-surface-500 dark:text-surface-500">
          Segment {segment.segment_number + 1}
        </span>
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
        <div className="text-base text-surface-900 dark:text-surface-100 editor-font leading-relaxed">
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
