import type { KeyboardEvent as ReactKeyboardEvent } from 'react';

/**
 * True while an IME is composing text.
 *
 * A Windows/macOS IME commits the active candidate with Enter and picks one
 * with Space, so a handler that acts on those keys mid-composition both
 * swallows the commit and fires against half-composed text — searching for
 * `にほん` instead of `日本語`, or saving it as a glossary term. Chromium sets
 * `isComposing`; `keyCode === 229` covers engines that only set the legacy
 * code. Composition-aware handlers must return early on this.
 */
export function isComposing(event: KeyboardEvent | ReactKeyboardEvent): boolean {
  const native = 'nativeEvent' in event ? event.nativeEvent : event;
  return native.isComposing || native.keyCode === 229;
}
