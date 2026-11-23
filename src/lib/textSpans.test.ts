import { describe, expect, it } from 'vitest';
import { byteToUtf16Index, utf16Span } from './textSpans';

/** The Rust side emits UTF-8 byte offsets; this is where they stop being bytes. */
function convert(text: string, start: number, end: number) {
  return utf16Span({ start, end }, byteToUtf16Index(text));
}

/** The byte offsets a correct UTF-8 encoder produces, for the test's own sake. */
function byteOffsetOf(text: string, utf16Index: number): number {
  return new TextEncoder().encode(text.slice(0, utf16Index)).length;
}

describe('byte spans to UTF-16 offsets', () => {
  it('is the identity for ASCII', () => {
    expect(convert('the cat sleeps', 4, 7)).toEqual({ start: 4, end: 7 });
  });

  it('converts a span after astral-plane text, which costs two UTF-16 units', () => {
    // Each emoji is 4 UTF-8 bytes and 2 UTF-16 code units, so byte and UTF-16
    // offsets diverge in opposite directions from the code-point count.
    const text = '🐱🐱 cat';
    const start = byteOffsetOf(text, text.indexOf('cat'));
    expect(start).toBe(9);
    expect(convert(text, start, start + 3)).toEqual({ start: 5, end: 8 });
  });

  it('spans an astral-plane grapheme itself', () => {
    const text = 'a🐱b';
    expect(convert(text, 1, 5)).toEqual({ start: 1, end: 3 });
  });

  it('keeps a combining mark inside the span the recognizer emitted', () => {
    // "Cafe" + U+0301. The recognizer reports the whole grapheme, so the
    // UTF-16 span must cover the base letter and its mark.
    const text = 'Café noir';
    expect(convert(text, 0, 6)).toEqual({ start: 0, end: 5 });
    // The following space is where the term ends.
    expect(text.slice(0, 5)).toBe('Café');
  });

  it('converts a span that follows combining marks', () => {
    const text = 'á̀ cat';
    const start = byteOffsetOf(text, text.indexOf('cat'));
    expect(start).toBe(6);
    expect(convert(text, start, start + 3)).toEqual({ start: 4, end: 7 });
  });

  it('rejects an offset that is not a scalar boundary rather than casting it', () => {
    // 2 is the middle of the 4-byte emoji.
    expect(convert('🐱cat', 2, 5)).toBeNull();
    expect(convert('Café', 5, 6)).toBeNull();
  });

  it('rejects an inverted span', () => {
    expect(convert('the cat', 7, 4)).toBeNull();
  });

  it('accepts the end of the string as a boundary', () => {
    const text = '猫です';
    expect(convert(text, 0, 9)).toEqual({ start: 0, end: 3 });
    expect(convert(text, 0, 3)).toEqual({ start: 0, end: 1 });
  });

  it('agrees with TextEncoder over a mixed corpus', () => {
    const corpus = ['plain', '猫APIを使う', '🐱 á ß', 'Zoë 𝄞 fin'];
    for (const text of corpus) {
      const index = byteToUtf16Index(text);
      for (let i = 0; i <= text.length; i += 1) {
        // Skip low surrogates: they are not scalar boundaries.
        const code = text.charCodeAt(i);
        if (code >= 0xdc00 && code <= 0xdfff) continue;
        const bytes = byteOffsetOf(text, i);
        expect(utf16Span({ start: bytes, end: bytes }, index)).toEqual({
          start: i,
          end: i,
        });
      }
    }
  });
});
