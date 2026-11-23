/**
 * Auto-Complete Component
 *
 * Provides auto-completion suggestions from:
 * - Glossary entries (source term matching)
 * - TM matches (fuzzy and exact)
 * - Translation history (previously used translations)
 *
 * Triggered by Ctrl+Space or automatically on typing.
 */

import { useState, useEffect, useLayoutEffect, useCallback, useRef, memo, useMemo, type CSSProperties } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { isTmMatchOwnedBy, useTmStore } from '../../stores/tmStore';
import { useProjectStore } from '../../stores/projectStore';
import { glossaryApi } from '../../lib/api';
import { isComposing } from '../../lib/composition';
import type { GlossaryEntry } from '../../types';
import { History as HistoryOutlinedIcon, CornerDownLeft as KeyboardReturnOutlinedIcon, BookOpen as MenuBookOutlinedIcon, Languages as TranslateOutlinedIcon } from 'lucide-react';

// MUI Icons

interface AutoCompleteProps {
  /** Whether the autocomplete popup is visible */
  isOpen: boolean;
  /** Current text in the editor (for filtering) */
  currentText: string;
  /** Cursor position in the editor */
  cursorPosition: number;
  /** Callback when a suggestion is selected */
  onSelect: (text: string, ownership: SuggestionOwnership) => void;
  /** Callback to close the popup */
  onClose: () => void;
  /** Position for the popup (relative to cursor) */
  position: { top: number; left: number };
  /** True from the owning textarea between compositionstart and compositionend. */
  compositionActive?: boolean;
}

export interface SuggestionOwnership {
  projectId: string;
  fileId: string;
  segmentId: string;
  selectionGeneration: number;
  selectionToken?: string;
  requestToken: string | null;
  matchId: string | null;
  glossaryRequestToken?: number;
}

interface Suggestion {
  type: 'glossary' | 'tm' | 'history';
  text: string;
  source?: string;
  matchPercentage?: number;
  glossaryEntry?: GlossaryEntry;
  ownership: SuggestionOwnership;
}

/**
 * Maximum suggestions to show
 */
const MAX_SUGGESTIONS = 10;

/**
 * Get the word being typed (from cursor position backwards)
 */
function getWordAtCursor(text: string, cursorPosition: number): string {
  // Find start of word
  let start = cursorPosition;
  while (start > 0 && !/\s/.test(text[start - 1] || '')) {
    start--;
  }
  return text.slice(start, cursorPosition);
}

// Styles
const containerStyle: CSSProperties = {
  position: 'fixed',
  zIndex: 50,
  backgroundColor: 'var(--hc-bg-card)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  boxShadow: '0 20px 25px -5px rgba(0, 0, 0, 0.1), 0 10px 10px -5px rgba(0, 0, 0, 0.04)',
  overflow: 'hidden',
  minWidth: '280px',
  maxWidth: '400px',
  maxHeight: '300px',
  overflowY: 'auto',
};

const headerStyle: CSSProperties = {
  padding: '8px 12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderBottom: '1px solid var(--hc-border)',
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
};

const headerHintStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '4px',
  fontSize: '10px',
};

const suggestionsListStyle: CSSProperties = {
  padding: '4px 0',
};

const footerStyle: CSSProperties = {
  padding: '6px 12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderTop: '1px solid var(--hc-border)',
  fontSize: '10px',
  color: 'var(--hc-text-muted)',
};

const kbdStyle: CSSProperties = {
  padding: '2px 4px',
  backgroundColor: 'var(--hc-bg-tertiary)',
  borderRadius: '3px',
  fontSize: '9px',
  fontFamily: 'monospace',
};

export const AutoComplete = memo(function AutoComplete({
  isOpen,
  currentText,
  cursorPosition,
  onSelect,
  onClose,
  position,
  compositionActive = false,
}: AutoCompleteProps) {
  const { currentSegment, selectionGeneration, selectionToken } = useEditorStore();
  const { currentMatches, matchRequest } = useTmStore();
  const { currentProject } = useProjectStore();
  const currentSegmentSource = currentSegment?.source;
  const currentSegmentId = currentSegment?.id;

  const selectionOwnership = useMemo((): Omit<SuggestionOwnership, 'requestToken' | 'matchId'> | null => {
    if (!currentSegment || !currentProject) return null;
    return {
      projectId: currentProject.id,
      fileId: currentSegment.file_id,
      segmentId: currentSegment.id,
      selectionGeneration,
      selectionToken,
    };
  }, [currentSegment, currentProject, selectionGeneration, selectionToken]);

  const [selectedIndex, setSelectedIndex] = useState(0);
  const [glossaryTerms, setGlossaryTerms] = useState<GlossaryEntry[]>([]);
  const [glossaryOwnerToken, setGlossaryOwnerToken] = useState<string | null>(null);
  const [glossaryOwnerRevision, setGlossaryOwnerRevision] = useState<number | null>(null);
  const glossaryRequestRevisionRef = useRef(0);
  const [translationHistory, setTranslationHistory] = useState<Array<{ text: string; ownership: SuggestionOwnership }>>([]);
  const containerRef = useRef<HTMLDivElement>(null);

  const selectSuggestion = useCallback((suggestion: Suggestion) => {
    const latestEditor = useEditorStore.getState();
    const latestProject = useProjectStore.getState().currentProject;
    const latestSegment = latestEditor.currentSegment;
    const activeFile = useProjectStore.getState().currentFile;
    const ownership = suggestion.ownership;
    if (
      !latestProject ||
      !latestSegment ||
      latestProject.id !== ownership.projectId ||
      latestSegment.project_id !== ownership.projectId ||
      latestSegment.file_id !== ownership.fileId ||
      latestSegment.id !== ownership.segmentId ||
      (activeFile && (activeFile.project_id !== latestProject.id || activeFile.id !== latestSegment.file_id)) ||
      latestEditor.selectionGeneration !== ownership.selectionGeneration
      || (ownership.selectionToken && latestEditor.selectionToken !== ownership.selectionToken)
    ) return;
    let selectedText = suggestion.text;
    const latestTm = useTmStore.getState();
    if (ownership.requestToken && !isTmMatchOwnedBy(latestTm.matchRequest, ownership)) return;
    if (ownership.glossaryRequestToken !== undefined &&
      (ownership.glossaryRequestToken !== glossaryOwnerRevision ||
        ownership.glossaryRequestToken !== glossaryRequestRevisionRef.current)) return;
    if (ownership.matchId) {
      const authorizedMatch = latestTm.currentMatches.find(match => match.tu.id === ownership.matchId);
      if (!authorizedMatch) return;
      selectedText = authorizedMatch.tu.target;
    }
    onSelect(selectedText, ownership);
  }, [onSelect, glossaryOwnerRevision]);

  // Get the word being typed
  const currentWord = useMemo(
    () => getWordAtCursor(currentText, cursorPosition),
    [currentText, cursorPosition]
  );

  // Load glossary terms when source segment changes
  useLayoutEffect(() => {
    const requestRevision = ++glossaryRequestRevisionRef.current;
    setGlossaryTerms([]);
    setGlossaryOwnerToken(null);
    setGlossaryOwnerRevision(null);
    if (!currentSegmentSource || !currentProject?.settings.glossary_ids?.length) {
      return;
    }

    const requestedOwner = selectionOwnership;
    // The old glossary list must not remain actionable during the async gap.
    // These are the entries the backend recognizer activated, so a source
    // synonym that triggers an entry suggests that entry's preferred target.
    glossaryApi.recognizeTerms(
      currentProject.id,
      currentSegmentSource
    ).then(({ entries: terms }) => {
      const latestEditor = useEditorStore.getState();
      const latestProject = useProjectStore.getState().currentProject;
      const latestFile = useProjectStore.getState().currentFile;
      if (
        requestedOwner && latestProject?.id === requestedOwner.projectId &&
        requestRevision === glossaryRequestRevisionRef.current &&
        latestEditor.selectionGeneration === requestedOwner.selectionGeneration &&
        latestEditor.selectionToken === requestedOwner.selectionToken &&
        latestEditor.currentSegment?.project_id === requestedOwner.projectId &&
        latestEditor.currentSegment.file_id === requestedOwner.fileId &&
        latestEditor.currentSegment.id === requestedOwner.segmentId &&
        (!latestFile || (latestFile.project_id === requestedOwner.projectId && latestFile.id === requestedOwner.fileId))
      ) {
        setGlossaryTerms(terms);
        setGlossaryOwnerToken(requestedOwner.selectionToken ?? null);
        setGlossaryOwnerRevision(requestRevision);
      }
    }).catch(() => {
      // A failed/stale glossary request must not clear suggestions for a newer
      // selection.
      const latestEditor = useEditorStore.getState();
      if (requestedOwner && requestRevision === glossaryRequestRevisionRef.current && latestEditor.selectionToken === requestedOwner.selectionToken) {
        setGlossaryTerms([]);
        setGlossaryOwnerToken(null);
        setGlossaryOwnerRevision(null);
      }
    });
  }, [currentSegmentId, currentSegmentSource, currentProject?.id, currentProject?.settings.glossary_ids, selectionOwnership]);

  // Build translation history from TM
  useEffect(() => {
    // Use recent targets from TM matches as history
    if (!selectionOwnership || !matchRequest || matchRequest.status !== 'ready') {
      setTranslationHistory([]);
      return;
    }
    const history = currentMatches
      .filter(m => m.tu.target)
      .map(m => ({
        text: m.tu.target,
        ownership: { ...selectionOwnership, requestToken: matchRequest.token, matchId: m.tu.id },
      }))
      .slice(0, 5);
    setTranslationHistory(history);
  }, [currentMatches, matchRequest, selectionOwnership]);

  // Build suggestions list
  const suggestions = useMemo(() => {
    const results: Suggestion[] = [];
    const lowerWord = currentWord.toLowerCase();

    // Add glossary suggestions (target terms that match the word being typed)
    if (glossaryOwnerRevision !== null && glossaryOwnerRevision === glossaryRequestRevisionRef.current && glossaryOwnerToken === (selectionOwnership?.selectionToken ?? null)) glossaryTerms.forEach(entry => {
      const target = entry.target_term.toLowerCase();
      if (lowerWord.length === 0 || target.startsWith(lowerWord) || entry.source_term.toLowerCase().includes(lowerWord)) {
        if (!selectionOwnership) return;
        results.push({
          type: 'glossary',
          text: entry.target_term,
          source: entry.source_term,
          glossaryEntry: entry,
          ownership: { ...selectionOwnership, requestToken: null, matchId: null, glossaryRequestToken: glossaryOwnerRevision },
        });
      }
    });

    // Add TM match suggestions
    currentMatches.forEach(match => {
      // Only include if it somewhat matches what's being typed
      if (lowerWord.length === 0 ||
          match.tu.target.toLowerCase().includes(lowerWord) ||
          match.tu.source.toLowerCase().includes(lowerWord)) {
        // Check for duplicates
        if (!results.some(r => r.text === match.tu.target)) {
        if (!selectionOwnership || !matchRequest) return;
        results.push({
            type: 'tm',
            text: match.tu.target,
            source: match.tu.source,
          matchPercentage: match.match_percentage,
          ownership: { ...selectionOwnership, requestToken: matchRequest.token, matchId: match.tu.id },
          });
        }
      }
    });

    // Add history suggestions
    translationHistory.forEach(history => {
      if (!results.some(r => r.text === history.text)) {
        if (lowerWord.length === 0 || history.text.toLowerCase().includes(lowerWord)) {
        results.push({
          type: 'history',
          text: history.text,
          ownership: history.ownership,
          });
        }
      }
    });

    return results.slice(0, MAX_SUGGESTIONS);
  }, [currentWord, glossaryTerms, glossaryOwnerToken, glossaryOwnerRevision, currentMatches, matchRequest, selectionOwnership, translationHistory]);

  // Reset selection when suggestions change
  useEffect(() => {
    setSelectedIndex(0);
  }, [suggestions.length]);

  // Keyboard navigation
  const handleKeyDown = useCallback((e: KeyboardEvent) => {
    if (!isOpen) return;
    // IMEs own candidate navigation and commit keys. `isComposing` covers
    // events that say so themselves (and Chromium's legacy 229); the owning
    // textarea state covers an intervening event that reports false.
    if (compositionActive || isComposing(e)) return;

    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        setSelectedIndex(prev => (prev + 1) % suggestions.length);
        break;
      case 'ArrowUp':
        e.preventDefault();
        setSelectedIndex(prev => (prev - 1 + suggestions.length) % suggestions.length);
        break;
      case 'Enter':
      case 'Tab':
        // Modified chords belong to the editor/global shortcut owner. The
        // completion popup only consumes an unmodified accept/navigation key.
        if (!e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && suggestions[selectedIndex]) {
          e.preventDefault();
          selectSuggestion(suggestions[selectedIndex]);
        }
        break;
      case 'Escape':
        e.preventDefault();
        onClose();
        break;
    }
  }, [isOpen, compositionActive, suggestions, selectedIndex, selectSuggestion, onClose]);

  // Add keyboard listener
  useEffect(() => {
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [handleKeyDown]);

  // Scroll selected item into view
  useEffect(() => {
    if (containerRef.current) {
      const selectedItem = containerRef.current.querySelector(`[data-index="${selectedIndex}"]`);
      if (selectedItem) {
        selectedItem.scrollIntoView({ block: 'nearest' });
      }
    }
  }, [selectedIndex]);

  if (!isOpen || suggestions.length === 0) {
    return null;
  }

  const getIconColor = (type: Suggestion['type']): string => {
    switch (type) {
      case 'glossary':
        return '#a855f7'; // purple-500
      case 'tm':
        return '#3b82f6'; // blue-500
      case 'history':
        return '#9ca3af'; // gray-400
      default:
        return 'var(--hc-text-muted)';
    }
  };

  const getBadgeStyle = (type: Suggestion['type']): CSSProperties => {
    const baseStyle: CSSProperties = {
      fontSize: '10px',
      padding: '2px 6px',
      borderRadius: '4px',
      fontWeight: 500,
    };

    switch (type) {
      case 'glossary':
        return {
          ...baseStyle,
          backgroundColor: 'rgba(168, 85, 247, 0.1)',
          color: '#a855f7',
        };
      case 'tm':
        return {
          ...baseStyle,
          backgroundColor: 'rgba(59, 130, 246, 0.1)',
          color: '#3b82f6',
        };
      case 'history':
        return {
          ...baseStyle,
          backgroundColor: 'var(--hc-bg-tertiary)',
          color: 'var(--hc-text-muted)',
        };
      default:
        return baseStyle;
    }
  };

  const getSuggestionStyle = (isSelected: boolean): CSSProperties => ({
    width: '100%',
    padding: '8px 12px',
    display: 'flex',
    alignItems: 'flex-start',
    gap: '8px',
    transition: 'background-color 150ms',
    backgroundColor: isSelected ? 'rgba(59, 130, 246, 0.1)' : 'transparent',
    border: 'none',
    cursor: 'pointer',
    textAlign: 'left',
  });

  return (
    <div
      ref={containerRef}
      data-autocomplete-open="true"
      style={{ ...containerStyle, top: position.top, left: position.left }}
    >
      {/* Header */}
      <div style={headerStyle}>
        <span>Auto-complete suggestions</span>
        <span style={headerHintStyle}>
          <KeyboardReturnOutlinedIcon size={12} />
          to select
        </span>
      </div>

      {/* Suggestions list */}
      <div style={suggestionsListStyle}>
        {suggestions.map((suggestion, index) => (
          <button
            key={`${suggestion.type}-${index}`}
            data-index={index}
            onClick={() => selectSuggestion(suggestion)}
            onMouseEnter={() => setSelectedIndex(index)}
            style={getSuggestionStyle(index === selectedIndex)}
          >
            {/* Icon */}
            <span style={{ marginTop: '2px', color: getIconColor(suggestion.type) }}>
              {suggestion.type === 'glossary' && <MenuBookOutlinedIcon size={16} />}
              {suggestion.type === 'tm' && <TranslateOutlinedIcon size={16} />}
              {suggestion.type === 'history' && <HistoryOutlinedIcon size={16} />}
            </span>

            {/* Content */}
            <div style={{ flex: 1, minWidth: 0, textAlign: 'left' }}>
              <div style={{
                fontSize: '14px',
                color: 'var(--hc-text)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}>
                {suggestion.text}
              </div>
              {suggestion.source && (
                <div style={{
                  fontSize: '12px',
                  color: 'var(--hc-text-muted)',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}>
                  {suggestion.type === 'glossary' && `Term: ${suggestion.source}`}
                  {suggestion.type === 'tm' && `${suggestion.matchPercentage}% match`}
                </div>
              )}
            </div>

            {/* Badge */}
            <span style={getBadgeStyle(suggestion.type)}>
              {suggestion.type === 'glossary' && 'Glossary'}
              {suggestion.type === 'tm' && 'TM'}
              {suggestion.type === 'history' && 'History'}
            </span>
          </button>
        ))}
      </div>

      {/* Footer hint */}
      <div style={footerStyle}>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: '4px' }}>
          <kbd style={kbdStyle}>up</kbd>
          <kbd style={kbdStyle}>down</kbd>
          navigate
        </span>
        <span style={{ margin: '0 8px' }}>|</span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: '4px' }}>
          <kbd style={kbdStyle}>Tab</kbd>
          <kbd style={kbdStyle}>Enter</kbd>
          select
        </span>
        <span style={{ margin: '0 8px' }}>|</span>
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: '4px' }}>
          <kbd style={kbdStyle}>Esc</kbd>
          close
        </span>
      </div>
    </div>
  );
});

/**
 * Hook to manage auto-complete state
 */
export function useAutoComplete() {
  const [isOpen, setIsOpen] = useState(false);
  const [position, setPosition] = useState({ top: 0, left: 0 });

  const open = useCallback((x: number, y: number) => {
    setPosition({ top: y, left: x });
    setIsOpen(true);
  }, []);

  const close = useCallback(() => {
    setIsOpen(false);
  }, []);

  const toggle = useCallback((x: number, y: number) => {
    if (isOpen) {
      close();
    } else {
      open(x, y);
    }
  }, [isOpen, open, close]);

  return {
    isOpen,
    position,
    open,
    close,
    toggle,
  };
}

export default AutoComplete;
