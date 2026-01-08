/**
 * Tag Renderer Component
 * 
 * Renders inline tags with proper visualization:
 * - Paired tags (opening/closing) with matching colors
 * - Standalone tags (self-closing)
 * - Placeholders ({0}, {1}, etc.)
 * - Variables (%s, %d, etc.)
 */

import React, { memo, useCallback, useState } from 'react';

interface TagRendererProps {
  text: string;
  className?: string;
}

interface ParsedPart {
  type: 'text' | 'tag-open' | 'tag-close' | 'tag-standalone' | 'placeholder' | 'variable';
  content: string;
  tagId?: string | undefined;
  tagName?: string | undefined;
}

// Color palette for paired tags (cycling through for different tag IDs)
// Supports both light and dark modes
const TAG_COLORS = [
  { bg: 'bg-blue-100 dark:bg-blue-900/50', text: 'text-blue-700 dark:text-blue-300', border: 'border-blue-300 dark:border-blue-700' },
  { bg: 'bg-purple-100 dark:bg-purple-900/50', text: 'text-purple-700 dark:text-purple-300', border: 'border-purple-300 dark:border-purple-700' },
  { bg: 'bg-green-100 dark:bg-green-900/50', text: 'text-green-700 dark:text-green-300', border: 'border-green-300 dark:border-green-700' },
  { bg: 'bg-orange-100 dark:bg-orange-900/50', text: 'text-orange-700 dark:text-orange-300', border: 'border-orange-300 dark:border-orange-700' },
  { bg: 'bg-pink-100 dark:bg-pink-900/50', text: 'text-pink-700 dark:text-pink-300', border: 'border-pink-300 dark:border-pink-700' },
  { bg: 'bg-cyan-100 dark:bg-cyan-900/50', text: 'text-cyan-700 dark:text-cyan-300', border: 'border-cyan-300 dark:border-cyan-700' },
];



/**
 * Parse text and identify all tag types
 */
function parseText(text: string): ParsedPart[] {
  const parts: ParsedPart[] = [];
  let lastIndex = 0;
  
  // Combined regex for all tag patterns
  const combinedPattern = new RegExp(
    // XLIFF tags
    '(<(?:g|bx|bpt)\\s+[^>]*id=["\']?(\\d+)["\']?[^>]*>)|' +
    '(</(?:g|ex|ept)>)|' +
    '(<(?:x|ph|it)\\s+[^>]*id=["\']?(\\d+)["\']?[^>]*/?>)|' +
    // HTML tags
    '(<(?:b|i|u|strong|em|span|a|sub|sup|font)(?:\\s[^>]*)?>)|' +
    '(</(?:b|i|u|strong|em|span|a|sub|sup|font)>)|' +
    '(<(?:br|hr|img|wbr)(?:\\s[^>]*)?/?>)|' +
    // Generic numbered tags
    '(<(\\d+)>)|' +
    '(</(\\d+)>)|' +
    '(<(\\d+)\\s*/>)|' +
    // Placeholders and variables
    '(\\{+\\d+\\}+|\\{\\{?[\\w.-]+\\}?\\})|' +
    '(%[-+0-9]*\\.?[0-9]*[diouxXeEfFgGaAcspn%]|%\\d+\\$[-+0-9]*\\.?[0-9]*[diouxXeEfFgGaAcspn])|' +
    // Square bracket placeholders
    '(\\[[^\\]]+\\])',
    'gi'
  );
  
  let match;
  while ((match = combinedPattern.exec(text)) !== null) {
    // Add text before this match
    if (match.index > lastIndex) {
      parts.push({
        type: 'text',
        content: text.slice(lastIndex, match.index),
      });
    }
    
    const fullMatch = match[0];
    let part: ParsedPart;
    
    // Determine tag type based on which capture group matched
    if (fullMatch.match(/^<(g|bx|bpt)\s/i)) {
      const idMatch = fullMatch.match(/id=["']?(\d+)["']?/i);
      part = {
        type: 'tag-open',
        content: fullMatch,
        tagId: idMatch?.[1],
        tagName: fullMatch.match(/^<(\w+)/)?.[1],
      };
    } else if (fullMatch.match(/^<\/(g|ex|ept)>/i)) {
      part = {
        type: 'tag-close',
        content: fullMatch,
        tagName: fullMatch.match(/<\/(\w+)>/)?.[1],
      };
    } else if (fullMatch.match(/^<(x|ph|it)\s/i)) {
      const idMatch = fullMatch.match(/id=["']?(\d+)["']?/i);
      part = {
        type: 'tag-standalone',
        content: fullMatch,
        tagId: idMatch?.[1],
        tagName: fullMatch.match(/^<(\w+)/)?.[1],
      };
    } else if (fullMatch.match(/^<(b|i|u|strong|em|span|a|sub|sup|font)(\s|>)/i)) {
      part = {
        type: 'tag-open',
        content: fullMatch,
        tagName: fullMatch.match(/^<(\w+)/)?.[1],
      };
    } else if (fullMatch.match(/^<\/(b|i|u|strong|em|span|a|sub|sup|font)>/i)) {
      part = {
        type: 'tag-close',
        content: fullMatch,
        tagName: fullMatch.match(/<\/(\w+)>/)?.[1],
      };
    } else if (fullMatch.match(/^<(br|hr|img|wbr)/i)) {
      part = {
        type: 'tag-standalone',
        content: fullMatch,
        tagName: fullMatch.match(/^<(\w+)/)?.[1],
      };
    } else if (fullMatch.match(/^<\d+>$/)) {
      part = {
        type: 'tag-open',
        content: fullMatch,
        tagId: fullMatch.match(/<(\d+)>/)?.[1],
      };
    } else if (fullMatch.match(/^<\/\d+>$/)) {
      part = {
        type: 'tag-close',
        content: fullMatch,
        tagId: fullMatch.match(/<\/(\d+)>/)?.[1],
      };
    } else if (fullMatch.match(/^<\d+\s*\/>$/)) {
      part = {
        type: 'tag-standalone',
        content: fullMatch,
        tagId: fullMatch.match(/<(\d+)/)?.[1],
      };
    } else if (fullMatch.match(/^[{%]/)) {
      part = {
        type: fullMatch.startsWith('%') ? 'variable' : 'placeholder',
        content: fullMatch,
      };
    } else if (fullMatch.match(/^\[/)) {
      part = {
        type: 'placeholder',
        content: fullMatch,
      };
    } else {
      part = {
        type: 'text',
        content: fullMatch,
      };
    }
    
    parts.push(part);
    lastIndex = match.index + fullMatch.length;
  }
  
  // Add remaining text
  if (lastIndex < text.length) {
    parts.push({
      type: 'text',
      content: text.slice(lastIndex),
    });
  }
  
  return parts;
}

/**
 * Get color scheme for a tag based on its ID
 */
function getTagColor(tagId?: string | undefined): { bg: string; text: string; border: string } {
  const defaultColor = TAG_COLORS[0]!;
  if (!tagId) return defaultColor;
  const index = parseInt(tagId, 10) % TAG_COLORS.length;
  return TAG_COLORS[index] ?? defaultColor;
}

/**
 * Render a single tag element with click-to-copy functionality
 */
function TagElement({ part }: { part: ParsedPart }) {
  const [copied, setCopied] = useState(false);
  const color = getTagColor(part.tagId);
  
  const handleClick = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    
    // Copy the raw tag content to clipboard
    navigator.clipboard.writeText(part.content).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1000);
    }).catch(() => {
      // Fallback: select the text
      const selection = window.getSelection();
      const range = document.createRange();
      range.selectNodeContents(e.currentTarget);
      selection?.removeAllRanges();
      selection?.addRange(range);
    });
  }, [part.content]);
  
  const baseClasses = 'inline-flex items-center mx-0.5 px-1.5 py-0.5 rounded text-[11px] font-mono cursor-pointer transition-all hover:scale-105 active:scale-95';
  const copiedClasses = copied ? 'ring-2 ring-green-500 ring-offset-1' : '';
  
  switch (part.type) {
    case 'tag-open':
      return (
        <span
          className={`${baseClasses} ${copiedClasses} ${color.bg} ${color.text} border ${color.border}`}
          title={`Click to copy: ${part.content}`}
          onClick={handleClick}
        >
          <span className="opacity-60">{'<'}</span>
          {part.tagId || part.tagName || '?'}
          <span className="opacity-60">{'>'}</span>
        </span>
      );
    
    case 'tag-close':
      return (
        <span
          className={`${baseClasses} ${copiedClasses} ${color.bg} ${color.text} border ${color.border}`}
          title={`Click to copy: ${part.content}`}
          onClick={handleClick}
        >
          <span className="opacity-60">{'</'}</span>
          {part.tagId || part.tagName || '?'}
          <span className="opacity-60">{'>'}</span>
        </span>
      );
    
    case 'tag-standalone':
      return (
        <span
          className={`${baseClasses} ${copiedClasses} bg-gray-100 dark:bg-gray-800 text-gray-700 dark:text-gray-300 border border-gray-300 dark:border-gray-600`}
          title={`Click to copy: ${part.content}`}
          onClick={handleClick}
        >
          <span className="opacity-60">{'<'}</span>
          {part.tagId || part.tagName || '?'}
          <span className="opacity-60">{'/>'}</span>
        </span>
      );
    
    case 'placeholder':
      return (
        <span
          className={`${baseClasses} ${copiedClasses} bg-amber-100 dark:bg-amber-900/50 text-amber-700 dark:text-amber-300 border border-amber-300 dark:border-amber-700`}
          title={`Click to copy: ${part.content}`}
          onClick={handleClick}
        >
          {part.content}
        </span>
      );
    
    case 'variable':
      return (
        <span
          className={`${baseClasses} ${copiedClasses} bg-rose-100 dark:bg-rose-900/50 text-rose-700 dark:text-rose-300 border border-rose-300 dark:border-rose-700`}
          title={`Click to copy: ${part.content}`}
          onClick={handleClick}
        >
          {part.content}
        </span>
      );
    
    default:
      return <>{part.content}</>;
  }
}

/**
 * Main TagRenderer component
 */
export const TagRenderer = memo(function TagRenderer({ text, className = '' }: TagRendererProps) {
  const parts = parseText(text);
  
  return (
    <span className={className}>
      {parts.map((part, index) => (
        <React.Fragment key={index}>
          {part.type === 'text' ? (
            <span>{part.content}</span>
          ) : (
            <TagElement part={part} />
          )}
        </React.Fragment>
      ))}
    </span>
  );
});

/**
 * Simple tag highlighter for quick rendering (used in segment grid)
 * Less detailed but faster
 */
export function highlightTags(text: string): React.ReactNode {
  const parts = parseText(text);
  
  if (parts.length === 1 && parts[0]?.type === 'text') {
    return text;
  }
  
  return (
    <>
      {parts.map((part, index) => (
        <React.Fragment key={index}>
          {part.type === 'text' ? (
            <span>{part.content}</span>
          ) : (
            <TagElement part={part} />
          )}
        </React.Fragment>
      ))}
    </>
  );
}

export default TagRenderer;
