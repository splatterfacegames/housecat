/**
 * Target Editor Component
 * 
 * Editable text area for translation with keyboard shortcuts.
 */

import { useRef, useEffect, useCallback } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useTmStore } from '../../stores/tmStore';
import type { Segment } from '../../types';
import {
  CheckIcon,
  DocumentDuplicateIcon,
  ArrowDownIcon,
  ArrowUpIcon,
} from '@heroicons/react/24/outline';

interface TargetEditorProps {
  segment: Segment;
}

export function TargetEditor({ segment }: TargetEditorProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  
  const {
    editingTarget,
    setEditingTarget,
    isDirty,
    confirmSegment,
    copySourceToTarget,
    insertMatch,
    nextSegment,
    previousSegment,
    nextUntranslated,
  } = useEditorStore();
  
  const { currentMatches } = useTmStore();

  // Focus textarea when segment changes
  useEffect(() => {
    textareaRef.current?.focus();
  }, [segment.id]);

  // Keyboard shortcuts
  const handleKeyDown = useCallback((e: React.KeyboardEvent) => {
    // Ctrl/Cmd + Enter: Confirm segment
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
      e.preventDefault();
      confirmSegment();
      return;
    }

    // Ctrl/Cmd + Shift + C: Copy source
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key === 'C') {
      e.preventDefault();
      copySourceToTarget();
      return;
    }

    // Ctrl/Cmd + Down: Next segment
    if ((e.ctrlKey || e.metaKey) && e.key === 'ArrowDown') {
      e.preventDefault();
      nextSegment();
      return;
    }

    // Ctrl/Cmd + Up: Previous segment
    if ((e.ctrlKey || e.metaKey) && e.key === 'ArrowUp') {
      e.preventDefault();
      previousSegment();
      return;
    }

    // Ctrl/Cmd + Shift + Down: Next untranslated
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key === 'ArrowDown') {
      e.preventDefault();
      nextUntranslated();
      return;
    }

    // Ctrl/Cmd + 1-9: Insert TM match
    if ((e.ctrlKey || e.metaKey) && e.key >= '1' && e.key <= '9') {
      e.preventDefault();
      const matchIndex = parseInt(e.key) - 1;
      if (currentMatches[matchIndex]) {
        insertMatch(currentMatches[matchIndex].tu.target);
      }
      return;
    }
  }, [confirmSegment, copySourceToTarget, nextSegment, previousSegment, nextUntranslated, insertMatch, currentMatches]);

  // Word/character count
  const wordCount = editingTarget.trim().split(/\s+/).filter(Boolean).length;
  const charCount = editingTarget.length;

  return (
    <div className="h-full flex flex-col overflow-hidden">
      {/* Header */}
      <div className="px-4 py-2 bg-[var(--bg-secondary)] border-b border-[var(--border-color)] flex items-center justify-between">
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium text-[var(--text-secondary)]">
            Target
          </span>
          {isDirty && (
            <span className="text-xs text-[var(--accent-warning)]">
              (unsaved)
            </span>
          )}
        </div>
        <div className="flex items-center gap-4">
          <span className="text-xs text-[var(--text-muted)]">
            {wordCount} words · {charCount} chars
          </span>
          <StatusBadge status={segment.status} />
        </div>
      </div>

      {/* Editor */}
      <div className="flex-1 p-4">
        <textarea
          ref={textareaRef}
          value={editingTarget}
          onChange={(e) => setEditingTarget(e.target.value)}
          onKeyDown={handleKeyDown}
          disabled={segment.locked}
          placeholder="Enter translation..."
          className="w-full h-full resize-none bg-transparent text-base text-[var(--text-primary)] editor-font leading-relaxed focus:outline-none placeholder:text-[var(--text-muted)] disabled:opacity-50"
          spellCheck="true"
        />
      </div>

      {/* Toolbar */}
      <div className="px-4 py-2 bg-[var(--bg-secondary)] border-t border-[var(--border-color)] flex items-center justify-between">
        <div className="flex items-center gap-2">
          {/* Copy source */}
          <button
            onClick={copySourceToTarget}
            disabled={segment.locked}
            className="flex items-center gap-1 px-2 py-1 text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] rounded disabled:opacity-50"
            title="Copy source (Ctrl+Shift+C)"
          >
            <DocumentDuplicateIcon className="w-4 h-4" />
            Copy source
          </button>

          {/* Insert best match */}
          {currentMatches.length > 0 && currentMatches[0] && (
            <button
              onClick={() => insertMatch(currentMatches[0]!.tu.target)}
              disabled={segment.locked}
              className="flex items-center gap-1 px-2 py-1 text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] rounded disabled:opacity-50"
              title="Insert best match (Ctrl+1)"
            >
              <ArrowDownIcon className="w-4 h-4" />
              Insert match ({currentMatches[0]!.match_percentage}%)
            </button>
          )}
        </div>

        <div className="flex items-center gap-2">
          {/* Navigation */}
          <button
            onClick={previousSegment}
            className="p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] rounded"
            title="Previous segment (Ctrl+Up)"
          >
            <ArrowUpIcon className="w-4 h-4" />
          </button>
          <button
            onClick={nextSegment}
            className="p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] rounded"
            title="Next segment (Ctrl+Down)"
          >
            <ArrowDownIcon className="w-4 h-4" />
          </button>

          {/* Confirm */}
          <button
            onClick={confirmSegment}
            disabled={segment.locked || !editingTarget.trim()}
            className="flex items-center gap-1 px-3 py-1.5 text-sm bg-[var(--accent-primary)] text-white rounded hover:opacity-90 disabled:opacity-50"
            title="Confirm and next (Ctrl+Enter)"
          >
            <CheckIcon className="w-4 h-4" />
            Confirm
          </button>
        </div>
      </div>
    </div>
  );
}

function StatusBadge({ status }: { status: string }) {
  const getColor = () => {
    switch (status) {
      case 'initial': return 'bg-[var(--status-initial)]';
      case 'draft': return 'bg-[var(--status-draft)]';
      case 'translated': return 'bg-[var(--status-translated)]';
      case 'reviewed': return 'bg-[var(--status-reviewed)]';
      case 'approved': return 'bg-[var(--status-approved)]';
      case 'locked': return 'bg-[var(--status-locked)]';
      default: return 'bg-[var(--text-secondary)]';
    }
  };

  return (
    <span className={`px-2 py-0.5 text-xs text-white rounded capitalize ${getColor()}`}>
      {status}
    </span>
  );
}
