/**
 * Git Events
 *
 * Simple event emitter for notifying components when git state changes.
 * Used to coordinate UI updates after git operations.
 */

const GIT_CHANGED_EVENT = 'housecat:git-changed';

/**
 * Notify that git state has changed (after commit, branch switch, etc.)
 * Components can listen for this to refresh their state.
 */
export function notifyGitChanged(): void {
  window.dispatchEvent(new CustomEvent(GIT_CHANGED_EVENT));
}

/**
 * Subscribe to git state changes
 * @returns Cleanup function to remove the listener
 */
export function onGitChanged(callback: () => void): () => void {
  window.addEventListener(GIT_CHANGED_EVENT, callback);
  return () => window.removeEventListener(GIT_CHANGED_EVENT, callback);
}
