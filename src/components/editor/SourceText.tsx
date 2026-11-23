/**
 * SourceText Component
 * 
 * Renders source text with:
 * 1. Glossary term highlighting (underlines with tooltips)
 * 2. Tag rendering (colored badges for inline tags)
 */

import { memo } from 'react';
import { highlightTags } from './TagRenderer';
import { GlossaryHighlighter } from './GlossaryHighlighter';
import type { GlossaryTermHit } from '../../types';

interface SourceTextProps {
  /** Source text to render */
  text: string;
  /** Recognized term occurrences, already in UTF-16 offsets */
  glossaryHits?: GlossaryTermHit[];
  /** Additional className */
  className?: string;
}

/**
 * SourceText component that combines glossary highlighting with tag rendering
 */
export const SourceText = memo(function SourceText({
  text,
  glossaryHits = [],
  className = '',
}: SourceTextProps) {
  // If nothing was recognized, just render with tag highlighting
  if (!glossaryHits.length) {
    return (
      <span className={className}>
        {highlightTags(text)}
      </span>
    );
  }

  // Combine glossary highlighting with tag rendering
  // The GlossaryHighlighter will wrap terms, and within text segments
  // we apply tag highlighting
  return (
    <GlossaryHighlighter
      text={text}
      glossaryHits={glossaryHits}
      className={className}
      renderText={(segment) => highlightTags(segment)}
    />
  );
});

export default SourceText;
