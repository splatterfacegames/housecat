/**
 * Error helpers
 *
 * Tauri commands reject with plain strings, so `instanceof Error` misses the
 * detail the backend sent.
 */

export function errorMessage(err: unknown, fallback: string): string {
  if (err instanceof Error) return err.message;
  if (typeof err === 'string' && err.trim()) return err;
  return fallback;
}
