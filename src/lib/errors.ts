/**
 * Error helpers
 *
 * Tauri commands reject with plain strings, so `instanceof Error` misses the
 * detail the backend sent.
 */

export function errorMessage(err: unknown, fallback: string): string {
  if (err instanceof Error) return err.message;
  if (typeof err === 'string' && err.trim()) return err;
  if (err && typeof err === 'object' && 'message' in err) {
    const message = (err as { message?: unknown }).message;
    if (typeof message === 'string' && message.trim()) return message;
  }
  return fallback;
}

export function backendErrorMessage(err: unknown): string {
  return errorMessage(err, 'The backend command failed. Check the logs for details.');
}
