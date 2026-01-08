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

import { useState, useEffect, useCallback, useRef, memo, useMemo } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useTmStore } from '../../stores/tmStore';
import { useProjectStore } from '../../stores/projectStore';
import { glossaryApi } from '../../lib/api';
import type { GlossaryEntry } from '../../types';

// MUI Icons
import MenuBookOutlinedIcon from '@mui/icons-material/MenuBookOutlined';
import HistoryOutlinedIcon from '@mui/icons-material/HistoryOutlined';
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import KeyboardReturnOutlinedIcon from '@mui/icons-material/KeyboardReturnOutlined';

interface AutoCompleteProps {
  /** Whether the autocomplete popup is visible */
  isOpen: boolean;
  /** Current text in the editor (for filtering) */
  currentText: string;
  /** Cursor position in the editor */
  cursorPosition: number;
  /** Callback when a suggestion is selected */
  onSelect: (text: string) => void;
  /** Callback to close the popup */
  onClose: () => void;
  /** Position for the popup (relative to cursor) */
  position: { top: number; left: number };
}

interface Suggestion {
  type: 'glossary' | 'tm' | 'history';
  text: string;
  source?: string;
  matchPercentage?: number;
  glossaryEntry?: GlossaryEntry;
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

export const AutoComplete = memo(function AutoComplete({
  isOpen,
  currentText,
  cursorPosition,
  onSelect,
  onClose,
  position,
}: AutoCompleteProps) {
  const { currentSegment } = useEditorStore();
  const { currentMatches } = useTmStore();
  const { currentProject } = useProjectStore();
  
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [glossaryTerms, setGlossaryTerms] = useState<GlossaryEntry[]>([]);
  const [translationHistory, setTranslationHistory] = useState<string[]>([]);
  const containerRef = useRef<HTMLDivElement>(null);
  
  // Get the word being typed
  const currentWord = useMemo(
    () => getWordAtCursor(currentText, cursorPosition),
    [currentText, cursorPosition]
  );

  // Load glossary terms when source segment changes
  useEffect(() => {
    if (!currentSegment || !currentProject?.settings.glossary_ids?.length) {
      setGlossaryTerms([]);
      return;
    }

    glossaryApi.findMatchingTerms(
      currentSegment.source,
      currentProject.settings.glossary_ids
    ).then(setGlossaryTerms).catch(() => setGlossaryTerms([]));
  }, [currentSegment?.source, currentProject?.settings.glossary_ids]);

  // Build translation history from TM
  useEffect(() => {
    // Use recent targets from TM matches as history
    const history = currentMatches
      .filter(m => m.tu.target)
      .map(m => m.tu.target)
      .slice(0, 5);
    setTranslationHistory(history);
  }, [currentMatches]);

  // Build suggestions list
  const suggestions = useMemo(() => {
    const results: Suggestion[] = [];
    const lowerWord = currentWord.toLowerCase();

    // Add glossary suggestions (target terms that match the word being typed)
    glossaryTerms.forEach(entry => {
      const target = entry.target_term.toLowerCase();
      if (lowerWord.length === 0 || target.startsWith(lowerWord) || entry.source_term.toLowerCase().includes(lowerWord)) {
        results.push({
          type: 'glossary',
          text: entry.target_term,
          source: entry.source_term,
          glossaryEntry: entry,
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
          results.push({
            type: 'tm',
            text: match.tu.target,
            source: match.tu.source,
            matchPercentage: match.match_percentage,
          });
        }
      }
    });

    // Add history suggestions
    translationHistory.forEach(text => {
      if (!results.some(r => r.text === text)) {
        if (lowerWord.length === 0 || text.toLowerCase().includes(lowerWord)) {
          results.push({
            type: 'history',
            text,
          });
        }
      }
    });

    return results.slice(0, MAX_SUGGESTIONS);
  }, [currentWord, glossaryTerms, currentMatches, translationHistory]);

  // Reset selection when suggestions change
  useEffect(() => {
    setSelectedIndex(0);
  }, [suggestions.length]);

  // Keyboard navigation
  const handleKeyDown = useCallback((e: KeyboardEvent) => {
    if (!isOpen) return;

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
        if (suggestions[selectedIndex]) {
          e.preventDefault();
          onSelect(suggestions[selectedIndex].text);
        }
        break;
      case 'Escape':
        e.preventDefault();
        onClose();
        break;
    }
  }, [isOpen, suggestions, selectedIndex, onSelect, onClose]);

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

  return (
    <div
      ref={containerRef}
      className="fixed z-50 bg-surface dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded-lg shadow-xl overflow-hidden min-w-[280px] max-w-[400px] max-h-[300px] overflow-y-auto"
      style={{ top: position.top, left: position.left }}
    >
      {/* Header */}
      <div className="px-3 py-2 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600 text-xs text-surface-500 dark:text-surface-400 flex items-center justify-between">
        <span>Auto-complete suggestions</span>
        <span className="flex items-center gap-1 text-[10px]">
          <KeyboardReturnOutlinedIcon sx={{ fontSize: 12 }} />
          to select
        </span>
      </div>

      {/* Suggestions list */}
      <div className="py-1">
        {suggestions.map((suggestion, index) => (
          <button
            key={`${suggestion.type}-${index}`}
            data-index={index}
            onClick={() => onSelect(suggestion.text)}
            onMouseEnter={() => setSelectedIndex(index)}
            className={`w-full px-3 py-2 flex items-start gap-2 transition-colors ${
              index === selectedIndex
                ? 'bg-primary/10 dark:bg-primary/20'
                : 'hover:bg-surface-100 dark:hover:bg-surface-700'
            }`}
          >
            {/* Icon */}
            <span className={`mt-0.5 ${
              suggestion.type === 'glossary' 
                ? 'text-purple-500' 
                : suggestion.type === 'tm'
                ? 'text-blue-500'
                : 'text-gray-400'
            }`}>
              {suggestion.type === 'glossary' && <MenuBookOutlinedIcon sx={{ fontSize: 16 }} />}
              {suggestion.type === 'tm' && <TranslateOutlinedIcon sx={{ fontSize: 16 }} />}
              {suggestion.type === 'history' && <HistoryOutlinedIcon sx={{ fontSize: 16 }} />}
            </span>

            {/* Content */}
            <div className="flex-1 min-w-0 text-left">
              <div className="text-sm text-surface-900 dark:text-surface-100 truncate">
                {suggestion.text}
              </div>
              {suggestion.source && (
                <div className="text-xs text-surface-500 dark:text-surface-400 truncate">
                  {suggestion.type === 'glossary' && `Term: ${suggestion.source}`}
                  {suggestion.type === 'tm' && `${suggestion.matchPercentage}% match`}
                </div>
              )}
            </div>

            {/* Badge */}
            <span className={`text-[10px] px-1.5 py-0.5 rounded font-medium ${
              suggestion.type === 'glossary'
                ? 'bg-purple-100 dark:bg-purple-900/30 text-purple-700 dark:text-purple-300'
                : suggestion.type === 'tm'
                ? 'bg-blue-100 dark:bg-blue-900/30 text-blue-700 dark:text-blue-300'
                : 'bg-gray-100 dark:bg-gray-800 text-gray-500 dark:text-gray-400'
            }`}>
              {suggestion.type === 'glossary' && 'Glossary'}
              {suggestion.type === 'tm' && 'TM'}
              {suggestion.type === 'history' && 'History'}
            </span>
          </button>
        ))}
      </div>

      {/* Footer hint */}
      <div className="px-3 py-1.5 bg-surface-100 dark:bg-surface-700 border-t border-surface-300 dark:border-surface-600 text-[10px] text-surface-400 dark:text-surface-500">
        <span className="inline-flex items-center gap-1">
          <kbd className="px-1 py-0.5 bg-surface-200 dark:bg-surface-600 rounded text-[9px]">↑</kbd>
          <kbd className="px-1 py-0.5 bg-surface-200 dark:bg-surface-600 rounded text-[9px]">↓</kbd>
          navigate
        </span>
        <span className="mx-2">|</span>
        <span className="inline-flex items-center gap-1">
          <kbd className="px-1 py-0.5 bg-surface-200 dark:bg-surface-600 rounded text-[9px]">Tab</kbd>
          <kbd className="px-1 py-0.5 bg-surface-200 dark:bg-surface-600 rounded text-[9px]">Enter</kbd>
          select
        </span>
        <span className="mx-2">|</span>
        <span className="inline-flex items-center gap-1">
          <kbd className="px-1 py-0.5 bg-surface-200 dark:bg-surface-600 rounded text-[9px]">Esc</kbd>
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
