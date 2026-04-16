/**
 * Glossary Highlighter Component
 *
 * Highlights glossary terms in source text with underlines.
 * Shows tooltip with target term and definition on hover.
 */

import { useMemo, useState, type ReactNode, type CSSProperties } from 'react';
import type { GlossaryEntry, TermMatch } from '../../types';

interface GlossaryHighlighterProps {
  /** Source text to highlight terms in */
  text: string;
  /** Glossary entries that may match in the text */
  glossaryTerms: GlossaryEntry[];
  /** Additional className for the container */
  className?: string;
  /** Children render function - allows combining with TagRenderer */
  renderText?: (text: string) => ReactNode;
}

interface TermTooltipProps {
  entry: GlossaryEntry;
  children: ReactNode;
}

// Styles
const tooltipWrapperStyle: CSSProperties = {
  position: 'relative',
  display: 'inline',
};

const highlightedTermStyle: CSSProperties = {
  textDecoration: 'underline',
  textDecorationStyle: 'dotted',
  textDecorationColor: '#a855f7', // purple-500
  textDecorationThickness: '2px',
  textUnderlineOffset: '2px',
  cursor: 'help',
};

const tooltipContainerStyle: CSSProperties = {
  position: 'absolute',
  zIndex: 100,
  bottom: '100%',
  left: '50%',
  transform: 'translateX(-50%)',
  marginBottom: '8px',
  pointerEvents: 'none',
};

const tooltipStyle: CSSProperties = {
  backgroundColor: '#111827', // gray-900
  color: 'white',
  fontSize: '12px',
  borderRadius: '12px',
  boxShadow: '0 10px 15px -3px rgba(0, 0, 0, 0.1), 0 4px 6px -2px rgba(0, 0, 0, 0.05)',
  padding: '8px 12px',
  minWidth: '150px',
  maxWidth: '280px',
};

const tooltipRowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  marginBottom: '4px',
};

const tooltipLabelStyle: CSSProperties = {
  color: '#9ca3af', // gray-400
};

const tooltipSourceStyle: CSSProperties = {
  fontWeight: 500,
};

const tooltipTargetStyle: CSSProperties = {
  fontWeight: 600,
  color: '#d8b4fe', // purple-300
};

const tooltipDefinitionStyle: CSSProperties = {
  marginTop: '8px',
  paddingTop: '8px',
  borderTop: '1px solid #374151', // gray-700
  color: '#e5e7eb', // gray-200
  lineHeight: 1.6,
};

const tooltipNotesStyle: CSSProperties = {
  marginTop: '4px',
  color: '#9ca3af', // gray-400
  fontStyle: 'italic',
  fontSize: '10px',
};

const tooltipFooterStyle: CSSProperties = {
  marginTop: '8px',
  display: 'flex',
  justifyContent: 'flex-end',
};

const tooltipArrowStyle: CSSProperties = {
  position: 'absolute',
  top: '100%',
  left: '50%',
  transform: 'translateX(-50%)',
  marginTop: '-1px',
  width: 0,
  height: 0,
  borderLeft: '8px solid transparent',
  borderRight: '8px solid transparent',
  borderTop: '8px solid #111827',
};

/**
 * Tooltip component for glossary terms
 */
function TermTooltip({ entry, children }: TermTooltipProps) {
  const [isVisible, setIsVisible] = useState(false);

  const getStatusBadgeStyle = (): CSSProperties => {
    const baseStyle: CSSProperties = {
      fontSize: '10px',
      padding: '2px 8px',
      borderRadius: '4px',
      textTransform: 'uppercase',
      fontWeight: 500,
    };

    switch (entry.status) {
      case 'approved':
        return {
          ...baseStyle,
          backgroundColor: '#166534', // green-800
          color: '#86efac', // green-300
        };
      case 'pending':
        return {
          ...baseStyle,
          backgroundColor: '#92400e', // amber-800
          color: '#fcd34d', // amber-300
        };
      default:
        return {
          ...baseStyle,
          backgroundColor: '#374151', // gray-700
          color: '#d1d5db', // gray-300
        };
    }
  };

  return (
    <span
      style={tooltipWrapperStyle}
      onMouseEnter={() => setIsVisible(true)}
      onMouseLeave={() => setIsVisible(false)}
    >
      <span style={highlightedTermStyle}>
        {children}
      </span>

      {isVisible && (
        <div style={tooltipContainerStyle}>
          <div style={tooltipStyle}>
            {/* Source term */}
            <div style={tooltipRowStyle}>
              <span style={tooltipLabelStyle}>Source:</span>
              <span style={tooltipSourceStyle}>{entry.source_term}</span>
            </div>

            {/* Target term */}
            <div style={tooltipRowStyle}>
              <span style={tooltipLabelStyle}>Target:</span>
              <span style={tooltipTargetStyle}>{entry.target_term}</span>
            </div>

            {/* Definition */}
            {entry.definition && (
              <div style={tooltipDefinitionStyle}>
                {entry.definition}
              </div>
            )}

            {/* Notes */}
            {entry.notes && (
              <div style={tooltipNotesStyle}>
                {entry.notes}
              </div>
            )}

            {/* Status badge */}
            <div style={tooltipFooterStyle}>
              <span style={getStatusBadgeStyle()}>
                {entry.status}
              </span>
            </div>

            {/* Arrow */}
            <div style={tooltipArrowStyle} />
          </div>
        </div>
      )}
    </span>
  );
}

/**
 * Find all term matches in text
 * Handles overlapping matches by prioritizing longer matches
 */
function findTermMatches(text: string, terms: GlossaryEntry[]): TermMatch[] {
  if (!text || !terms.length) return [];

  const matches: TermMatch[] = [];
  const textLower = text.toLowerCase();

  for (const entry of terms) {
    const term = entry.source_term;
    const termLower = entry.case_sensitive ? term : term.toLowerCase();
    const searchText = entry.case_sensitive ? text : textLower;

    let startIndex = 0;
    while (startIndex < searchText.length) {
      let matchIndex = -1;

      switch (entry.match_type) {
        case 'exact': {
          // Word boundary matching for exact
          const regex = new RegExp(
            `\\b${escapeRegex(termLower)}\\b`,
            entry.case_sensitive ? 'g' : 'gi'
          );
          regex.lastIndex = startIndex;
          const match = regex.exec(searchText);
          if (match) {
            matchIndex = match.index;
          }
          break;
        }
        case 'prefix': {
          const regex = new RegExp(
            `\\b${escapeRegex(termLower)}`,
            entry.case_sensitive ? 'g' : 'gi'
          );
          regex.lastIndex = startIndex;
          const match = regex.exec(searchText);
          if (match) {
            matchIndex = match.index;
          }
          break;
        }
        case 'suffix': {
          const regex = new RegExp(
            `${escapeRegex(termLower)}\\b`,
            entry.case_sensitive ? 'g' : 'gi'
          );
          regex.lastIndex = startIndex;
          const match = regex.exec(searchText);
          if (match) {
            matchIndex = match.index;
          }
          break;
        }
        case 'contains': {
          matchIndex = searchText.indexOf(termLower, startIndex);
          break;
        }
        case 'regex': {
          try {
            const regex = new RegExp(term, entry.case_sensitive ? 'g' : 'gi');
            regex.lastIndex = startIndex;
            const match = regex.exec(text);
            if (match) {
              matchIndex = match.index;
              matches.push({
                entry,
                start_index: match.index,
                end_index: match.index + match[0].length,
                matched_text: match[0],
              });
              startIndex = match.index + match[0].length;
              continue;
            }
          } catch {
            // Invalid regex, skip
          }
          matchIndex = -1;
          break;
        }
        default:
          matchIndex = searchText.indexOf(termLower, startIndex);
      }

      if (matchIndex === -1) break;

      const endIndex = matchIndex + term.length;
      matches.push({
        entry,
        start_index: matchIndex,
        end_index: endIndex,
        matched_text: text.slice(matchIndex, endIndex),
      });

      startIndex = matchIndex + 1;
    }
  }

  // Sort by start index, then by length (longer matches first)
  matches.sort((a, b) => {
    if (a.start_index !== b.start_index) {
      return a.start_index - b.start_index;
    }
    return (b.end_index - b.start_index) - (a.end_index - a.start_index);
  });

  // Remove overlapping matches (keep longer/earlier ones)
  const filtered: TermMatch[] = [];
  let lastEnd = 0;

  for (const match of matches) {
    if (match.start_index >= lastEnd) {
      filtered.push(match);
      lastEnd = match.end_index;
    }
  }

  return filtered;
}

/**
 * Escape special regex characters
 */
function escapeRegex(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/**
 * Main GlossaryHighlighter component
 */
export function GlossaryHighlighter({
  text,
  glossaryTerms,
  className = '',
  renderText,
}: GlossaryHighlighterProps) {
  const matches = useMemo(
    () => findTermMatches(text, glossaryTerms),
    [text, glossaryTerms]
  );

  if (!matches.length) {
    return <span className={className}>{renderText ? renderText(text) : text}</span>;
  }

  // Build segments with highlighted terms
  const segments: ReactNode[] = [];
  let lastIndex = 0;

  for (let i = 0; i < matches.length; i++) {
    const match = matches[i];
    if (!match) continue;

    // Add text before the match
    if (match.start_index > lastIndex) {
      const beforeText = text.slice(lastIndex, match.start_index);
      segments.push(
        <span key={`text-${i}`}>
          {renderText ? renderText(beforeText) : beforeText}
        </span>
      );
    }

    // Add the highlighted match
    segments.push(
      <TermTooltip key={`term-${i}`} entry={match.entry}>
        {match.matched_text}
      </TermTooltip>
    );

    lastIndex = match.end_index;
  }

  // Add remaining text after last match
  if (lastIndex < text.length) {
    const afterText = text.slice(lastIndex);
    segments.push(
      <span key="text-end">
        {renderText ? renderText(afterText) : afterText}
      </span>
    );
  }

  return <span className={className}>{segments}</span>;
}

/**
 * Hook to get glossary terms for the current segment
 * This hook fetches matching terms from the API when the source changes
 */
export function useGlossaryTerms(
  sourceText: string | undefined,
  glossaryIds: string[] | undefined,
  enabled: boolean = true
) {
  const [terms, setTerms] = useState<GlossaryEntry[]>([]);
  const [isLoading, setIsLoading] = useState(false);

  // Use a ref to track the current request to avoid race conditions
  const requestIdRef = useMemo(() => ({ current: 0 }), []);

  useMemo(() => {
    if (!enabled || !sourceText || !glossaryIds?.length) {
      setTerms([]);
      return;
    }

    const requestId = ++requestIdRef.current;

    // Import dynamically to avoid circular dependency
    import('../../lib/api').then(({ glossaryApi }) => {
      setIsLoading(true);
      glossaryApi.findMatchingTerms(sourceText, glossaryIds)
        .then((result) => {
          // Only update if this is still the latest request
          if (requestId === requestIdRef.current) {
            setTerms(result);
          }
        })
        .catch(() => {
          if (requestId === requestIdRef.current) {
            setTerms([]);
          }
        })
        .finally(() => {
          if (requestId === requestIdRef.current) {
            setIsLoading(false);
          }
        });
    });
  }, [sourceText, glossaryIds, enabled, requestIdRef]);

  return { terms, isLoading };
}

export default GlossaryHighlighter;
