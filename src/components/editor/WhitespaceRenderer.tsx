/**
 * Whitespace Renderer Component
 *
 * Renders text with visible markers for whitespace characters:
 * - Regular spaces (shown as dots)
 * - Non-breaking spaces (shown as special character)
 * - Tabs (shown as arrow)
 * - Paragraph/newline markers
 * - Bidi control characters (LRM, RLM, etc.)
 */

import { memo, useMemo, type CSSProperties } from 'react';
import { useSettingsStore } from '../../stores/settingsStore';

interface WhitespaceRendererProps {
  text: string;
  className?: string;
}

// Unicode characters for whitespace visualization
const MARKERS = {
  space: '\u00B7',           // Middle dot for regular space
  nonBreakingSpace: '\u2423', // Open box for non-breaking space
  tab: '\u2192',              // Right arrow for tab
  newline: '\u21B5',          // Downward arrow with corner for newline
  paragraph: '\u00B6',        // Pilcrow for paragraph
  lrm: '\u2066',              // LRM marker
  rlm: '\u2067',              // RLM marker
  lre: '\u202A',              // LRE
  rle: '\u202B',              // RLE
  pdf: '\u202C',              // PDF
};

// Bidi control character codes
const BIDI_CHARS: Record<string, string> = {
  '\u200E': '[LRM]',  // Left-to-Right Mark
  '\u200F': '[RLM]',  // Right-to-Left Mark
  '\u202A': '[LRE]',  // Left-to-Right Embedding
  '\u202B': '[RLE]',  // Right-to-Left Embedding
  '\u202C': '[PDF]',  // Pop Directional Formatting
  '\u202D': '[LRO]',  // Left-to-Right Override
  '\u202E': '[RLO]',  // Right-to-Left Override
  '\u2066': '[LRI]',  // Left-to-Right Isolate
  '\u2067': '[RLI]',  // Right-to-Left Isolate
  '\u2068': '[FSI]',  // First Strong Isolate
  '\u2069': '[PDI]',  // Pop Directional Isolate
};

interface TextPart {
  type: 'text' | 'space' | 'nbsp' | 'tab' | 'newline' | 'bidi';
  content: string;
  marker?: string;
}

// Styles for different marker types
const spaceStyle: CSSProperties = {
  color: 'rgba(96, 165, 250, 0.6)', // blue-400/60
  userSelect: 'none',
};

const nbspStyle: CSSProperties = {
  color: 'rgba(251, 146, 60, 0.8)', // orange-400/80
  userSelect: 'none',
};

const tabStyle: CSSProperties = {
  color: 'rgba(192, 132, 252, 0.6)', // purple-400/60
  userSelect: 'none',
};

const newlineStyle: CSSProperties = {
  color: 'rgba(74, 222, 128, 0.6)', // green-400/60
  userSelect: 'none',
};

const bidiStyle: CSSProperties = {
  color: 'rgba(248, 113, 113, 0.8)', // red-400/80
  fontSize: '10px',
  fontFamily: 'monospace',
  backgroundColor: 'rgba(239, 68, 68, 0.2)', // red-500/20
  borderRadius: '2px',
  padding: '0 2px',
  userSelect: 'none',
};

/**
 * Parse text into parts with whitespace markers
 */
function parseText(
  text: string,
  showWhitespace: boolean,
  showNbsp: boolean,
  showBidi: boolean,
  showParagraphs: boolean
): TextPart[] {
  if (!text) return [];

  const parts: TextPart[] = [];
  let currentText = '';

  for (let i = 0; i < text.length; i++) {
    const char = text[i]!;
    const code = char.charCodeAt(0);

    // Check for bidi characters
    if (showBidi && BIDI_CHARS[char]) {
      if (currentText) {
        parts.push({ type: 'text', content: currentText });
        currentText = '';
      }
      parts.push({ type: 'bidi', content: char, marker: BIDI_CHARS[char] });
      continue;
    }

    // Check for newlines/paragraphs
    if (showParagraphs && (char === '\n' || char === '\r')) {
      if (currentText) {
        parts.push({ type: 'text', content: currentText });
        currentText = '';
      }
      // Skip \r in \r\n combinations
      if (char === '\r' && text[i + 1] === '\n') {
        i++;
      }
      parts.push({ type: 'newline', content: '\n', marker: MARKERS.paragraph });
      continue;
    }

    // Check for tabs
    if (showWhitespace && char === '\t') {
      if (currentText) {
        parts.push({ type: 'text', content: currentText });
        currentText = '';
      }
      parts.push({ type: 'tab', content: '\t', marker: MARKERS.tab });
      continue;
    }

    // Check for non-breaking spaces (U+00A0)
    if (showNbsp && code === 0x00A0) {
      if (currentText) {
        parts.push({ type: 'text', content: currentText });
        currentText = '';
      }
      parts.push({ type: 'nbsp', content: char, marker: MARKERS.nonBreakingSpace });
      continue;
    }

    // Check for regular spaces
    if (showWhitespace && char === ' ') {
      if (currentText) {
        parts.push({ type: 'text', content: currentText });
        currentText = '';
      }
      parts.push({ type: 'space', content: ' ', marker: MARKERS.space });
      continue;
    }

    // Regular character
    currentText += char;
  }

  // Add remaining text
  if (currentText) {
    parts.push({ type: 'text', content: currentText });
  }

  return parts;
}

/**
 * Main WhitespaceRenderer component
 */
export const WhitespaceRenderer = memo(function WhitespaceRenderer({
  text,
  className = '',
}: WhitespaceRendererProps) {
  const { settings } = useSettingsStore();

  const {
    show_whitespace: showWhitespace,
    show_non_breaking_spaces: showNbsp,
    show_bidi_chars: showBidi,
    show_paragraph_markers: showParagraphs,
  } = settings;

  const parts = useMemo(
    () => parseText(text, showWhitespace, showNbsp, showBidi, showParagraphs),
    [text, showWhitespace, showNbsp, showBidi, showParagraphs]
  );

  // If no markers enabled, return plain text
  if (!showWhitespace && !showNbsp && !showBidi && !showParagraphs) {
    return <span className={className}>{text}</span>;
  }

  return (
    <span className={className}>
      {parts.map((part, index) => {
        switch (part.type) {
          case 'text':
            return <span key={index}>{part.content}</span>;

          case 'space':
            return (
              <span
                key={index}
                style={spaceStyle}
                aria-hidden="true"
              >
                {part.marker}
              </span>
            );

          case 'nbsp':
            return (
              <span
                key={index}
                style={nbspStyle}
                title="Non-breaking space"
                aria-hidden="true"
              >
                {part.marker}
              </span>
            );

          case 'tab':
            return (
              <span
                key={index}
                style={tabStyle}
                title="Tab"
                aria-hidden="true"
              >
                {part.marker}
              </span>
            );

          case 'newline':
            return (
              <span key={index}>
                <span
                  style={newlineStyle}
                  title="Newline/Paragraph"
                  aria-hidden="true"
                >
                  {part.marker}
                </span>
                {'\n'}
              </span>
            );

          case 'bidi':
            return (
              <span
                key={index}
                style={bidiStyle}
                title={`Bidi control character: ${part.marker}`}
                aria-hidden="true"
              >
                {part.marker}
              </span>
            );

          default:
            return <span key={index}>{part.content}</span>;
        }
      })}
    </span>
  );
});

/**
 * Hook to get whitespace-aware text
 */
export function useWhitespaceText(text: string) {
  const { settings } = useSettingsStore();

  return useMemo(() => ({
    text,
    hasWhitespaceMarkers: settings.show_whitespace || settings.show_non_breaking_spaces,
    hasBidiMarkers: settings.show_bidi_chars,
    hasParagraphMarkers: settings.show_paragraph_markers,
  }), [text, settings.show_whitespace, settings.show_non_breaking_spaces, settings.show_bidi_chars, settings.show_paragraph_markers]);
}

export default WhitespaceRenderer;
