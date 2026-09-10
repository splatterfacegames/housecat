/**
 * Glossary Highlighter Component
 *
 * Highlights glossary terms in source text with underlines.
 * Shows tooltip with target term and definition on hover.
 */

import { useMemo, useState, type ReactNode, type CSSProperties } from 'react';
import type { GlossaryEntry, GlossaryTermHit } from '../../types';

interface GlossaryHighlighterProps {
  /** Source text to highlight terms in */
  text: string;
  /**
   * Recognized occurrences from the backend, with UTF-16 offsets already
   * converted at the IPC boundary. This component does not match anything.
   */
  glossaryHits: GlossaryTermHit[];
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
  borderRadius: '8px',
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
 * Choose the non-overlapping subset to underline.
 *
 * The backend already returns every valid occurrence sorted by start offset and
 * descending matched length; rendering only has to pick a non-overlapping
 * sequence out of that order. No text is examined here.
 */
function renderableHits(hits: GlossaryTermHit[], length: number): GlossaryTermHit[] {
  const chosen: GlossaryTermHit[] = [];
  let lastEnd = 0;
  for (const hit of hits) {
    if (hit.start >= lastEnd && hit.end <= length && hit.start < hit.end) {
      chosen.push(hit);
      lastEnd = hit.end;
    }
  }
  return chosen;
}

/**
 * Main GlossaryHighlighter component
 */
export function GlossaryHighlighter({
  text,
  glossaryHits,
  className = '',
  renderText,
}: GlossaryHighlighterProps) {
  const matches = useMemo(
    () => renderableHits(glossaryHits, text.length),
    [text, glossaryHits]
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
    if (match.start > lastIndex) {
      const beforeText = text.slice(lastIndex, match.start);
      segments.push(
        <span key={`text-${i}`}>
          {renderText ? renderText(beforeText) : beforeText}
        </span>
      );
    }

    // Add the highlighted match
    segments.push(
      <TermTooltip key={`term-${i}`} entry={match.entry}>
        {text.slice(match.start, match.end)}
      </TermTooltip>
    );

    lastIndex = match.end;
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

export default GlossaryHighlighter;
