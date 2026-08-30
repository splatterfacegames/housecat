/**
 * Vitest setup: jsdom omits a few layout APIs the app relies on.
 */

if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = () => {};
}
