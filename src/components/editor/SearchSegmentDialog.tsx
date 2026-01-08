/**
 * Search Segment Dialog
 * 
 * Advanced search dialog for finding segments with support for:
 * - Search in source, target, or both
 * - Regular expression matching
 * - Case-sensitive search
 * - Whole word matching
 * - Search results navigation
 * 
 * Triggered by Ctrl+F keyboard shortcut.
 */

import { useState, useEffect, useRef, useCallback } from 'react';
import { Modal } from '../ui/Modal';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';

// MUI Icons
import SearchOutlinedIcon from '@mui/icons-material/SearchOutlined';
import NavigateNextOutlinedIcon from '@mui/icons-material/NavigateNextOutlined';
import NavigateBeforeOutlinedIcon from '@mui/icons-material/NavigateBeforeOutlined';
import CloseOutlinedIcon from '@mui/icons-material/CloseOutlined';

interface SearchSegmentDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

type SearchScope = 'both' | 'source' | 'target';

interface SearchMatch {
  segmentIndex: number;
  segmentId: string;
  segmentNumber: number;
  matchInSource: boolean;
  matchInTarget: boolean;
  sourceText: string;
  targetText: string;
}

export function SearchSegmentDialog({ isOpen, onClose }: SearchSegmentDialogProps) {
  const { segments, filteredSegments, selectSegment } = useEditorStore();
  const { setLastSearch, lastSearch } = useUIStore();
  
  // Search options - initialize from last search if available
  const [searchText, setSearchText] = useState(lastSearch?.query ?? '');
  const [searchScope, setSearchScope] = useState<SearchScope>(lastSearch?.scope ?? 'both');
  const [useRegex, setUseRegex] = useState(lastSearch?.useRegex ?? false);
  const [caseSensitive, setCaseSensitive] = useState(lastSearch?.caseSensitive ?? false);
  const [wholeWord, setWholeWord] = useState(lastSearch?.wholeWord ?? false);
  
  // Search results
  const [matches, setMatches] = useState<SearchMatch[]>([]);
  const [currentMatchIndex, setCurrentMatchIndex] = useState(0);
  const [regexError, setRegexError] = useState<string | null>(null);
  
  const inputRef = useRef<HTMLInputElement>(null);
  const resultsRef = useRef<HTMLDivElement>(null);

  // Focus input when dialog opens
  useEffect(() => {
    if (isOpen) {
      setTimeout(() => inputRef.current?.focus(), 100);
    }
  }, [isOpen]);

  // Perform search
  const performSearch = useCallback(() => {
    if (!searchText.trim()) {
      setMatches([]);
      setCurrentMatchIndex(0);
      setRegexError(null);
      return;
    }

    try {
      let pattern: RegExp;
      
      if (useRegex) {
        try {
          const flags = caseSensitive ? 'g' : 'gi';
          pattern = new RegExp(searchText, flags);
        } catch (e) {
          setRegexError(e instanceof Error ? e.message : 'Invalid regex');
          setMatches([]);
          return;
        }
      } else {
        // Escape special regex characters for literal search
        let escapedText = searchText.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        
        // Wrap with word boundaries if whole word matching
        if (wholeWord) {
          escapedText = `\\b${escapedText}\\b`;
        }
        
        const flags = caseSensitive ? 'g' : 'gi';
        pattern = new RegExp(escapedText, flags);
      }

      setRegexError(null);
      
      // Search through all segments (not just filtered)
      const results: SearchMatch[] = [];
      
      segments.forEach((segment, index) => {
        const matchInSource = searchScope !== 'target' && pattern.test(segment.source);
        // Reset lastIndex for global regex
        pattern.lastIndex = 0;
        const matchInTarget = searchScope !== 'source' && pattern.test(segment.target);
        pattern.lastIndex = 0;
        
        if (matchInSource || matchInTarget) {
          results.push({
            segmentIndex: index,
            segmentId: segment.id,
            segmentNumber: segment.segment_number + 1,
            matchInSource,
            matchInTarget,
            sourceText: segment.source,
            targetText: segment.target,
          });
        }
      });
      
      setMatches(results);
      setCurrentMatchIndex(0);
      
      // Save search for F3 repeat
      setLastSearch({
        query: searchText,
        scope: searchScope,
        useRegex,
        caseSensitive,
        wholeWord,
      });
      
      // Auto-jump to first result
      if (results.length > 0 && results[0]) {
        jumpToMatch(results[0]);
      }
    } catch (e) {
      setRegexError(e instanceof Error ? e.message : 'Search error');
      setMatches([]);
    }
  }, [searchText, searchScope, useRegex, caseSensitive, wholeWord, segments]);

  // Debounced search on text/option change
  useEffect(() => {
    const timer = setTimeout(() => {
      performSearch();
    }, 150);
    
    return () => clearTimeout(timer);
  }, [performSearch]);

  // Jump to a specific match
  const jumpToMatch = useCallback((match: SearchMatch) => {
    // Find the index in filtered segments
    const filteredIndex = filteredSegments.findIndex(s => s.id === match.segmentId);
    if (filteredIndex !== -1) {
      selectSegment(filteredIndex);
    }
  }, [filteredSegments, selectSegment]);

  // Navigate to next match
  const nextMatch = useCallback(() => {
    if (matches.length === 0) return;
    const newIndex = (currentMatchIndex + 1) % matches.length;
    setCurrentMatchIndex(newIndex);
    const match = matches[newIndex];
    if (match) jumpToMatch(match);
  }, [matches, currentMatchIndex, jumpToMatch]);

  // Navigate to previous match
  const previousMatch = useCallback(() => {
    if (matches.length === 0) return;
    const newIndex = (currentMatchIndex - 1 + matches.length) % matches.length;
    setCurrentMatchIndex(newIndex);
    const match = matches[newIndex];
    if (match) jumpToMatch(match);
  }, [matches, currentMatchIndex, jumpToMatch]);

  // Handle key press
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (e.shiftKey) {
        previousMatch();
      } else {
        nextMatch();
      }
    }
    if (e.key === 'Escape') {
      onClose();
    }
  };

  // Highlight matching text
  const highlightMatch = useCallback((text: string, isMatch: boolean): React.ReactNode => {
    if (!isMatch || !searchText.trim()) {
      return <span className="text-surface-onSurfaceVariant">{text}</span>;
    }

    try {
      let pattern: RegExp;
      
      if (useRegex) {
        const flags = caseSensitive ? 'g' : 'gi';
        pattern = new RegExp(`(${searchText})`, flags);
      } else {
        let escapedText = searchText.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        if (wholeWord) {
          escapedText = `\\b(${escapedText})\\b`;
        } else {
          escapedText = `(${escapedText})`;
        }
        const flags = caseSensitive ? 'g' : 'gi';
        pattern = new RegExp(escapedText, flags);
      }

      const parts = text.split(pattern);
      
      return (
        <span>
          {parts.map((part, i) => {
            const isHighlight = pattern.test(part);
            pattern.lastIndex = 0;
            return isHighlight ? (
              <mark key={i} className="bg-yellow-300 text-black rounded px-0.5">
                {part}
              </mark>
            ) : (
              <span key={i}>{part}</span>
            );
          })}
        </span>
      );
    } catch {
      return <span>{text}</span>;
    }
  }, [searchText, useRegex, caseSensitive, wholeWord]);

  // Scroll to current match in results list
  useEffect(() => {
    if (resultsRef.current && matches.length > 0) {
      const resultItems = resultsRef.current.querySelectorAll('[data-match-index]');
      const currentItem = resultItems[currentMatchIndex];
      if (currentItem) {
        currentItem.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      }
    }
  }, [currentMatchIndex, matches.length]);

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Search Segments"
      size="lg"
    >
      <div className="space-y-4">
        {/* Search Input */}
        <div className="relative">
          <SearchOutlinedIcon 
            sx={{ fontSize: 20 }} 
            className="absolute left-3 top-1/2 -translate-y-1/2 text-surface-onSurfaceVariant" 
          />
          <input
            ref={inputRef}
            type="text"
            value={searchText}
            onChange={(e) => setSearchText(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Enter search text or regex pattern..."
            className="
              w-full pl-10 pr-24 py-3 text-base
              bg-surface-container border border-outline-variant rounded-lg
              text-surface-onSurface placeholder-surface-onSurfaceVariant
              focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20
              transition-all
            "
          />
          {/* Navigation buttons */}
          <div className="absolute right-2 top-1/2 -translate-y-1/2 flex items-center gap-1">
            <button
              type="button"
              onClick={previousMatch}
              disabled={matches.length === 0}
              className="p-1.5 rounded hover:bg-surface-containerHigh disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
              title="Previous match (Shift+Enter)"
            >
              <NavigateBeforeOutlinedIcon sx={{ fontSize: 20 }} />
            </button>
            <button
              type="button"
              onClick={nextMatch}
              disabled={matches.length === 0}
              className="p-1.5 rounded hover:bg-surface-containerHigh disabled:opacity-30 disabled:cursor-not-allowed transition-colors"
              title="Next match (Enter)"
            >
              <NavigateNextOutlinedIcon sx={{ fontSize: 20 }} />
            </button>
          </div>
        </div>

        {/* Regex Error */}
        {regexError && (
          <p className="text-sm text-error flex items-center gap-2">
            <CloseOutlinedIcon sx={{ fontSize: 16 }} />
            Invalid regex: {regexError}
          </p>
        )}

        {/* Search Options */}
        <div className="flex flex-wrap items-center gap-4">
          {/* Scope */}
          <div className="flex items-center gap-2">
            <span className="text-sm text-surface-onSurfaceVariant">Search in:</span>
            <select
              value={searchScope}
              onChange={(e) => setSearchScope(e.target.value as SearchScope)}
              className="
                px-3 py-1.5 text-sm rounded-lg
                bg-surface-container border border-outline-variant
                text-surface-onSurface
                focus:outline-none focus:border-primary
                cursor-pointer
              "
            >
              <option value="both">Source & Target</option>
              <option value="source">Source only</option>
              <option value="target">Target only</option>
            </select>
          </div>

          {/* Toggles */}
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={useRegex}
              onChange={(e) => setUseRegex(e.target.checked)}
              className="w-4 h-4 rounded border-outline-variant text-primary focus:ring-primary/20"
            />
            <span className="text-sm text-surface-onSurface">Regex</span>
          </label>

          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={caseSensitive}
              onChange={(e) => setCaseSensitive(e.target.checked)}
              className="w-4 h-4 rounded border-outline-variant text-primary focus:ring-primary/20"
            />
            <span className="text-sm text-surface-onSurface">Case sensitive</span>
          </label>

          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={wholeWord}
              onChange={(e) => setWholeWord(e.target.checked)}
              disabled={useRegex}
              className="w-4 h-4 rounded border-outline-variant text-primary focus:ring-primary/20 disabled:opacity-50"
            />
            <span className={`text-sm ${useRegex ? 'text-surface-onSurfaceVariant' : 'text-surface-onSurface'}`}>
              Whole word
            </span>
          </label>
        </div>

        {/* Results Count */}
        <div className="flex items-center justify-between text-sm">
          <span className="text-surface-onSurfaceVariant">
            {matches.length === 0 ? (
              searchText.trim() ? 'No matches found' : 'Enter search text'
            ) : (
              <>
                <span className="font-medium text-surface-onSurface">{matches.length}</span> match{matches.length !== 1 ? 'es' : ''} found
                {matches.length > 0 && (
                  <span className="ml-2 text-primary">
                    ({currentMatchIndex + 1} of {matches.length})
                  </span>
                )}
              </>
            )}
          </span>
          <span className="text-xs text-surface-onSurfaceVariant">
            Press Enter for next, Shift+Enter for previous
          </span>
        </div>

        {/* Results List */}
        {matches.length > 0 && (
          <div 
            ref={resultsRef}
            className="max-h-64 overflow-y-auto border border-outline-variant rounded-lg divide-y divide-outline-variant"
          >
            {matches.map((match, index) => (
              <button
                key={match.segmentId}
                data-match-index={index}
                onClick={() => {
                  setCurrentMatchIndex(index);
                  jumpToMatch(match);
                }}
                className={`
                  w-full px-4 py-3 text-left transition-colors
                  ${index === currentMatchIndex 
                    ? 'bg-primary/10 border-l-4 border-l-primary' 
                    : 'hover:bg-surface-containerHigh border-l-4 border-l-transparent'
                  }
                `}
              >
                <div className="flex items-center gap-3 mb-1">
                  <span className="text-xs font-medium text-surface-onSurfaceVariant bg-surface-container px-2 py-0.5 rounded">
                    #{match.segmentNumber}
                  </span>
                  {match.matchInSource && (
                    <span className="text-xs text-blue-600 bg-blue-50 px-2 py-0.5 rounded">
                      Source
                    </span>
                  )}
                  {match.matchInTarget && (
                    <span className="text-xs text-green-600 bg-green-50 px-2 py-0.5 rounded">
                      Target
                    </span>
                  )}
                </div>
                <div className="space-y-1 text-sm">
                  <div className="line-clamp-1">
                    <span className="text-surface-onSurfaceVariant font-medium mr-1">S:</span>
                    {highlightMatch(match.sourceText, match.matchInSource)}
                  </div>
                  <div className="line-clamp-1">
                    <span className="text-surface-onSurfaceVariant font-medium mr-1">T:</span>
                    {highlightMatch(match.targetText, match.matchInTarget)}
                  </div>
                </div>
              </button>
            ))}
          </div>
        )}
      </div>
    </Modal>
  );
}

export default SearchSegmentDialog;
