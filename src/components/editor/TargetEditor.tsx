/**
 * Target Editor Component
 * 
 * Editable text area for translation with keyboard shortcuts.
 * Supports inline tag insertion via F8 key.
 */

import { useRef, useEffect, useCallback, useMemo, useState } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useTmStore } from '../../stores/tmStore';
import { getNextTagToInsert, getMissingTags, getTagStats } from '../../lib/tagUtils';
import { AutoComplete, useAutoComplete } from './AutoComplete';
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
  const [cursorPosition, setCursorPosition] = useState(0);
  const autoComplete = useAutoComplete();
  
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

  // Insert source text at cursor position (Ctrl+Shift+I)
  const insertSourceAtCursor = useCallback(() => {
    if (!textareaRef.current) return;
    
    // Push history before inserting source
    maybePushHistory(editingTarget, 'insert_source');
    
    const textarea = textareaRef.current;
    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    const textToInsert = segment.source;
    const newValue = editingTarget.slice(0, start) + textToInsert + editingTarget.slice(end);
    
    setEditingTarget(newValue);
    
    setTimeout(() => {
      const newPos = start + textToInsert.length;
      textarea.setSelectionRange(newPos, newPos);
      textarea.focus();
    }, 0);
  }, [segment.source, editingTarget, setEditingTarget, maybePushHistory]);

  // Insert TM match at cursor position (Ctrl+I)
  const insertMatchAtCursor = useCallback((matchTarget: string) => {
    if (!textareaRef.current) return;
    
    // Push history before inserting match
    maybePushHistory(editingTarget, 'insert_match');
    
    const textarea = textareaRef.current;
    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    const newValue = editingTarget.slice(0, start) + matchTarget + editingTarget.slice(end);
    
    setEditingTarget(newValue);
    
    setTimeout(() => {
      const newPos = start + matchTarget.length;
      textarea.setSelectionRange(newPos, newPos);
      textarea.focus();
    }, 0);
  }, [editingTarget, setEditingTarget, maybePushHistory]);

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

    // Ctrl/Cmd + Shift + I: Insert source at cursor
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key === 'I') {
      e.preventDefault();
      insertSourceAtCursor();
      return;
    }

    // Ctrl/Cmd + I: Insert best TM match at cursor
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key === 'i') {
      e.preventDefault();
      if (currentMatches.length > 0 && currentMatches[0]) {
        insertMatchAtCursor(currentMatches[0].tu.target);
      }
      return;
    }

    // Ctrl/Cmd + Space: Toggle auto-complete
    if ((e.ctrlKey || e.metaKey) && e.key === ' ') {
      e.preventDefault();
      if (textareaRef.current) {
        const textarea = textareaRef.current;
        const rect = textarea.getBoundingClientRect();
        // Position popup below the cursor line
        const lineHeight = parseInt(getComputedStyle(textarea).lineHeight) || 24;
        const lines = editingTarget.slice(0, textarea.selectionStart).split('\n').length;
        autoComplete.toggle(rect.left + 20, rect.top + lines * lineHeight + 10);
        setCursorPosition(textarea.selectionStart);
      }
      return;
    }
  }, [confirmSegment, copySourceToTarget, nextSegment, previousSegment, nextUntranslated, insertMatch, currentMatches, insertNextTag, insertAllMissingTags, lockSegment, segment.locked, insertSourceAtCursor, insertMatchAtCursor, autoComplete, editingTarget]);

  // Word/character count (handles CJK)
  const wordCount = useMemo(() => {
    if (!editingTarget.trim()) return 0;
    // Count CJK characters as individual words
    const cjkChars = editingTarget.match(/[\u4e00-\u9fff\u3040-\u309f\u30a0-\u30ff]/g)?.length ?? 0;
    // Count Western words
    const westernWords = editingTarget
      .replace(/[\u4e00-\u9fff\u3040-\u309f\u30a0-\u30ff]/g, ' ')
      .split(/\s+/)
      .filter(w => w.length > 0).length;
    return cjkChars + westernWords;
  }, [editingTarget]);
  const charCount = editingTarget.length;
  
  // Max length check
  const maxLength = segment.metadata?.max_length;
  const isOverLimit = maxLength !== undefined && charCount > maxLength;

  return (
    <div className="h-full flex flex-col overflow-hidden">
      {/* Header */}
      <div className="px-4 py-2 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600 flex items-center justify-between">
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium text-surface-700 dark:text-surface-300">
            Target
          </span>
          {isDirty && (
            <span className="text-xs text-amber-500 dark:text-amber-400">
              (unsaved)
            </span>
          )}
          {/* Lock indicator with toggle */}
          <button
            onClick={() => lockSegment(!segment.locked)}
            className={`flex items-center gap-1 px-1.5 py-0.5 rounded text-xs transition-colors ${
              segment.locked 
                ? 'bg-amber-100 text-amber-700 hover:bg-amber-200' 
                : 'text-surface-500 dark:text-surface-500 hover:bg-surface-200 dark:hover:bg-surface-600 hover:text-surface-700 dark:hover:text-surface-300'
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
          <span className={`text-xs ${
            isOverLimit 
              ? 'text-red-600 font-medium' 
              : 'text-surface-500 dark:text-surface-500'
          }`}>
            {wordCount} words · {charCount}{maxLength ? `/${maxLength}` : ''} chars
            {isOverLimit && ' (over limit!)'}
          </span>
          <StatusBadge status={segment.status} />
        </div>
      </div>

      {/* Editor */}
      <div className={`flex-1 p-4 ${isOverLimit ? 'bg-red-50 dark:bg-red-900/20' : ''}`}>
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
          className={`w-full h-full resize-none bg-transparent text-base text-surface-900 dark:text-surface-100 editor-font leading-relaxed focus:outline-none placeholder:text-surface-400 dark:placeholder:text-surface-500 disabled:opacity-50 ${
            isOverLimit ? 'text-red-700 dark:text-red-300' : ''
          }`}
          spellCheck="true"
        />
      </div>

      {/* Auto-complete popup */}
      <AutoComplete
        isOpen={autoComplete.isOpen}
        currentText={editingTarget}
        cursorPosition={cursorPosition}
        onSelect={(text) => {
          if (textareaRef.current) {
            maybePushHistory(editingTarget, 'autocomplete');
            const textarea = textareaRef.current;
            const start = textarea.selectionStart;
            const end = textarea.selectionEnd;
            const newValue = editingTarget.slice(0, start) + text + editingTarget.slice(end);
            setEditingTarget(newValue);
            setTimeout(() => {
              const newPos = start + text.length;
              textarea.setSelectionRange(newPos, newPos);
              textarea.focus();
            }, 0);
          }
          autoComplete.close();
        }}
        onClose={autoComplete.close}
        position={autoComplete.position}
      />

      {/* Toolbar */}
      <div className="px-4 py-2 bg-surface-100 dark:bg-surface-700 border-t border-surface-300 dark:border-surface-600 flex items-center justify-between">
        <div className="flex items-center gap-2">
          {/* Copy source */}
          <button
            onClick={copySourceToTarget}
            disabled={segment.locked}
            className="flex items-center gap-1 px-2 py-1 text-xs text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100 hover:bg-surface-200 dark:hover:bg-surface-600 rounded disabled:opacity-50"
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
              className="flex items-center gap-1 px-2 py-1 text-xs text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100 hover:bg-surface-200 dark:hover:bg-surface-600 rounded disabled:opacity-50"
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
            className="p-1.5 text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100 hover:bg-surface-200 dark:hover:bg-surface-600 rounded"
            title="Previous segment (Ctrl+Up)"
          >
            <ArrowUpIcon className="w-4 h-4" />
          </button>
          <button
            onClick={nextSegment}
            className="p-1.5 text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100 hover:bg-surface-200 dark:hover:bg-surface-600 rounded"
            title="Next segment (Ctrl+Down)"
          >
            <ArrowDownIcon className="w-4 h-4" />
          </button>

          {/* Confirm */}
          <button
            onClick={confirmSegment}
            disabled={segment.locked || !editingTarget.trim()}
            className="flex items-center gap-1 px-3 py-1.5 text-sm bg-primary dark:bg-primary-300 text-white rounded hover:opacity-90 disabled:opacity-50"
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
      case 'initial': return 'bg-slate-400 dark:bg-slate-500';
      case 'draft': return 'bg-blue-500 dark:bg-blue-400';
      case 'translated': return 'bg-amber-500 dark:bg-amber-400';
      case 'reviewed': return 'bg-emerald-500 dark:bg-emerald-400';
      case 'approved': return 'bg-green-600 dark:bg-green-500';
      case 'locked': return 'bg-red-500 dark:bg-red-400';
      default: return 'bg-surface-500 dark:bg-surface-500';
    }
  };

  return (
    <span className={`px-2 py-0.5 text-xs text-white rounded capitalize ${getColor()}`}>
      {status}
    </span>
  );
}
