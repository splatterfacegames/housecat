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
import { DraftConflictNotice } from './DraftConflictNotice';
import type { Segment } from '../../types';
import {
  Check as CheckIcon,
  Copy as DocumentDuplicateIcon,
  ArrowDown as ArrowDownIcon,
  ArrowUp as ArrowUpIcon,
  Lock as LockClosedIcon,
  LockOpen as LockOpenIcon,
  TriangleAlert as WarningAmberOutlinedIcon,
  Tag as LocalOfferOutlinedIcon,
} from 'lucide-react';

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
    // IME Enter commits the current composition, not the segment.
    if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;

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

    // Ctrl/Cmd + Shift + Down: Next untranslated
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key === 'ArrowDown') {
      e.preventDefault();
      nextUntranslated();
      return;
    }

    // Ctrl/Cmd + Down: Next segment
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key === 'ArrowDown') {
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
  // Match Rust's chars().count() (Unicode scalar values, not UTF-16 units).
  const charCount = Array.from(editingTarget).length;

  // Max length check
  const maxLength = segment.metadata?.max_length;
  const hasMaxLength = typeof maxLength === 'number' && Number.isFinite(maxLength) && maxLength >= 0;
  const isOverLimit = hasMaxLength && charCount > maxLength;

  // Get status badge color
  const getStatusBadgeStyle = (status: string): React.CSSProperties => {
    let backgroundColor = 'var(--hc-text-subtle)';
    switch (status) {
      case 'draft': backgroundColor = '#3b82f6'; break;
      case 'translated': backgroundColor = '#f59e0b'; break;
      case 'reviewed': backgroundColor = '#10b981'; break;
      case 'approved': backgroundColor = '#16a34a'; break;
    }
    return {
      padding: '2px 8px',
      fontSize: '12px',
      color: 'white',
      borderRadius: '4px',
      textTransform: 'capitalize' as const,
      backgroundColor,
    };
  };

  return (
    <div
      style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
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
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <span
            style={{
              fontSize: '14px',
              fontWeight: 500,
              color: 'var(--hc-text)',
            }}
          >
            Target
          </span>
          {isDirty && (
            <span
              style={{
                fontSize: '12px',
                color: '#f59e0b',
              }}
            >
              (unsaved)
            </span>
          )}
          {/* Lock indicator with toggle */}
          <button
            onClick={() => lockSegment(!segment.locked)}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '2px 6px',
              borderRadius: '4px',
              fontSize: '12px',
              border: 'none',
              cursor: 'pointer',
              transition: 'all 0.15s',
              backgroundColor: segment.locked ? '#fef3c7' : 'transparent',
              color: segment.locked ? '#b45309' : 'var(--hc-text-subtle)',
            }}
            title={segment.locked ? 'Click to unlock (Ctrl+L)' : 'Click to lock (Ctrl+L)'}
          >
            {segment.locked ? (
              <>
                <LockClosedIcon aria-hidden="true" style={{ width: '14px', height: '14px' }} />
                <span>Locked</span>
              </>
            ) : (
              <LockOpenIcon aria-hidden="true" style={{ width: '14px', height: '14px' }} />
            )}
          </button>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: '16px' }}>
          {/* Tag status indicator */}
          {tagStats.sourceCount > 0 && (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                fontSize: '12px',
                color: tagStats.missingCount > 0 ? '#d97706' : tagStats.isValid ? '#16a34a' : '#dc2626',
              }}
            >
              {tagStats.missingCount > 0 ? (
                <>
                  <WarningAmberOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                  <span>{tagStats.missingCount} missing</span>
                </>
              ) : (
                <>
                  <LocalOfferOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                  <span>{tagStats.targetCount}/{tagStats.sourceCount} tags</span>
                </>
              )}
            </div>
          )}
          <span
            style={{
              fontSize: '12px',
              color: isOverLimit ? '#dc2626' : 'var(--hc-text-subtle)',
              fontWeight: isOverLimit ? 500 : 400,
            }}
          >
            {wordCount} words · {charCount}{hasMaxLength ? `/${maxLength}` : ''} chars
            {isOverLimit && ' (over limit!)'}
          </span>
          <span style={getStatusBadgeStyle(segment.status)}>
            {segment.status}
          </span>
        </div>
      </div>

      <DraftConflictNotice />

      {/* Editor */}
      <div
        style={{
          flex: 1,
          minHeight: 0,
          overflow: 'hidden',
          padding: '10px 12px',
          backgroundColor: isOverLimit ? 'rgba(254, 202, 202, 0.2)' : undefined,
        }}
      >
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
          style={{
            width: '100%',
            height: '100%',
            resize: 'none',
            backgroundColor: 'transparent',
            fontSize: '16px',
            color: isOverLimit ? '#b91c1c' : 'var(--hc-text)',
            lineHeight: 1.625,
            border: 'none',
            outline: 'none',
            fontFamily: 'inherit',
            opacity: segment.locked ? 0.5 : 1,
          }}
          spellCheck={true}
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
      <div
        style={{
          flexShrink: 0,
          padding: '6px 12px',
          backgroundColor: 'var(--hc-bg-subtle)',
          borderTop: '1px solid var(--hc-border)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          {/* Copy source */}
          <button
            onClick={copySourceToTarget}
            disabled={segment.locked}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '4px 8px',
              fontSize: '12px',
              color: 'var(--hc-text)',
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: '4px',
              cursor: segment.locked ? 'not-allowed' : 'pointer',
              opacity: segment.locked ? 0.5 : 1,
            }}
            title="Copy source (Ctrl+Shift+C)"
          >
            <DocumentDuplicateIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
            Copy source
          </button>

          {/* Insert best match */}
          {currentMatches.length > 0 && currentMatches[0] && (
            <button
              onClick={() => insertMatch(currentMatches[0]!.tu.target)}
              disabled={segment.locked}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 8px',
                fontSize: '12px',
                color: 'var(--hc-text)',
                backgroundColor: 'transparent',
                border: 'none',
                borderRadius: '4px',
                cursor: segment.locked ? 'not-allowed' : 'pointer',
                opacity: segment.locked ? 0.5 : 1,
              }}
              title="Insert best match (Ctrl+1)"
            >
              <ArrowDownIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
              Insert match ({currentMatches[0]!.match_percentage}%)
            </button>
          )}

          {/* Insert next tag */}
          {missingTags.length > 0 && (
            <button
              onClick={insertNextTag}
              disabled={segment.locked}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
                padding: '4px 8px',
                fontSize: '12px',
                color: '#d97706',
                backgroundColor: 'transparent',
                border: 'none',
                borderRadius: '4px',
                cursor: segment.locked ? 'not-allowed' : 'pointer',
                opacity: segment.locked ? 0.5 : 1,
              }}
              title="Insert next missing tag (F8)"
            >
              <LocalOfferOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
              Insert tag ({missingTags.length})
            </button>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          {/* Navigation */}
          <button
            onClick={previousSegment}
            style={{
              padding: '6px',
              color: 'var(--hc-text)',
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: '4px',
              cursor: 'pointer',
            }}
            title="Previous segment (Ctrl+Up)"
          >
            <ArrowUpIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
          </button>
          <button
            onClick={nextSegment}
            style={{
              padding: '6px',
              color: 'var(--hc-text)',
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: '4px',
              cursor: 'pointer',
            }}
            title="Next segment (Ctrl+Down)"
          >
            <ArrowDownIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
          </button>

          {/* Confirm */}
          <button
            onClick={confirmSegment}
            disabled={segment.locked || !editingTarget.trim()}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '6px 12px',
              fontSize: '14px',
              backgroundColor: 'var(--hc-primary)',
              color: 'white',
              border: 'none',
              borderRadius: '4px',
              cursor: (segment.locked || !editingTarget.trim()) ? 'not-allowed' : 'pointer',
              opacity: (segment.locked || !editingTarget.trim()) ? 0.5 : 1,
            }}
            title="Confirm and next (Ctrl+Enter)"
          >
            <CheckIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
            Confirm
          </button>
        </div>
      </div>
    </div>
  );
}
