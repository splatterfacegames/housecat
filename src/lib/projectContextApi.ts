/**
 * Project Context API
 *
 * API bindings for project context management.
 * Project context is stored per-project in the .housecat directory.
 */

import type { ProjectContext } from '../types/projectContext';
import { DEFAULT_PROJECT_CONTEXT } from '../types/projectContext';

// =============================================================================
// Tauri Detection & Safe Invoke
// =============================================================================

const isTauri = (): boolean => {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
};

let tauriInvoke: typeof import('@tauri-apps/api/core').invoke | null = null;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!tauriInvoke) {
    const tauri = await import('@tauri-apps/api/core');
    tauriInvoke = tauri.invoke;
  }
  return tauriInvoke<T>(cmd, args);
}

// =============================================================================
// Project Context API
// =============================================================================

export const projectContextApi = {
  /**
   * Get the project context for a project
   */
  getContext: async (projectId: string): Promise<ProjectContext> => {
    if (isTauri()) {
      return invoke<ProjectContext>('get_project_context', { projectId });
    }
    // Return default for browser mode
    return DEFAULT_PROJECT_CONTEXT;
  },

  /**
   * Save/update the project context
   */
  saveContext: async (projectId: string, context: ProjectContext): Promise<void> => {
    if (isTauri()) {
      return invoke('save_project_context', { projectId, context });
    }
    // No-op in browser mode
    console.log('[Browser] Would save project context:', context);
  },

  /**
   * Get the formatted context string for prompt injection
   */
  getContextForPrompt: async (projectId: string): Promise<string> => {
    if (isTauri()) {
      return invoke<string>('get_project_context_for_prompt', { projectId });
    }
    // Return empty string in browser mode
    return '';
  },
};

export default projectContextApi;
