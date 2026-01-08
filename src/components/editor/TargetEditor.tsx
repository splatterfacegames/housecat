/**
 * Target Editor Component
 * 
 * Editable text area for translation with keyboard shortcuts.
 * Supports inline tag insertion via F8 key.
 */

import { useRef, useEffect, useCallback, useMemo } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useTmStore } from '../../stores/tmStore';
import { getNextTagToInsert, getMissingTags, getTagStats } from '../../lib/tagUtils';
import type { Segment } from '../../types';
import {
  CheckIcon,
  DocumentDuplicateIcon,
  ArrowDownIcon,
  ArrowUpIcon,
  LockClosedIcon,
  LockOpenIcon,
} from '@heroicons/react/24/outline';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import LocalOfferOutlinedIcon from '@mui/icons-material/LocalOfferOutlined';

interface TargetEditorProps {
  segment: Segment;
}

export function TargetEditor({ segment }: TargetEditorProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const lastPushedValueRef = useRef<string | null>(null);
  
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
    pushHistory,
    lockSegment,
  } = useEditorStore();
  
  const { currentMatches } = useTmStore();

  // Reset last pushed value when segment changes
  useEffect(() => {
    lastPushedValueRef.current = null;
  }, [segment.id]);

  // Push history only when the value differs from last pushed value
  const maybePushHistory = useCallback((currentValue: string, actionType: string) => {
    if (lastPushedValueRef.current !== currentValue) {
      pushHistory(currentValue, actionType);
      lastPushedValueRef.current = currentValue;
    }
  }, [pushHistory]);

  // Calculate tag statistics
  const tagStats = useMemo(() => 
    getTagStats(segment.source, editingTarget),
    [segment.source, editingTarget]
  );

  // Get missing tags for F8 insertion
  const missingTags = useMemo(() => 
    getMissingTags(segment.source, editingTarget),
    [segment.source, editingTarget]
  );

  // Focus textarea when segment changes
  useEffect(() => {
    textareaRef.current?.focus();
  }, [segment.id]);

  // Insert next missing tag at cursor position
  const insertNextTag = useCallback(() => {
    const nextTag = getNextTagToInsert(segment.source, editingTarget);
    if (!nextTag || !textareaRef.current) return;
    
    // Push history before inserting tag
    maybePushHistory(editingTarget, 'insert_tag');
    
    const textarea = textareaRef.current;
    const cursorPos = textarea.selectionStart;
    const newValue = editingTarget.slice(0, cursorPos) + nextTag.content + editingTarget.slice(cursorPos);
    
    setEditingTarget(newValue);
    
    // Move cursor after inserted tag
    setTimeout(() => {
      const newPos = cursorPos + nextTag.content.length;
      textarea.setSelectionRange(newPos, newPos);
      textarea.focus();
    }, 0);
  }, [segment.source, editingTarget, setEditingTarget, maybePushHistory]);

  // Insert all missing tags at cursor
  const insertAllMissingTags = useCallback(() => {
    if (missingTags.length === 0 || !textareaRef.current) return;
    
    // Push history before inserting tags
    maybePushHistory(editingTarget, 'insert_all_tags');
    
    const textarea = textareaRef.current;
    const cursorPos = textarea.selectionStart;
    const allTags = missingTags.map(t => t.content).join('');
    const newValue = editingTarget.slice(0, cursorPos) + allTags + editingTarget.slice(cursorPos);
    
    setEditingTarget(newValue);
    
    setTimeout(() => {
      const newPos = cursorPos + allTags.length;
      textarea.setSelectionRange(newPos, newPos);
      textarea.focus();
    }, 0);
  }, [missingTags, editingTarget, setEditingTarget, maybePushHistory]);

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

    // F8: Insert next missing tag
    if (e.key === 'F8') {
      e.preventDefault();
      if (e.shiftKey) {
        insertAllMissingTags();
      } else {
        insertNextTag();
      }
      return;
    }

    // Ctrl/Cmd + T: Insert next missing tag (alternative)
    if ((e.ctrlKey || e.metaKey) && e.key === 't') {
      e.preventDefault();
      insertNextTag();
      return;
    }

    // Ctrl/Cmd + L: Toggle segment lock
    if ((e.ctrlKey || e.metaKey) && e.key === 'l') {
      e.preventDefault();
      lockSegment(!segment.locked);
      return;
    }
  }, [confirmSegment, copySourceToTarget, nextSegment, previousSegment, nextUntranslated, insertMatch, currentMatches, insertNextTag, insertAllMissingTags, lockSegment, segment.locked]);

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
          {/* Lock indicator with toggle */}
          <button
            onClick={() => lockSegment(!segment.locked)}
            className={`flex items-center gap-1 px-1.5 py-0.5 rounded text-xs transition-colors ${
              segment.locked 
                ? 'bg-amber-100 text-amber-700 hover:bg-amber-200' 
                : 'text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-secondary)]'
            }`}
            title={segment.locked ? 'Click to unlock (Ctrl+L)' : 'Click to lock (Ctrl+L)'}
          >
            {segment.locked ? (
              <>
                <LockClosedIcon className="w-3.5 h-3.5" />
                <span>Locked</span>
              </>
            ) : (
              <LockOpenIcon className="w-3.5 h-3.5" />
            )}
          </button>
        </div>
        <div className="flex items-center gap-4">
          {/* Tag status indicator */}
          {tagStats.sourceCount > 0 && (
            <div className={`flex items-center gap-1 text-xs ${
              tagStats.missingCount > 0 
                ? 'text-amber-600' 
                : tagStats.isValid 
                  ? 'text-green-600' 
                  : 'text-red-600'
            }`}>
              {tagStats.missingCount > 0 ? (
                <>
                  <WarningAmberOutlinedIcon sx={{ fontSize: 14 }} />
                  <span>{tagStats.missingCount} missing</span>
                </>
              ) : (
                <>
                  <LocalOfferOutlinedIcon sx={{ fontSize: 14 }} />
                  <span>{tagStats.targetCount}/{tagStats.sourceCount} tags</span>
                </>
              )}
            </div>
          )}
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
          onFocus={() => {
            // Capture state when user starts typing
            maybePushHistory(editingTarget, 'typing');
          }}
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

          {/* Insert next tag */}
          {missingTags.length > 0 && (
            <button
              onClick={insertNextTag}
              disabled={segment.locked}
              className="flex items-center gap-1 px-2 py-1 text-xs text-amber-600 hover:text-amber-700 hover:bg-amber-50 rounded disabled:opacity-50"
              title="Insert next missing tag (F8)"
            >
              <LocalOfferOutlinedIcon sx={{ fontSize: 16 }} />
              Insert tag ({missingTags.length})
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
