/**
 * Tauri Plugin Wrappers
 *
 * Browser-safe wrappers for Tauri plugins that gracefully handle
 * running in a browser environment (for UI development).
 */

/**
 * Check if we're running inside Tauri's native window
 */
export const isTauri = (): boolean => {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
};

/**
 * Check if running in browser mode
 */
export const isBrowserMode = (): boolean => !isTauri();

/**
 * Guard the browser-mode substitutes, which exist for UI development only and
 * must never stand in for native behaviour in a shipped build.
 */
function requireDevBuild(feature: string): void {
  if (!import.meta.env.DEV) {
    throw new Error(`${feature} require the desktop app.`);
  }
}

// =============================================================================
// Event API Wrappers
// =============================================================================

type UnlistenFn = () => void;

/**
 * Browser-safe event listener
 */
export async function listen<T>(
  event: string,
  handler: (event: { payload: T }) => void
): Promise<UnlistenFn> {
  if (!isTauri()) {
    console.warn(`[Browser Mode] Event listener "${event}" not available`);
    // Return a no-op unlisten function
    return () => {};
  }

  const { listen: tauriListen } = await import('@tauri-apps/api/event');
  return tauriListen(event, handler);
}

// =============================================================================
// Dialog Plugin Wrappers
// =============================================================================

interface OpenDialogOptions {
  multiple?: boolean;
  directory?: boolean;
  title?: string;
  filters?: Array<{ name: string; extensions: string[] }>;
}

interface SaveDialogOptions {
  title?: string;
  defaultPath?: string;
  filters?: Array<{ name: string; extensions: string[] }>;
}

/**
 * Browser-safe file open dialog
 */
export async function openDialog(options?: OpenDialogOptions): Promise<string | string[] | null> {
  if (!isTauri()) {
    requireDevBuild('File dialogs');
    // In browser mode, show a prompt with a fake path for testing
    const mockPath = window.prompt(
      `[Browser Mode] Enter a mock file path:\n\n` +
      `(In the desktop app, this would open a native file picker)\n\n` +
      `Options: ${JSON.stringify(options, null, 2)}`,
      options?.directory ? 'C:\\Projects\\MyProject' : 'C:\\Files\\example.xliff'
    );
    return mockPath || null;
  }

  const { open } = await import('@tauri-apps/plugin-dialog');
  return open(options);
}

/**
 * Browser-safe file save dialog
 */
export async function saveDialog(options?: SaveDialogOptions): Promise<string | null> {
  if (!isTauri()) {
    requireDevBuild('File dialogs');
    const mockPath = window.prompt(
      `[Browser Mode] Enter a mock save path:\n\n` +
      `(In the desktop app, this would open a native save dialog)\n\n` +
      `Default: ${options?.defaultPath || 'output.txt'}`,
      options?.defaultPath || 'C:\\Output\\translated.xliff'
    );
    return mockPath || null;
  }

  const { save } = await import('@tauri-apps/plugin-dialog');
  return save(options);
}

/** Check a native path before deriving a restore destination. */
export async function pathExists(path: string): Promise<boolean> {
  if (!isTauri()) return false;
  const { exists } = await import('@tauri-apps/plugin-fs');
  return exists(path);
}

/** Open the desktop log directory so a user can attach diagnostics. */
export async function openLogsDirectory(): Promise<void> {
  if (!isTauri()) {
    requireDevBuild('Opening application logs');
    return;
  }
  const { invoke } = await import('./api');
  await invoke<void>('open_logs_directory', undefined, {
    notification: 'silent',
    operation: 'open-logs-directory',
  });
}
