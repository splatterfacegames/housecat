/**
 * Segment Row Component
 * 
 * A single row in the segment grid showing source and target.
 */

import type { Segment } from '../../types';
import {
  CheckCircleIcon,
  LockClosedIcon,
} from '@heroicons/react/24/solid';

interface SegmentRowProps {
  segment: Segment;
  index: number;
  isSelected: boolean;
  onSelect: () => void;
}

export function SegmentRow({ segment, isSelected, onSelect }: SegmentRowProps) {
  return (
    <div
      onClick={onSelect}
      className={`flex cursor-pointer transition-colors ${
        isSelected
          ? 'bg-[var(--accent-primary)] bg-opacity-10'
          : 'hover:bg-[var(--bg-hover)]'
      }`}
    >
      {/* Segment number and status */}
      <div className="w-16 flex-shrink-0 p-2 flex flex-col items-center justify-start border-r border-[var(--border-color)]">
        <span className="text-xs text-[var(--text-muted)]">
          {segment.segment_number + 1}
        </span>
        <div className="mt-1">
          {segment.locked ? (
            <LockClosedIcon className="w-4 h-4 text-[var(--status-locked)]" />
          ) : (
            <StatusIndicator status={segment.status} />
          )}
        </div>
        {segment.match_info && (
          <MatchBadge 
            type={segment.match_info.match_type} 
            percentage={segment.match_info.match_percentage} 
          />
        )}
      </div>

      {/* Source */}
      <div className="flex-1 p-2 border-r border-[var(--border-color)]">
        <div className="text-sm text-[var(--text-primary)] break-words">
          {highlightTags(segment.source)}
        </div>
      </div>

      {/* Target */}
      <div className="flex-1 p-2">
        {segment.target ? (
          <div className="text-sm text-[var(--text-primary)] break-words">
            {highlightTags(segment.target)}
          </div>
        ) : (
          <div className="text-sm text-[var(--text-muted)] italic">
            No translation
          </div>
        )}
      </div>
    </div>
  );
}

function StatusIndicator({ status }: { status: string }) {
  const getIcon = () => {
    switch (status) {
      case 'approved':
      case 'reviewed':
        return <CheckCircleIcon className={`w-4 h-4 ${getStatusColor(status)}`} />;
      case 'initial':
        return <div className="w-3 h-3 rounded-full border-2 border-[var(--text-muted)]" />;
      case 'draft':
        return <div className="w-3 h-3 rounded-full bg-[var(--status-draft)]" />;
      case 'translated':
        return <div className="w-3 h-3 rounded-full bg-[var(--status-translated)]" />;
      default:
        return <div className="w-3 h-3 rounded-full bg-[var(--text-muted)]" />;
    }
  };

  return getIcon();
}

function MatchBadge({ type, percentage }: { type: string; percentage: number }) {
  const getColor = () => {
    if (percentage >= 100) return 'match-100';
    if (type === 'context_101') return 'match-101';
    if (type === 'context_102') return 'match-102';
    if (percentage >= 90) return 'match-fuzzy-high';
    if (percentage >= 80) return 'match-fuzzy-mid';
    if (type === 'mt') return 'match-mt';
    return 'match-fuzzy-low';
  };

  return (
    <span className={`mt-1 px-1 text-[10px] text-white rounded ${getColor()}`}>
      {percentage}%
    </span>
  );
}

function getStatusColor(status: string): string {
  switch (status) {
    case 'initial': return 'text-[var(--status-initial)]';
    case 'draft': return 'text-[var(--status-draft)]';
    case 'translated': return 'text-[var(--status-translated)]';
    case 'reviewed': return 'text-[var(--status-reviewed)]';
    case 'approved': return 'text-[var(--status-approved)]';
    case 'locked': return 'text-[var(--status-locked)]';
    default: return 'text-[var(--text-secondary)]';
  }
}

function highlightTags(text: string): React.ReactNode {
  // Simple tag highlighting - matches common XML-like tags
  const tagRegex = /(<[^>]+>|\{[^}]+\}|\[[^\]]+\])/g;
  const parts = text.split(tagRegex);

  return parts.map((part, index) => {
    if (tagRegex.test(part)) {
      return (
        <span key={index} className="inline-tag">
          {part}
        </span>
      );
    }
    return part;
  });
}
