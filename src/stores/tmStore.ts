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

interface TmState {
  // State
  tms: TranslationMemory[];
  currentMatches: TmMatch[];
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
    followingSource?: string
  ) => Promise<void>;
  clearMatches: () => void;
  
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
    contextNext?: string
  ) => Promise<TranslationUnit>;
  
  // Utility
  clearError: () => void;
}

export const useTmStore = create<TmState>()(
  devtools(
    (set, get) => ({
      // Initial state
      tms: [],
      currentMatches: [],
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
        followingSource
      ) => {
        if (!sourceText.trim()) {
          set({ currentMatches: [] });
          return;
        }

        set({ isSearching: true, error: null });
        try {
          const matches = await tmApi.findMatches(
            sourceText,
            sourceLang,
            targetLang,
            tmIds,
            projectId,
            precedingSource,
            followingSource
          );
          set({ currentMatches: matches, isSearching: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to find matches',
            isSearching: false,
          });
        }
      },

      // Clear current matches
      clearMatches: () => {
        set({ currentMatches: [] });
      },

      // Concordance search
      concordanceSearch: async (query, sourceLang, targetLang, tmIds) => {
        if (!query.trim()) {
          set({ concordanceResults: [] });
          return;
        }

        set({ isSearching: true, error: null });
        try {
          const results = await tmApi.concordanceSearch(
            query,
            sourceLang,
            targetLang,
            tmIds,
            50
          );
          set({ concordanceResults: results, isSearching: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Concordance search failed',
            isSearching: false,
          });
        }
      },

      // Clear concordance results
      clearConcordance: () => {
        set({ concordanceResults: [] });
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
        contextNext
      ) => {
        try {
          const tu = await tmApi.addTu(
            tmId,
            source,
            target,
            sourceLang,
            targetLang,
            contextPrev,
            contextNext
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

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'tm-store' }
  )
);
