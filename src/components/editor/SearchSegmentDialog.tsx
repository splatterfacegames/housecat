import { Button, Select, Input, Checkbox } from '../ui';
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

import { useState, useEffect, useRef, useCallback, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import { isComposing } from '../../lib/composition';

// Icons
import {
  Search as SearchOutlinedIcon,
  ChevronRight as NavigateNextOutlinedIcon,
  ChevronLeft as NavigateBeforeOutlinedIcon,
  X as CloseOutlinedIcon,
} from 'lucide-react';

interface SearchSegmentDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

type SearchScope = 'both' | 'source' | 'target';

interface SearchMatch {
  segmentIndex: number;
  segmentId: string;
  segmentNumber: number;
  resname?: string | undefined;
  matchInSource: boolean;
  matchInTarget: boolean;
  sourceText: string;
  targetText: string;
}

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
};

const inputContainerStyle: CSSProperties = {
  position: 'relative',
};

const inputStyle: CSSProperties = {
  paddingRight: '96px',
};

const navButtonsContainerStyle: CSSProperties = {
  position: 'absolute',
  right: '8px',
  top: '50%',
  transform: 'translateY(-50%)',
  display: 'flex',
  alignItems: 'center',
  gap: '4px',
};

const errorStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-error)',
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const optionsContainerStyle: CSSProperties = {
  display: 'flex',
  flexWrap: 'wrap',
  alignItems: 'center',
  gap: '16px',
};

const scopeContainerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const labelStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
};

const checkboxLabelStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  cursor: 'pointer',
};

const checkboxTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
};

const checkboxTextDisabledStyle: CSSProperties = {
  ...checkboxTextStyle,
  color: 'var(--hc-text-muted)',
};

const resultsInfoStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  fontSize: '14px',
};

const resultsTextStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
};

const resultsCountStyle: CSSProperties = {
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const currentMatchStyle: CSSProperties = {
  marginLeft: '8px',
  color: 'var(--hc-primary)',
};

const helpTextStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
};

const resultsListStyle: CSSProperties = {
  maxHeight: '256px',
  overflowY: 'auto',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
};

const resultItemStyle: CSSProperties = {
  width: '100%',
  height: 'auto',
  whiteSpace: 'normal',
  padding: '12px 16px',
  textAlign: 'left',
  backgroundColor: 'transparent',
  border: 'none',
  borderBottom: '1px solid var(--hc-border)',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const resultItemActiveStyle: CSSProperties = {
  ...resultItemStyle,
  backgroundColor: 'var(--hc-primary-subtle)',
  borderLeft: '4px solid var(--hc-primary)',
  paddingLeft: '12px',
};

const resultHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  marginBottom: '4px',
};

const segmentBadgeStyle: CSSProperties = {
  fontSize: '12px',
  fontWeight: 500,
  color: 'var(--hc-text-muted)',
  backgroundColor: 'var(--hc-bg-secondary)',
  padding: '2px 8px',
  borderRadius: '4px',
};

const sourceBadgeStyle: CSSProperties = {
  fontSize: '12px',
  color: '#2563eb',
  backgroundColor: '#eff6ff',
  padding: '2px 8px',
  borderRadius: '4px',
};

const targetBadgeStyle: CSSProperties = {
  fontSize: '12px',
  color: '#16a34a',
  backgroundColor: '#f0fdf4',
  padding: '2px 8px',
  borderRadius: '4px',
};

const resultContentStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '4px',
  fontSize: '14px',
};

const resultLineStyle: CSSProperties = {
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  whiteSpace: 'nowrap',
};

const resultPrefixStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
  fontWeight: 500,
  marginRight: '4px',
};

const highlightStyle: CSSProperties = {
  backgroundColor: '#fef08a',
  color: '#000',
  borderRadius: '2px',
  padding: '0 2px',
};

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

  const jumpToMatch = useCallback((match: SearchMatch) => {
    const filteredIndex = filteredSegments.findIndex(segment => segment.id === match.segmentId);
    if (filteredIndex !== -1) selectSegment(filteredIndex);
  }, [filteredSegments, selectSegment]);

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
            resname: segment.metadata?.original_id || segment.metadata?.resname,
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
  }, [searchText, searchScope, useRegex, caseSensitive, wholeWord, segments, jumpToMatch, setLastSearch]);

  // Debounced search on text/option change
  useEffect(() => {
    const timer = setTimeout(() => {
      performSearch();
    }, 150);

    return () => clearTimeout(timer);
  }, [performSearch]);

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
    if (isComposing(e)) return;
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
      return <span style={{ color: 'var(--hc-text-muted)' }}>{text}</span>;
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
              <mark key={i} style={highlightStyle}>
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
      <div style={containerStyle}>
        {/* Search Input */}
        <div style={inputContainerStyle}>
          <Input
            leftIcon={<SearchOutlinedIcon aria-hidden="true" size={20} />}
            fullWidth
            aria-label="Search segments"
            ref={inputRef}
            type="text"
            value={searchText}
            onChange={(e) => setSearchText(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Enter search text or regex pattern..."
            style={inputStyle}
          />
          {/* Navigation buttons */}
          <div style={navButtonsContainerStyle}>
            <Button variant="ghost"
              type="button"
              onClick={previousMatch}
              disabled={matches.length === 0}

              title="Previous match (Shift+Enter)"
              iconOnly
              size="sm"

            >
              <NavigateBeforeOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            </Button>
            <Button variant="ghost"
              type="button"
              onClick={nextMatch}
              disabled={matches.length === 0}

              title="Next match (Enter)"
              iconOnly
              size="sm"

            >
              <NavigateNextOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            </Button>
          </div>
        </div>

        {/* Regex Error */}
        {regexError && (
          <p style={errorStyle}>
            <CloseOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
            Invalid regex: {regexError}
          </p>
        )}

        {/* Search Options */}
        <div style={optionsContainerStyle}>
          {/* Scope */}
          <div style={scopeContainerStyle}>
            <span style={labelStyle}>Search in:</span>
            <Select
              value={searchScope}
              onChange={(value) => setSearchScope(String(value) as SearchScope)}
              fullWidth
              options={[{value:'both',label:'Source & Target'},{value:'source',label:'Source only'},{value:'target',label:'Target only'}]}
              aria-label="Search in"
            />
          </div>

          {/* Toggles */}
          <div style={checkboxLabelStyle}><Checkbox
            checked={useRegex}
            onChange={(e) => setUseRegex(e.target.checked)}
            label={<><span style={checkboxTextStyle}>Regex</span></>}
          /></div>

          <div style={checkboxLabelStyle}><Checkbox
            checked={caseSensitive}
            onChange={(e) => setCaseSensitive(e.target.checked)}
            label={<><span style={checkboxTextStyle}>Case sensitive</span></>}
          /></div>

          <div style={{ ...checkboxLabelStyle, opacity: useRegex ? 0.5 : 1 }}><Checkbox
            checked={wholeWord}
            onChange={(e) => setWholeWord(e.target.checked)}
            disabled={useRegex}
            label={<><span style={useRegex ? checkboxTextDisabledStyle : checkboxTextStyle}>
              Whole word
            </span></>}
          /></div>
        </div>

        {/* Results Count */}
        <div style={resultsInfoStyle}>
          <span style={resultsTextStyle}>
            {matches.length === 0 ? (
              searchText.trim() ? 'No matches found' : 'Enter search text'
            ) : (
              <>
                <span style={resultsCountStyle}>{matches.length}</span> match{matches.length !== 1 ? 'es' : ''} found
                {matches.length > 0 && (
                  <span style={currentMatchStyle}>
                    ({currentMatchIndex + 1} of {matches.length})
                  </span>
                )}
              </>
            )}
          </span>
          <span style={helpTextStyle}>
            Press Enter for next, Shift+Enter for previous
          </span>
        </div>

        {/* Results List */}
        {matches.length > 0 && (
          <div ref={resultsRef} style={resultsListStyle}>
            {matches.map((match, index) => (
              <Button variant="ghost"
                key={match.segmentId}
                data-match-index={index}
                onClick={() => {
                  setCurrentMatchIndex(index);
                  jumpToMatch(match);
                }}
                style={index === currentMatchIndex ? resultItemActiveStyle : resultItemStyle}

              >
                <span style={{ display: 'flex', flexDirection: 'column', width: '100%', minWidth: 0 }}>
                <div style={resultHeaderStyle}>
                  <span style={{...segmentBadgeStyle, fontFamily: 'monospace', fontSize: '11px'}}>
                    {match.resname || (Number.isFinite(match.segmentNumber) ? `#${match.segmentNumber}` : '')}
                  </span>
                  {match.matchInSource && (
                    <span style={sourceBadgeStyle}>
                      Source
                    </span>
                  )}
                  {match.matchInTarget && (
                    <span style={targetBadgeStyle}>
                      Target
                    </span>
                  )}
                </div>
                <div style={resultContentStyle}>
                  <div style={resultLineStyle}>
                    <span style={resultPrefixStyle}>S:</span>
                    {highlightMatch(match.sourceText, match.matchInSource)}
                  </div>
                  <div style={resultLineStyle}>
                    <span style={resultPrefixStyle}>T:</span>
                    {highlightMatch(match.targetText, match.matchInTarget)}
                  </div>
                </div>
                </span>
              </Button>
            ))}
          </div>
        )}
      </div>
    </Modal>
  );
}

export default SearchSegmentDialog;
