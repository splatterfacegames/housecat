/**
 * History Store
 *
 * Manages segment revision history state for the history panel.
 * Tracks selected revisions and diff comparisons.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { SegmentRevision, RevisionDiff } from '../types';
import { revisionApi } from '../lib/revisionApi';

interface HistoryState {
  // State
  /** Currently loaded segment's history */
  selectedSegmentHistory: SegmentRevision[];
  /** ID of the segment whose history is loaded */
  currentSegmentId: string | null;
  /** Whether history is currently loading */
  isLoading: boolean;
  /** Error message if loading failed */
  error: string | null;

  // Selected revisions for comparison
  /** First revision selected for diff comparison */
  selectedRevisionA: SegmentRevision | null;
  /** Second revision selected for diff comparison */
  selectedRevisionB: SegmentRevision | null;
  /** Computed diff between selected revisions */
  revisionDiff: RevisionDiff | null;
  /** Whether diff is loading */
  isDiffLoading: boolean;

  // Panel state
  /** Whether the history panel is open */
  isPanelOpen: boolean;
  /** The revision being viewed in detail */
  viewingRevision: SegmentRevision | null;

  // Actions
  loadHistory: (segmentId: string) => Promise<void>;
  clearHistory: () => void;
  openPanel: (segmentId: string) => Promise<void>;
  closePanel: () => void;
  selectRevisionForDiff: (revision: SegmentRevision, slot: 'A' | 'B') => void;
  clearDiffSelection: () => void;
  computeDiff: () => Promise<void>;
  viewRevisionDetail: (revision: SegmentRevision | null) => void;
  restoreRevision: (revisionId: string) => Promise<SegmentRevision | null>;
}

export const useHistoryStore = create<HistoryState>()(
  devtools(
    (set, get) => ({
      // Initial state
      selectedSegmentHistory: [],
      currentSegmentId: null,
      isLoading: false,
      error: null,
      selectedRevisionA: null,
      selectedRevisionB: null,
      revisionDiff: null,
      isDiffLoading: false,
      isPanelOpen: false,
      viewingRevision: null,

      // Load revision history for a segment
      loadHistory: async (segmentId: string) => {
        set({ isLoading: true, error: null, currentSegmentId: segmentId });
        try {
          const history = await revisionApi.getSegmentHistory(segmentId);
          set({
            selectedSegmentHistory: history,
            isLoading: false,
            // Clear diff selection when loading new history
            selectedRevisionA: null,
            selectedRevisionB: null,
            revisionDiff: null,
            viewingRevision: null,
          });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load history',
            isLoading: false,
            selectedSegmentHistory: [],
          });
        }
      },

      // Clear all history state
      clearHistory: () => {
        set({
          selectedSegmentHistory: [],
          currentSegmentId: null,
          isLoading: false,
          error: null,
          selectedRevisionA: null,
          selectedRevisionB: null,
          revisionDiff: null,
          viewingRevision: null,
        });
      },

      // Open the history panel for a segment
      openPanel: async (segmentId: string) => {
        set({ isPanelOpen: true });
        await get().loadHistory(segmentId);
      },

      // Close the history panel
      closePanel: () => {
        set({ isPanelOpen: false });
      },

      // Select a revision for diff comparison
      selectRevisionForDiff: (revision: SegmentRevision, slot: 'A' | 'B') => {
        if (slot === 'A') {
          set({ selectedRevisionA: revision });
        } else {
          set({ selectedRevisionB: revision });
        }

        // Auto-compute diff if both are selected
        const state = get();
        const newA = slot === 'A' ? revision : state.selectedRevisionA;
        const newB = slot === 'B' ? revision : state.selectedRevisionB;

        if (newA && newB && newA.id !== newB.id) {
          get().computeDiff();
        }
      },

      // Clear diff selection
      clearDiffSelection: () => {
        set({
          selectedRevisionA: null,
          selectedRevisionB: null,
          revisionDiff: null,
        });
      },

      // Compute diff between selected revisions
      computeDiff: async () => {
        const { selectedRevisionA, selectedRevisionB } = get();
        if (!selectedRevisionA || !selectedRevisionB) {
          set({ revisionDiff: null });
          return;
        }

        set({ isDiffLoading: true });
        try {
          const diff = await revisionApi.getRevisionDiff(
            selectedRevisionA.id,
            selectedRevisionB.id
          );
          set({ revisionDiff: diff, isDiffLoading: false });
        } catch (error) {
          console.error('Failed to compute diff:', error);
          set({ revisionDiff: null, isDiffLoading: false });
        }
      },

      // View a revision's full details
      viewRevisionDetail: (revision: SegmentRevision | null) => {
        set({ viewingRevision: revision });
      },

      // Restore a segment to a previous revision
      restoreRevision: async (revisionId: string) => {
        const { currentSegmentId } = get();
        if (!currentSegmentId) return null;

        try {
          const newRevision = await revisionApi.restoreRevision(currentSegmentId, revisionId);
          // Reload history to show the new revision
          await get().loadHistory(currentSegmentId);
          return newRevision;
        } catch (error) {
          console.error('Failed to restore revision:', error);
          set({
            error: error instanceof Error ? error.message : 'Failed to restore revision',
          });
          return null;
        }
      },
    }),
    { name: 'history-store' }
  )
);
