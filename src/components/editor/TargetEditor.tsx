/**
 * Target Editor Component
 *
 * Editable text area for translation with keyboard shortcuts.
 * Supports inline tag insertion via F8 key.
 */

import { useRef, useEffect, useLayoutEffect, useCallback, useMemo, useState } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { isTmMatchOwnedBy, useTmStore } from '../../stores/tmStore';
import { useProjectStore } from '../../stores/projectStore';
import { getNextTagToInsert, getMissingTags, getTagStats } from '../../lib/tagUtils';
import { isComposing } from '../../lib/composition';
import { AutoComplete, useAutoComplete, type SuggestionOwnership } from './AutoComplete';
import type { Segment } from '../../types';
import { ArrowDown as ArrowDownIcon, ArrowUp as ArrowUpIcon, Check as CheckIcon, Copy as DocumentDuplicateIcon, Tag as LocalOfferOutlinedIcon, Lock as LockClosedIcon, LockOpen as LockOpenIcon, TriangleAlert as WarningAmberOutlinedIcon } from 'lucide-react';
interface TargetEditorProps {
  segment: Segment;
}

export function TargetEditor({ segment }: TargetEditorProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const lastPushedValueRef = useRef<string | null>(null);
  const [cursorPosition, setCursorPosition] = useState(0);
  const [compositionActive, setCompositionActive] = useState(false);
  const autoComplete = useAutoComplete();

  const {
    editingTarget,
    editingTargetPresent,
    setEditingTarget,
    markTargetIntentionallyEmpty,
    clearTargetToUntranslated,
    isDirty,
    confirmSegment,
    copySourceToTarget,
    insertMatch,
    pendingTargetInsert,
    consumeTargetInsert,
    nextSegment,
    previousSegment,
    pushHistory,
    lockSegment,
    selectionToken: renderedSelectionToken,
  } = useEditorStore();
  // Present with no text: the translator's deliberate empty line, which the
  // textarea alone cannot show apart from an untranslated one.
  const intentionallyEmpty = editingTargetPresent && editingTarget === '';

  const { currentMatches, matchRequest } = useTmStore();

  // Read both stores at event time. A navigation/filter replacement can occur
  // between render and click/keydown, so a match captured by this component
  // must not be trusted solely because it was visible during render.
  const currentOwnedMatches = useCallback(() => {
    const latestEditor = useEditorStore.getState();
    const latestTm = useTmStore.getState();
    const activeProject = useProjectStore.getState().currentProject;
    const latestSegment = latestEditor.currentSegment;
    if (
      !latestSegment ||
      latestSegment.id !== segment.id ||
      latestSegment.project_id !== segment.project_id ||
      latestSegment.file_id !== segment.file_id
      || latestEditor.selectionToken !== renderedSelectionToken
    ) return [];
    if (!activeProject || activeProject.id !== latestSegment.project_id) return [];
    const activeFile = useProjectStore.getState().currentFile;
    if (activeFile && (activeFile.project_id !== activeProject.id || activeFile.id !== latestSegment.file_id)) return [];
    const owner = {
      projectId: latestSegment.project_id,
      fileId: latestSegment.file_id,
      segmentId: latestSegment.id,
      selectionGeneration: latestEditor.selectionGeneration,
      selectionToken: latestEditor.selectionToken,
      requestToken: latestTm.matchRequest?.token,
    };
    return isTmMatchOwnedBy(latestTm.matchRequest, owner) ? latestTm.currentMatches : [];
  }, [segment.id, segment.project_id, segment.file_id, renderedSelectionToken]);

  const insertOwnedMatch = useCallback((matchTarget: string, matchId?: string, renderedRequestToken?: string) => {
    const matches = currentOwnedMatches();
    if (renderedRequestToken && renderedRequestToken !== useTmStore.getState().matchRequest?.token) return;
    const match = matches.find(candidate => !matchId || candidate.tu.id === matchId);
    if (!match) return;
    insertMatch(match.tu.target || matchTarget);
  }, [currentOwnedMatches, insertMatch]);

  // Reset last pushed value when segment changes
  useEffect(() => {
    lastPushedValueRef.current = null;
  }, [segment.id]);

  // A keyed replacement can reuse this component while an IME is active.
  // Clear ownership before a new segment or selection receives a key event.
  useLayoutEffect(() => {
    setCompositionActive(false);
  }, [segment.id, renderedSelectionToken]);

  // Push history only when the value differs from last pushed value
  const maybePushHistory = useCallback((previousValue: string, newValue: string) => {
    const branchingAfterUndo = useEditorStore.getState().redoStack.length > 0;
    if (previousValue !== newValue && (branchingAfterUndo || lastPushedValueRef.current !== previousValue)) {
      pushHistory(previousValue, newValue);
      lastPushedValueRef.current = previousValue;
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

    const textarea = textareaRef.current;
    const cursorPos = textarea.selectionStart;
    const newValue = editingTarget.slice(0, cursorPos) + nextTag.content + editingTarget.slice(cursorPos);
    maybePushHistory(editingTarget, newValue);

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

    const textarea = textareaRef.current;
    const cursorPos = textarea.selectionStart;
    const allTags = missingTags.map(t => t.content).join('');
    const newValue = editingTarget.slice(0, cursorPos) + allTags + editingTarget.slice(cursorPos);
    maybePushHistory(editingTarget, newValue);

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

    const textarea = textareaRef.current;
    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    const textToInsert = segment.source;
    const newValue = editingTarget.slice(0, start) + textToInsert + editingTarget.slice(end);
    maybePushHistory(editingTarget, newValue);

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

    const textarea = textareaRef.current;
    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    const newValue = editingTarget.slice(0, start) + matchTarget + editingTarget.slice(end);
    maybePushHistory(editingTarget, newValue);

    setEditingTarget(newValue);

    setTimeout(() => {
      const newPos = start + matchTarget.length;
      textarea.setSelectionRange(newPos, newPos);
      textarea.focus();
    }, 0);
  }, [editingTarget, setEditingTarget, maybePushHistory]);

  // Apply a panel-requested insert (glossary term pick, QA suggestion) at
  // the caret. The request is pinned to the selection it was made under;
  // claiming it unconditionally means a stale request is dropped rather
  // than landing in a different segment's draft.
  useEffect(() => {
    if (!pendingTargetInsert) return;
    consumeTargetInsert();
    if (pendingTargetInsert.selectionToken !== renderedSelectionToken) return;
    const textarea = textareaRef.current;
    if (!textarea) return;
    const latestTarget = useEditorStore.getState().editingTarget;
    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    const newValue = latestTarget.slice(0, start) + pendingTargetInsert.text + latestTarget.slice(end);
    maybePushHistory(latestTarget, newValue);
    setEditingTarget(newValue);
    const newPos = start + pendingTargetInsert.text.length;
    setTimeout(() => {
      textarea.setSelectionRange(newPos, newPos);
      textarea.focus();
    }, 0);
  }, [pendingTargetInsert, renderedSelectionToken, consumeTargetInsert, setEditingTarget, maybePushHistory]);

  // Keyboard shortcuts owned by the textarea. Anything the document-level
  // handler in useKeyboardShortcuts already runs for input fields (confirm,
  // segment navigation, copy source, TM match insertion, ...) must not be
  // repeated here: both handlers would fire and the action would run twice.
  const handleKeyDown = useCallback((e: React.KeyboardEvent) => {
    // Candidate navigation/commit belongs to the IME. The local lifecycle
    // state also covers browser events that report false between start/end.
    if (compositionActive || isComposing(e)) return;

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
      const matches = currentOwnedMatches();
      if (matches[0]) {
        insertMatchAtCursor(matches[0].tu.target);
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
  }, [compositionActive, currentOwnedMatches, insertNextTag, insertAllMissingTags, lockSegment, segment.locked, insertSourceAtCursor, insertMatchAtCursor, autoComplete, editingTarget]);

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
  // The backend serializes an absent limit as null, which compares as 0
  const maxLength = typeof segment.metadata?.max_length === 'number' ? segment.metadata.max_length : undefined;
  const isOverLimit = maxLength !== undefined && charCount > maxLength;

  // Get status badge color
  const getStatusBadgeStyle = (status: string): React.CSSProperties => {
    let backgroundColor = 'var(--hc-text-subtle)';
    switch (status) {
      case 'initial': backgroundColor = '#94a3b8'; break;
      case 'draft': backgroundColor = '#3b82f6'; break;
      case 'translated': backgroundColor = '#f59e0b'; break;
      case 'reviewed': backgroundColor = '#10b981'; break;
      case 'approved': backgroundColor = '#16a34a'; break;
      case 'locked': backgroundColor = '#ef4444'; break;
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
        minHeight: 0,
        minWidth: 0,
        // If a narrow dock wraps the controls, keep the confirmation footer
        // reachable. Normal-height text still scrolls within the textarea.
        overflowY: 'auto',
        overflowX: 'hidden',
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
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px', minWidth: 0, flexWrap: 'wrap' }}>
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
          {intentionallyEmpty && (
            <span
              data-target-presence="present-empty"
              style={{
                fontSize: '12px',
                fontStyle: 'italic',
                color: 'var(--hc-text-subtle)',
              }}
            >
              Intentionally empty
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
                <LockClosedIcon style={{ width: '14px', height: '14px' }} />
                <span>Locked</span>
              </>
            ) : (
              <LockOpenIcon style={{ width: '14px', height: '14px' }} />
            )}
          </button>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px', minWidth: 0, flexWrap: 'wrap' }}>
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
                  <WarningAmberOutlinedIcon size={14} />
                  <span>{tagStats.missingCount} missing</span>
                </>
              ) : (
                <>
                  <LocalOfferOutlinedIcon size={14} />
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
            {wordCount} words · {charCount}{maxLength ? `/${maxLength}` : ''} chars
            {isOverLimit && ' (over limit!)'}
          </span>
          <span style={getStatusBadgeStyle(segment.status)}>
            {segment.status}
          </span>
        </div>
      </div>

      {/* Editor */}
      <div
        style={{
          flex: 1,
          // Target carries a header and an action row that Source does not.
          // With the compact 8px vertical padding, 64px still accommodates
          // two 16px/1.625 lines while preserving the fixed footer.
          minHeight: '64px',
          overflow: 'hidden',
          padding: '8px 12px',
          backgroundColor: isOverLimit ? 'rgba(254, 202, 202, 0.2)' : undefined,
        }}
      >
        <textarea
          ref={textareaRef}
          value={editingTarget}
          onChange={(e) => {
            maybePushHistory(editingTarget, e.target.value);
            setEditingTarget(e.target.value);
          }}
          onKeyDown={handleKeyDown}
          onCompositionStart={() => setCompositionActive(true)}
          onCompositionEnd={() => setCompositionActive(false)}
          onBlur={() => setCompositionActive(false)}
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
        onSelect={(text, ownership: SuggestionOwnership) => {
          const latestEditor = useEditorStore.getState();
          const latestProject = useProjectStore.getState().currentProject;
          const latestSegment = latestEditor.currentSegment;
          if (
            !latestSegment ||
            !latestProject ||
            latestProject.id !== ownership.projectId ||
            latestSegment.project_id !== ownership.projectId ||
            latestSegment.file_id !== ownership.fileId ||
            latestSegment.id !== ownership.segmentId ||
            latestEditor.selectionGeneration !== ownership.selectionGeneration
            || (ownership.selectionToken && latestEditor.selectionToken !== ownership.selectionToken)
          ) return;

          let authorizedText = text;
          if (ownership.matchId || ownership.requestToken) {
            const latestTm = useTmStore.getState();
            if (
              !isTmMatchOwnedBy(latestTm.matchRequest, ownership) ||
              !ownership.matchId
            ) return;
            const authorizedMatch = latestTm.currentMatches.find(match => match.tu.id === ownership.matchId);
            if (!authorizedMatch) return;
            authorizedText = authorizedMatch.tu.target;
          }

          if (textareaRef.current) {
            const latestTarget = latestEditor.editingTarget;
            const textarea = textareaRef.current;
            const start = textarea.selectionStart;
            const end = textarea.selectionEnd;
            const newValue = latestTarget.slice(0, start) + authorizedText + latestTarget.slice(end);
            maybePushHistory(latestTarget, newValue);
            setEditingTarget(newValue);
            setTimeout(() => {
              const newPos = start + authorizedText.length;
              textarea.setSelectionRange(newPos, newPos);
              textarea.focus();
            }, 0);
          }
          autoComplete.close();
        }}
        onClose={autoComplete.close}
        position={autoComplete.position}
        compositionActive={compositionActive}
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
          flexWrap: 'wrap',
          gap: '6px 8px',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px', minWidth: 0, flexWrap: 'wrap' }}>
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
            <DocumentDuplicateIcon style={{ width: '16px', height: '16px' }} />
            Copy source
          </button>

          {/* Insert best match */}
          {currentMatches.length > 0 && currentMatches[0] && (
            <button
              onClick={() => insertOwnedMatch(currentMatches[0]!.tu.target, currentMatches[0]!.tu.id, matchRequest?.token)}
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
              <ArrowDownIcon style={{ width: '16px', height: '16px' }} />
              Insert match ({currentMatches[0]!.match_percentage}%)
            </button>
          )}

          {/* Target presence: two distinct outcomes for an empty target */}
          <button
            onClick={markTargetIntentionallyEmpty}
            disabled={segment.locked}
            style={{
              padding: '4px 8px',
              fontSize: '12px',
              color: 'var(--hc-text)',
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: '4px',
              cursor: segment.locked ? 'not-allowed' : 'pointer',
              opacity: segment.locked ? 0.5 : 1,
            }}
            title="Save this line as deliberately empty"
          >
            Mark as intentionally empty
          </button>
          <button
            onClick={clearTargetToUntranslated}
            disabled={segment.locked}
            style={{
              padding: '4px 8px',
              fontSize: '12px',
              color: 'var(--hc-text)',
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: '4px',
              cursor: segment.locked ? 'not-allowed' : 'pointer',
              opacity: segment.locked ? 0.5 : 1,
            }}
            title="Remove the translation and leave the line untranslated"
          >
            Clear to untranslated
          </button>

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
              <LocalOfferOutlinedIcon size={16} />
              Insert tag ({missingTags.length})
            </button>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexShrink: 0 }}>
          {/* Navigation */}
          <button
            onClick={previousSegment}
            aria-label="Previous segment"
            style={{
              width: '32px',
              height: '32px',
              padding: '8px',
              color: 'var(--hc-text)',
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: '4px',
              cursor: 'pointer',
            }}
            title="Previous segment (Ctrl+Up)"
          >
            <ArrowUpIcon style={{ width: '16px', height: '16px' }} />
          </button>
          <button
            onClick={nextSegment}
            aria-label="Next segment"
            style={{
              width: '32px',
              height: '32px',
              padding: '8px',
              color: 'var(--hc-text)',
              backgroundColor: 'transparent',
              border: 'none',
              borderRadius: '4px',
              cursor: 'pointer',
            }}
            title="Next segment (Ctrl+Down)"
          >
            <ArrowDownIcon style={{ width: '16px', height: '16px' }} />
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
            <CheckIcon style={{ width: '16px', height: '16px' }} />
            Confirm
          </button>
        </div>
      </div>
    </div>
  );
}
