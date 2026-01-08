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
import type { GlossaryEntry } from '../../types';

interface SourceTextProps {
  /** Source text to render */
  text: string;
  /** Glossary terms to highlight */
  glossaryTerms?: GlossaryEntry[];
  /** Additional className */
  className?: string;
}

/**
 * SourceText component that combines glossary highlighting with tag rendering
 */
export const SourceText = memo(function SourceText({
  text,
  glossaryTerms = [],
  className = '',
}: SourceTextProps) {
  // If no glossary terms, just render with tag highlighting
  if (!glossaryTerms.length) {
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
      glossaryTerms={glossaryTerms}
      className={className}
      renderText={(segment) => highlightTags(segment)}
    />
  );
});

export default SourceText;
