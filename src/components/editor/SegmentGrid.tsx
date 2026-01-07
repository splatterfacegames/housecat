/**
 * Segment Grid Component
 * 
 * Displays all segments in a virtualized list.
 */

import { useEditorStore } from '../../stores/editorStore';
import { SegmentRow } from './SegmentRow';

export function SegmentGrid() {
  const { 
    filteredSegments, 
    currentSegmentIndex,
    selectSegment,
    filterStatus,
    setFilterStatus,
    searchQuery,
    setSearchQuery,
  } = useEditorStore();

  const statuses = [
    { value: 'all', label: 'All' },
    { value: 'initial', label: 'Initial' },
    { value: 'draft', label: 'Draft' },
    { value: 'translated', label: 'Translated' },
    { value: 'reviewed', label: 'Reviewed' },
    { value: 'approved', label: 'Approved' },
  ] as const;

  return (
    <div className="h-full flex flex-col">
      {/* Toolbar */}
      <div className="flex items-center gap-4 p-2 border-b border-[var(--border-color)] bg-[var(--bg-secondary)]">
        {/* Filter by status */}
        <div className="flex items-center gap-1">
          {statuses.map((status) => (
            <button
              key={status.value}
              onClick={() => setFilterStatus(status.value)}
              className={`px-2 py-1 text-xs rounded transition-colors ${
                filterStatus === status.value
                  ? 'bg-[var(--accent-primary)] text-white'
                  : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
              }`}
            >
              {status.label}
            </button>
          ))}
        </div>

        {/* Search */}
        <div className="flex-1 max-w-xs">
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search segments..."
            className="w-full px-3 py-1 text-sm bg-[var(--bg-tertiary)] border border-[var(--border-color)] rounded focus:outline-none focus:border-[var(--accent-primary)]"
          />
        </div>

        {/* Segment count */}
        <div className="text-xs text-[var(--text-muted)]">
          {filteredSegments.length} segments
        </div>
      </div>

      {/* Segment list */}
      <div className="flex-1 overflow-y-auto">
        {filteredSegments.length === 0 ? (
          <div className="flex items-center justify-center h-32 text-[var(--text-muted)]">
            No segments match the filter
          </div>
        ) : (
          <div className="divide-y divide-[var(--border-color)]">
            {filteredSegments.map((segment, index) => (
              <SegmentRow
                key={segment.id}
                segment={segment}
                index={index}
                isSelected={index === currentSegmentIndex}
                onSelect={() => selectSegment(index)}
              />
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
