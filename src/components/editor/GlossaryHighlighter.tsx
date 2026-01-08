/**
 * Glossary Highlighter Component
 * 
 * Highlights glossary terms in source text with underlines.
 * Shows tooltip with target term and definition on hover.
 */

import { useMemo, useState, type ReactNode } from 'react';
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

/**
 * Tooltip component for glossary terms
 */
function TermTooltip({ entry, children }: TermTooltipProps) {
  const [isVisible, setIsVisible] = useState(false);

  return (
    <span 
      className="relative inline"
      onMouseEnter={() => setIsVisible(true)}
      onMouseLeave={() => setIsVisible(false)}
    >
      <span className="underline decoration-dotted decoration-purple-500 dark:decoration-purple-400 decoration-2 underline-offset-2 cursor-help">
        {children}
      </span>
      
      {isVisible && (
        <div className="absolute z-tooltip bottom-full left-1/2 -translate-x-1/2 mb-2 pointer-events-none">
          <div className="bg-gray-900 text-white text-xs rounded-lg shadow-lg px-3 py-2 min-w-[150px] max-w-[280px]">
            {/* Source term */}
            <div className="flex items-center gap-2 mb-1">
              <span className="text-gray-400">Source:</span>
              <span className="font-medium">{entry.source_term}</span>
            </div>
            
            {/* Target term */}
            <div className="flex items-center gap-2 mb-1">
              <span className="text-gray-400">Target:</span>
              <span className="font-semibold text-purple-300">{entry.target_term}</span>
            </div>
            
            {/* Definition */}
            {entry.definition && (
              <div className="mt-2 pt-2 border-t border-gray-700 text-gray-200 leading-relaxed">
                {entry.definition}
              </div>
            )}
            
            {/* Notes */}
            {entry.notes && (
              <div className="mt-1 text-gray-400 italic text-[10px]">
                {entry.notes}
              </div>
            )}
            
            {/* Status badge */}
            <div className="mt-2 flex justify-end">
              <span className={`text-[10px] px-2 py-0.5 rounded uppercase font-medium ${
                entry.status === 'approved' 
                  ? 'bg-green-800 text-green-300'
                  : entry.status === 'pending'
                  ? 'bg-amber-800 text-amber-300'
                  : 'bg-gray-700 text-gray-300'
              }`}>
                {entry.status}
              </span>
            </div>
            
            {/* Arrow */}
            <div className="absolute top-full left-1/2 -translate-x-1/2 -mt-px">
              <div className="border-8 border-transparent border-t-gray-900" />
            </div>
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
