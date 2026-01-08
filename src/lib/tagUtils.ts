/**
 * Tag Utilities
 * 
 * Functions for extracting, comparing, and manipulating inline tags
 * in CAT tool translation segments.
 */

export interface InlineTag {
  content: string;
  type: 'open' | 'close' | 'standalone' | 'placeholder' | 'variable';
  id?: string | undefined;
  name?: string | undefined;
  position: number;
}

/**
 * Extract all inline tags from text
 */
export function extractTags(text: string): InlineTag[] {
  const tags: InlineTag[] = [];
  
  // Combined pattern for all tag types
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
    '(\\$\\{[^}]+\\})|' +
    '(%[-+0-9]*\\.?[0-9]*[diouxXeEfFgGaAcspn%]|%\\d+\\$[-+0-9]*\\.?[0-9]*[diouxXeEfFgGaAcspn])|' +
    '(\\[[^\\]]+\\])',
    'gi'
  );
  
  let match;
  while ((match = combinedPattern.exec(text)) !== null) {
    const content = match[0];
    let type: InlineTag['type'] = 'placeholder';
    let id: string | undefined;
    let name: string | undefined;
    
    // Determine tag type
    if (content.match(/^<(g|bx|bpt)\s/i)) {
      type = 'open';
      const idMatch = content.match(/id=["']?(\d+)["']?/i);
      id = idMatch?.[1];
      name = content.match(/^<(\w+)/)?.[1];
    } else if (content.match(/^<\/(g|ex|ept)>/i)) {
      type = 'close';
      name = content.match(/<\/(\w+)>/)?.[1];
    } else if (content.match(/^<(x|ph|it)\s/i)) {
      type = 'standalone';
      const idMatch = content.match(/id=["']?(\d+)["']?/i);
      id = idMatch?.[1];
      name = content.match(/^<(\w+)/)?.[1];
    } else if (content.match(/^<(b|i|u|strong|em|span|a|sub|sup|font)(\s|>)/i)) {
      type = 'open';
      name = content.match(/^<(\w+)/)?.[1];
    } else if (content.match(/^<\/(b|i|u|strong|em|span|a|sub|sup|font)>/i)) {
      type = 'close';
      name = content.match(/<\/(\w+)>/)?.[1];
    } else if (content.match(/^<(br|hr|img|wbr)/i)) {
      type = 'standalone';
      name = content.match(/^<(\w+)/)?.[1];
    } else if (content.match(/^<\d+>$/)) {
      type = 'open';
      id = content.match(/<(\d+)>/)?.[1];
    } else if (content.match(/^<\/\d+>$/)) {
      type = 'close';
      id = content.match(/<\/(\d+)>/)?.[1];
    } else if (content.match(/^<\d+\s*\/>$/)) {
      type = 'standalone';
      id = content.match(/<(\d+)/)?.[1];
    } else if (content.startsWith('%')) {
      type = 'variable';
    } else {
      type = 'placeholder';
    }
    
    tags.push({
      content,
      type,
      id,
      name,
      position: match.index,
    });
  }
  
  return tags;
}

/**
 * Get tags that are in source but missing from target
 */
export function getMissingTags(source: string, target: string): InlineTag[] {
  const sourceTags = extractTags(source);
  const targetTags = extractTags(target);
  
  // Create a count map for target tags
  const targetTagCounts = new Map<string, number>();
  for (const tag of targetTags) {
    const key = tag.content;
    targetTagCounts.set(key, (targetTagCounts.get(key) || 0) + 1);
  }
  
  // Find missing tags
  const missing: InlineTag[] = [];
  const sourceTagCounts = new Map<string, number>();
  
  for (const tag of sourceTags) {
    const key = tag.content;
    const sourceCount = (sourceTagCounts.get(key) || 0) + 1;
    sourceTagCounts.set(key, sourceCount);
    
    const targetCount = targetTagCounts.get(key) || 0;
    
    if (sourceCount > targetCount) {
      missing.push(tag);
      // Decrement to track we're accounting for this
      targetTagCounts.set(key, targetCount - 1);
    }
  }
  
  return missing;
}

/**
 * Get extra tags that are in target but not in source
 */
export function getExtraTags(source: string, target: string): InlineTag[] {
  const sourceTags = extractTags(source);
  const targetTags = extractTags(target);
  
  // Create a count map for source tags
  const sourceTagCounts = new Map<string, number>();
  for (const tag of sourceTags) {
    const key = tag.content;
    sourceTagCounts.set(key, (sourceTagCounts.get(key) || 0) + 1);
  }
  
  // Find extra tags
  const extra: InlineTag[] = [];
  const targetTagCounts = new Map<string, number>();
  
  for (const tag of targetTags) {
    const key = tag.content;
    const targetCount = (targetTagCounts.get(key) || 0) + 1;
    targetTagCounts.set(key, targetCount);
    
    const sourceCount = sourceTagCounts.get(key) || 0;
    
    if (targetCount > sourceCount) {
      extra.push(tag);
    }
  }
  
  return extra;
}

/**
 * Validate tag balance (opening/closing pairs)
 */
export function validateTagBalance(text: string): { valid: boolean; errors: string[] } {
  const tags = extractTags(text);
  const errors: string[] = [];
  const stack: InlineTag[] = [];
  
  for (const tag of tags) {
    if (tag.type === 'open') {
      stack.push(tag);
    } else if (tag.type === 'close') {
      const lastOpen = stack.pop();
      if (!lastOpen) {
        errors.push(`Unmatched closing tag: ${tag.content}`);
      } else if (lastOpen.name !== tag.name && lastOpen.id !== tag.id) {
        errors.push(`Mismatched tags: ${lastOpen.content} and ${tag.content}`);
        // Push back the open tag since this close didn't match
        stack.push(lastOpen);
      }
    }
    // Standalone, placeholder, and variable tags don't need matching
  }
  
  // Check for unclosed tags
  for (const unclosed of stack) {
    errors.push(`Unclosed tag: ${unclosed.content}`);
  }
  
  return {
    valid: errors.length === 0,
    errors,
  };
}

/**
 * Get the next tag that should be inserted from source
 * (in source order, skipping ones already in target)
 */
export function getNextTagToInsert(source: string, target: string): InlineTag | null {
  const missing = getMissingTags(source, target);
  return missing[0] || null;
}

/**
 * Insert a tag at a specific position in text
 */
export function insertTagAtPosition(text: string, tag: string, position: number): string {
  return text.slice(0, position) + tag + text.slice(position);
}

/**
 * Get tag statistics for a segment
 */
export interface TagStats {
  sourceCount: number;
  targetCount: number;
  missingCount: number;
  extraCount: number;
  isValid: boolean;
}

export function getTagStats(source: string, target: string): TagStats {
  const sourceTags = extractTags(source);
  const targetTags = extractTags(target);
  const missing = getMissingTags(source, target);
  const extra = getExtraTags(source, target);
  const { valid } = validateTagBalance(target);
  
  return {
    sourceCount: sourceTags.length,
    targetCount: targetTags.length,
    missingCount: missing.length,
    extraCount: extra.length,
    isValid: valid && missing.length === 0 && extra.length === 0,
  };
}
