/**
 * Revision API bindings for HouseCat
 *
 * Provides access to segment revision history and diff functionality.
 * In browser mode, returns mock data for UI testing.
 */

import type { SegmentRevision, RevisionDiff, RevisionSourceType } from '../types';

// =============================================================================
// Tauri Detection & Safe Invoke
// =============================================================================

/**
 * Check if we're running inside Tauri's native window
 */
const isTauri = (): boolean => {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
};

/**
 * Lazily imported invoke function (only loads when actually in Tauri)
 */
let tauriInvoke: typeof import('@tauri-apps/api/core').invoke | null = null;

/**
 * Invoke Tauri command (only used when in Tauri mode)
 */
async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!tauriInvoke) {
    const tauri = await import('@tauri-apps/api/core');
    tauriInvoke = tauri.invoke;
  }
  return tauriInvoke<T>(cmd, args);
}

/**
 * Simulate network delay for realistic mock behavior
 */
const delay = (ms: number = 100) => new Promise(resolve => setTimeout(resolve, ms));

// =============================================================================
// Mock Data
// =============================================================================

const mockRevisions: SegmentRevision[] = [
  {
    id: 'rev-5',
    segmentId: 'mock-segment-1',
    version: 5,
    targetText: 'Bienvenue dans notre application!',
    sourceType: 'refinement',
    notes: 'Added exclamation mark for emphasis',
    createdAt: new Date(Date.now() - 1000 * 60 * 5).toISOString(),
    createdBy: 'Translator',
  },
  {
    id: 'rev-4',
    segmentId: 'mock-segment-1',
    version: 4,
    targetText: 'Bienvenue dans notre application',
    sourceType: 'human',
    createdAt: new Date(Date.now() - 1000 * 60 * 30).toISOString(),
    createdBy: 'Translator',
  },
  {
    id: 'rev-3',
    segmentId: 'mock-segment-1',
    version: 3,
    targetText: 'Bienvenue sur notre application',
    sourceType: 'mt',
    characterCardId: 'card-1',
    characterCardName: 'Professional French',
    createdAt: new Date(Date.now() - 1000 * 60 * 60).toISOString(),
    createdBy: 'System',
  },
  {
    id: 'rev-2',
    segmentId: 'mock-segment-1',
    version: 2,
    targetText: 'Bienvenue a notre application',
    sourceType: 'tm',
    createdAt: new Date(Date.now() - 1000 * 60 * 60 * 2).toISOString(),
    createdBy: 'System',
  },
  {
    id: 'rev-1',
    segmentId: 'mock-segment-1',
    version: 1,
    targetText: 'Welcome to our application',
    sourceType: 'propagation',
    notes: 'Initial propagation from identical segment',
    createdAt: new Date(Date.now() - 1000 * 60 * 60 * 24).toISOString(),
    createdBy: 'System',
  },
];

// =============================================================================
// Revision API
// =============================================================================

export const revisionApi = {
  /**
   * Get revision history for a segment
   * Returns revisions in reverse chronological order (newest first)
   */
  getSegmentHistory: async (segmentId: string): Promise<SegmentRevision[]> => {
    if (isTauri()) {
      return invoke('get_segment_history', { segmentId });
    }
    await delay(150);
    // Return mock data with updated segment ID
    return mockRevisions.map(rev => ({
      ...rev,
      segmentId,
    }));
  },

  /**
   * Get diff between two revisions
   */
  getRevisionDiff: async (revisionIdA: string, revisionIdB: string): Promise<RevisionDiff> => {
    if (isTauri()) {
      return invoke('get_revision_diff', { revisionIdA, revisionIdB });
    }
    await delay(100);

    // Find the revisions for mock diff
    const revA = mockRevisions.find(r => r.id === revisionIdA);
    const revB = mockRevisions.find(r => r.id === revisionIdB);

    if (!revA || !revB) {
      return {
        additions: [],
        deletions: [],
        unified: '',
      };
    }

    // Simple mock diff
    const textA = revA.targetText;
    const textB = revB.targetText;

    // Very basic diff for mock purposes
    const wordsA = textA.split(' ');
    const wordsB = textB.split(' ');

    const additions: string[] = [];
    const deletions: string[] = [];

    // Find words in B but not in A (additions)
    for (const word of wordsB) {
      if (!wordsA.includes(word)) {
        additions.push(word);
      }
    }

    // Find words in A but not in B (deletions)
    for (const word of wordsA) {
      if (!wordsB.includes(word)) {
        deletions.push(word);
      }
    }

    // Create unified diff format
    const unified = [
      `--- Revision ${revA.version}`,
      `+++ Revision ${revB.version}`,
      `@@ -1 +1 @@`,
      `-${textA}`,
      `+${textB}`,
    ].join('\n');

    return {
      additions,
      deletions,
      unified,
    };
  },

  /**
   * Create a new revision for a segment
   * This is typically called automatically when target is saved
   */
  createRevision: async (
    segmentId: string,
    targetText: string,
    sourceType: RevisionSourceType,
    options?: {
      characterCardId?: string;
      characterCardName?: string;
      promptId?: string;
      notes?: string;
    }
  ): Promise<SegmentRevision> => {
    if (isTauri()) {
      return invoke('create_segment_revision', {
        segmentId,
        targetText,
        sourceType,
        ...options,
      });
    }
    await delay(50);

    // Mock: create a new revision
    const newRevision: SegmentRevision = {
      id: `rev-${Math.random().toString(36).substring(2, 10)}`,
      segmentId,
      version: mockRevisions.length + 1,
      targetText,
      sourceType,
      createdAt: new Date().toISOString(),
      createdBy: 'Translator',
    };

    // Only add optional properties if they are defined
    if (options?.characterCardId) {
      newRevision.characterCardId = options.characterCardId;
    }
    if (options?.characterCardName) {
      newRevision.characterCardName = options.characterCardName;
    }
    if (options?.promptId) {
      newRevision.promptId = options.promptId;
    }
    if (options?.notes) {
      newRevision.notes = options.notes;
    }

    return newRevision;
  },

  /**
   * Restore a segment to a previous revision
   */
  restoreRevision: async (segmentId: string, revisionId: string): Promise<SegmentRevision> => {
    if (isTauri()) {
      return invoke('restore_segment_revision', { segmentId, revisionId });
    }
    await delay(100);

    const revision = mockRevisions.find(r => r.id === revisionId);
    if (!revision) {
      throw new Error(`Revision ${revisionId} not found`);
    }

    // Create a new revision based on the restored one
    const restoredRevision: SegmentRevision = {
      id: `rev-${Math.random().toString(36).substring(2, 10)}`,
      segmentId,
      version: mockRevisions.length + 1,
      targetText: revision.targetText,
      sourceType: 'human',
      notes: `Restored from revision ${revision.version}`,
      createdAt: new Date().toISOString(),
      createdBy: 'Translator',
    };

    return restoredRevision;
  },
};

export default revisionApi;
