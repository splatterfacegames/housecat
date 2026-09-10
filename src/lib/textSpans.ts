/**
 * UTF-8 byte spans to UTF-16 offsets, converted once at the IPC boundary.
 *
 * The Rust recognizer emits half-open UTF-8 byte spans into the original text.
 * JavaScript strings are indexed in UTF-16 code units. This module is the only
 * place that translation happens: a component that re-derives offsets while
 * rendering has reintroduced the divergence L05-03 removed.
 *
 * A byte offset that does not land on a scalar boundary is rejected, never
 * cast — a wrong span silently highlights the wrong characters.
 */

export interface ByteSpan {
  start: number;
  end: number;
}

export interface Utf16Span {
  start: number;
  end: number;
}

function utf8Length(codePoint: number): number {
  if (codePoint < 0x80) return 1;
  if (codePoint < 0x800) return 2;
  if (codePoint < 0x10000) return 3;
  return 4;
}

/**
 * Build a byte-offset to UTF-16-index lookup for one string.
 *
 * Walking the string once per response is what keeps the conversion off the
 * render path. Only scalar start offsets (and the end of the string) are
 * present; anything else is an invalid span boundary.
 */
export function byteToUtf16Index(text: string): Map<number, number> {
  const index = new Map<number, number>();
  let byteOffset = 0;
  let utf16Offset = 0;
  for (const character of text) {
    index.set(byteOffset, utf16Offset);
    const codePoint = character.codePointAt(0) ?? 0;
    byteOffset += utf8Length(codePoint);
    utf16Offset += character.length;
  }
  index.set(byteOffset, utf16Offset);
  return index;
}

/**
 * Convert one half-open UTF-8 byte span into UTF-16 offsets.
 *
 * Returns null when either endpoint is not a scalar boundary or the span is
 * inverted, so a caller can drop the hit rather than render a wrong one.
 */
export function utf16Span(
  span: ByteSpan,
  index: Map<number, number>
): Utf16Span | null {
  const start = index.get(span.start);
  const end = index.get(span.end);
  if (start === undefined || end === undefined || start > end) return null;
  return { start, end };
}
