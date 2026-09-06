/**
 * Translation Memory Store
 * 
 * Manages TM state including matches, concordance results,
 * and TM management.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { TranslationMemory, TranslationUnit, TmMatch } from '../types';
import { tmApi, fileApi } from '../lib/api';
import { captureEditorContext, type EditorCommandContext } from '../lib/editorCommands';

interface TmState {
  // State
  tms: TranslationMemory[];
  currentMatches: TmMatch[];
  matchesContext: EditorCommandContext | null;
  selectedMatchIndex: number;  // Currently selected match (0-based)
  concordanceResults: TranslationUnit[];
  isLoading: boolean;
  isSearching: boolean;
  error: string | null;

  // Actions
  loadTms: () => Promise<void>;
  createTm: (
    name: string,
    sourceLang: string,
    targetLang: string,
    tmType: 'master' | 'project'
  ) => Promise<TranslationMemory>;
  deleteTm: (id: string) => Promise<void>;
  
  // TM lookup
  findMatches: (
    sourceText: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[],
    projectId: string,
    precedingSource?: string,
    followingSource?: string,
    segmentId?: string
  ) => Promise<void>;
  clearMatches: () => void;
  selectMatch: (index: number) => void;
  getSelectedMatch: () => TmMatch | null;
  
  // Concordance search
  concordanceSearch: (
    query: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[]
  ) => Promise<void>;
  clearConcordance: () => void;
  
  // TM import/export
  importTmx: (tmId: string, filePath: string) => Promise<number>;
  exportTmx: (tmId: string, outputPath: string) => Promise<void>;
  
  // Add TU
  addTu: (
    tmId: string,
    source: string,
    target: string,
    sourceLang: string,
    targetLang: string,
    contextPrev?: string,
    contextNext?: string,
    sourceFile?: string
  ) => Promise<TranslationUnit>;
  
  // Navigation
  goToMatchSource: () => string | null;  // Returns segment ID or null if not available
  
  // Utility
  clearError: () => void;
}

export const useTmStore = create<TmState>()(
  devtools(
    (set, get) => {
      // Clearing or replacing a search invalidates its outstanding response.
      // Match lookup and concordance have independent lifetimes.
      let matchRequest = 0;
      let concordanceRequest = 0;
      let findingMatches = false;
      let searchingConcordance = false;
      return ({
      // Initial state
      tms: [],
      currentMatches: [],
      matchesContext: null,
      selectedMatchIndex: 0,
      concordanceResults: [],
      isLoading: false,
      isSearching: false,
      error: null,

      // Load all TMs
      loadTms: async () => {
        set({ isLoading: true, error: null });
        try {
          const tms = await tmApi.list();
          set({ tms, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load TMs',
            isLoading: false,
          });
        }
      },

      // Create a new TM
      createTm: async (name, sourceLang, targetLang, tmType) => {
        set({ isLoading: true, error: null });
        try {
          const tm = await tmApi.create(name, sourceLang, targetLang, tmType);
          set((state) => ({
            tms: [...state.tms, tm],
            isLoading: false,
          }));
          return tm;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to create TM',
            isLoading: false,
          });
          throw error;
        }
      },

      // Delete a TM
      deleteTm: async (id) => {
        set({ isLoading: true, error: null });
        try {
          await tmApi.delete(id);
          set((state) => ({
            tms: state.tms.filter((tm) => tm.id !== id),
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to delete TM',
            isLoading: false,
          });
        }
      },

      // Find TM matches for a source text
      findMatches: async (
        sourceText,
        sourceLang,
        targetLang,
        tmIds,
        projectId,
        precedingSource,
        followingSource,
        segmentId
      ) => {
        if (!sourceText.trim()) {
          get().clearMatches();
          return;
        }

        const request = ++matchRequest;
        const context = { ...captureEditorContext(), projectId, ...(segmentId ? { segmentId } : {}) };
        findingMatches = true;
        set({ currentMatches: [], matchesContext: null, selectedMatchIndex: 0, isSearching: true, error: null });
        try {
          const matches = await tmApi.findMatches(
            sourceText,
            sourceLang,
            targetLang,
            tmIds,
            projectId,
            precedingSource,
            followingSource,
            undefined,
            segmentId
          );
          if (request !== matchRequest) return;
          findingMatches = false;
          set({ currentMatches: matches, matchesContext: context, isSearching: searchingConcordance });
        } catch (error) {
          if (request !== matchRequest) return;
          findingMatches = false;
          set({
            error: error instanceof Error ? error.message : 'Failed to find matches',
            isSearching: searchingConcordance,
          });
        }
      },

      // Clear current matches
      clearMatches: () => {
        ++matchRequest;
        findingMatches = false;
        set({ currentMatches: [], matchesContext: null, selectedMatchIndex: 0, isSearching: searchingConcordance });
      },

      // Select a match by index
      selectMatch: (index: number) => {
        const { currentMatches } = get();
        if (index >= 0 && index < currentMatches.length) {
          set({ selectedMatchIndex: index });
        }
      },

      // Get the currently selected match
      getSelectedMatch: () => {
        const { currentMatches, selectedMatchIndex } = get();
        return currentMatches[selectedMatchIndex] || null;
      },

      // Concordance search
      concordanceSearch: async (query, sourceLang, targetLang, tmIds) => {
        if (!query.trim()) {
          get().clearConcordance();
          return;
        }

        const request = ++concordanceRequest;
        searchingConcordance = true;
        set({ isSearching: true, error: null });
        try {
          const results = await tmApi.concordanceSearch(
            query,
            sourceLang,
            targetLang,
            tmIds,
            50
          );
          if (request !== concordanceRequest) return;
          searchingConcordance = false;
          set({ concordanceResults: results, isSearching: findingMatches });
        } catch (error) {
          if (request !== concordanceRequest) return;
          searchingConcordance = false;
          set({
            error: error instanceof Error ? error.message : 'Concordance search failed',
            isSearching: findingMatches,
          });
        }
      },

      // Clear concordance results
      clearConcordance: () => {
        ++concordanceRequest;
        searchingConcordance = false;
        set({ concordanceResults: [], isSearching: findingMatches });
      },

      // Import TMX file
      importTmx: async (tmId, filePath) => {
        set({ isLoading: true, error: null });
        try {
          const count = await fileApi.importTmx(tmId, filePath);
          // Refresh TM list to get updated entry count
          await get().loadTms();
          set({ isLoading: false });
          return count;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to import TMX',
            isLoading: false,
          });
          throw error;
        }
      },

      // Export TMX file
      exportTmx: async (tmId, outputPath) => {
        set({ isLoading: true, error: null });
        try {
          await fileApi.exportTmx(tmId, outputPath);
          set({ isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to export TMX',
            isLoading: false,
          });
          throw error;
        }
      },

      // Add a translation unit to a TM
      addTu: async (
        tmId,
        source,
        target,
        sourceLang,
        targetLang,
        contextPrev,
        contextNext,
        sourceFile
      ) => {
        try {
          const tu = await tmApi.addTu(
            tmId,
            source,
            target,
            sourceLang,
            targetLang,
            contextPrev,
            contextNext,
            sourceFile
          );
          // Update TM entry count
          set((state) => ({
            tms: state.tms.map((tm) =>
              tm.id === tmId
                ? { ...tm, entry_count: tm.entry_count + 1 }
                : tm
            ),
          }));
          return tu;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to add TU',
          });
          throw error;
        }
      },

      // Go to source of selected match
      // Returns segment ID if available, null otherwise
      goToMatchSource: () => {
        const { currentMatches, selectedMatchIndex } = get();
        const match = currentMatches[selectedMatchIndex];
        if (!match) return null;
        
        // Check if the TU has a segment_id in its metadata properties (internal project TM)
        const segmentId = match.tu.metadata?.properties?.segment_id;
        if (segmentId) {
          return segmentId;
        }
        
        // For external TMs, we don't have segment reference
        // This would need backend support to track origin
        return null;
      },

      // Clear error
      clearError: () => {
        set({ error: null });
      },
      });
    },
    { name: 'tm-store' }
  )
);
