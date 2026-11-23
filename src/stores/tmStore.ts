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
import type { ApiInvokeOptions } from '../lib/api';

export interface TmMatchOwner {
  projectId: string;
  fileId: string;
  segmentId: string;
  selectionGeneration: number;
  selectionToken?: string | undefined;
  /** Token captured by a rendered/actionable surface for this exact lookup. */
  requestToken?: string | null | undefined;
  /** Match settings used by this lookup (part of request ownership). */
  matchThreshold?: number | undefined;
}

export interface TmMatchRequest extends TmMatchOwner {
  token: string;
  status: 'pending' | 'ready';
}

export interface TmMatchSourceOwner {
  projectId: string;
  fileId: string;
  segmentId: string;
}

/** A result is actionable only for the exact segment that requested it. */
export function isTmMatchOwnedBy(
  request: TmMatchRequest | null,
  owner: TmMatchOwner | null | undefined,
): boolean {
  return Boolean(
    request &&
      request.status === 'ready' &&
      owner &&
      request.projectId === owner.projectId &&
      request.fileId === owner.fileId &&
      request.segmentId === owner.segmentId &&
      request.selectionGeneration === owner.selectionGeneration &&
      (!owner.selectionToken || request.selectionToken === owner.selectionToken) &&
      (owner.matchThreshold === undefined || request.matchThreshold === owner.matchThreshold) &&
      typeof owner.requestToken === 'string' &&
      request.token === owner.requestToken,
  );
}

let nextMatchRequestToken = 0;
let tmListRequestToken = 0;
let concordanceRequestToken = 0;
let tmManagementRequestToken = 0;
let tmPendingOperations = 0;
// Successful durable mutations advance this separately from request freshness.
// A list begun during a pending mutation must not publish its older snapshot
// after that mutation has already reconciled the canonical list.
let tmDurableCompletionToken = 0;

interface TmState {
  // State
  tms: TranslationMemory[];
  currentMatches: TmMatch[];
  matchRequest: TmMatchRequest | null;
  selectedMatchIndex: number;  // Currently selected match (0-based)
  concordanceResults: TranslationUnit[];
  concordanceProjectId: string | null;
  concordanceSettingsKey: string | null;
  isLoading: boolean;
  isSearching: boolean;
  isMatchSearching: boolean;
  isConcordanceSearching: boolean;
  error: string | null;

  // Actions
  loadTms: (options?: { preserveExisting?: boolean; suppressError?: boolean }) => Promise<void>;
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
    precedingSource: string | undefined,
    followingSource: string | undefined,
    fuzzyThreshold: number | undefined,
    options: ApiInvokeOptions,
    owner: TmMatchOwner
  ) => Promise<void>;
  clearMatches: () => void;
  selectMatch: (index: number) => void;
  getSelectedMatch: () => TmMatch | null;
  
  // Concordance search
  concordanceSearch: (
    query: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[],
    projectId?: string,
    settingsKey?: string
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
  goToMatchSource: () => TmMatchSourceOwner | null;
  
  // Utility
  clearError: () => void;
}

export const useTmStore = create<TmState>()(
  devtools(
    (set, get) => ({
      // Initial state
      tms: [],
      currentMatches: [],
      matchRequest: null,
      selectedMatchIndex: 0,
      concordanceResults: [],
      concordanceProjectId: null,
      concordanceSettingsKey: null,
      isLoading: false,
      isSearching: false,
      isMatchSearching: false,
      isConcordanceSearching: false,
      error: null,

      // Load all TMs
      loadTms: async (options) => {
        tmPendingOperations += 1;
        const finish = () => {
          tmPendingOperations = Math.max(0, tmPendingOperations - 1);
          if (tmPendingOperations === 0) set({ isLoading: false });
        };
        const requestToken = ++tmListRequestToken;
        const durableCompletionToken = tmDurableCompletionToken;
        const existingTms = options?.preserveExisting ? get().tms : [];
        set(options?.suppressError ? { isLoading: true } : { isLoading: true, error: null });
        try {
          const tms = await tmApi.list();
          if (requestToken !== tmListRequestToken || durableCompletionToken !== tmDurableCompletionToken) { finish(); return; }
          const mergedTms = options?.preserveExisting
            ? [...tms, ...existingTms.filter(existing => !tms.some(tm => tm.id === existing.id))]
            : tms;
          set({ tms: mergedTms });
          finish();
        } catch (error) {
          if (requestToken !== tmListRequestToken || durableCompletionToken !== tmDurableCompletionToken) { finish(); return; }
          if (!options?.suppressError) {
            set({
              error: error instanceof Error ? error.message : 'Failed to load TMs',
            });
          }
          finish();
        }
      },

      // Create a new TM
      createTm: async (name, sourceLang, targetLang, tmType) => {
        tmPendingOperations += 1;
        const finish = () => {
          tmPendingOperations = Math.max(0, tmPendingOperations - 1);
          if (tmPendingOperations === 0) set({ isLoading: false });
        };
        const requestToken = ++tmManagementRequestToken;
        set({ isLoading: true, error: null });
        try {
          const tm = await tmApi.create(name, sourceLang, targetLang, tmType);
          tmDurableCompletionToken += 1;
          set((state) => ({
            tms: state.tms.some(item => item.id === tm.id)
              ? state.tms.map(item => item.id === tm.id ? tm : item)
              : [...state.tms, tm],
            ...(requestToken === tmManagementRequestToken ? { error: null } : {}),
          }));
          finish();
          return tm;
        } catch (error) {
          if (requestToken !== tmManagementRequestToken) { finish(); throw error; }
          set({
            error: error instanceof Error ? error.message : 'Failed to create TM',
          });
          finish();
          throw error;
        }
      },

      // Delete a TM
      deleteTm: async (id) => {
        tmPendingOperations += 1;
        const finish = () => {
          tmPendingOperations = Math.max(0, tmPendingOperations - 1);
          if (tmPendingOperations === 0) set({ isLoading: false });
        };
        const requestToken = ++tmManagementRequestToken;
        set({ isLoading: true, error: null });
        try {
          await tmApi.delete(id);
          tmDurableCompletionToken += 1;
          set((state) => ({
            tms: state.tms.filter((tm) => tm.id !== id),
            ...(requestToken === tmManagementRequestToken ? { error: null } : {}),
          }));
          finish();
        } catch (error) {
          if (requestToken !== tmManagementRequestToken) { finish(); return; }
          set({
            error: error instanceof Error ? error.message : 'Failed to delete TM',
          });
          finish();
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
      fuzzyThreshold,
      options,
      owner
      ) => {
        const token = `tm-match-${++nextMatchRequestToken}`;
        const request: TmMatchRequest = { ...owner, matchThreshold: fuzzyThreshold, requestToken: token, token, status: 'pending' };

        // Invalidate the prior result before yielding to the API. This keeps
        // navigation/filter replacement from displaying an actionable A
        // result while B is still being searched.
        set(state => ({ currentMatches: [], selectedMatchIndex: 0, matchRequest: request, isMatchSearching: false, isSearching: state.isConcordanceSearching, error: null }));

        if (!sourceText.trim()) {
          set(state => ({ matchRequest: null, isMatchSearching: false, isSearching: state.isConcordanceSearching }));
          return;
        }

        set({ isMatchSearching: true, isSearching: true, error: null });
        try {
          const matches = await tmApi.findMatches(
            sourceText,
            sourceLang,
            targetLang,
            tmIds,
            projectId,
            precedingSource,
            followingSource,
            fuzzyThreshold,
            options,
            // Voice-aware matching needs the segment; the owner already
            // carries it, so the editor gets it for free.
            owner.segmentId
          );
          const currentRequest = get().matchRequest;
          if (!currentRequest || currentRequest.token !== token) return;
          set(state => ({ currentMatches: matches, matchRequest: { ...request, status: 'ready' }, isMatchSearching: false, isSearching: state.isConcordanceSearching }));
        } catch (error) {
          const currentRequest = get().matchRequest;
          if (!currentRequest || currentRequest.token !== token) return;
          set(state => ({
            error: error instanceof Error ? error.message : 'Failed to find matches',
            currentMatches: [],
            isMatchSearching: false,
            isSearching: state.isConcordanceSearching,
          }));
        }
      },

      // Clear current matches
      clearMatches: () => {
        set(state => ({ currentMatches: [], selectedMatchIndex: 0, matchRequest: null, isMatchSearching: false, isSearching: state.isConcordanceSearching }));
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
      concordanceSearch: async (query, sourceLang, targetLang, tmIds, projectId, settingsKey) => {
        const requestToken = ++concordanceRequestToken;
        const requestProjectId = projectId ?? null;
        const requestSettingsKey = settingsKey ?? null;
        if (!query.trim()) {
          set(state => ({ concordanceResults: [], concordanceProjectId: null, concordanceSettingsKey: null, isConcordanceSearching: false, isSearching: state.isMatchSearching }));
          return;
        }

        set({ concordanceResults: [], concordanceProjectId: requestProjectId, concordanceSettingsKey: requestSettingsKey, isConcordanceSearching: true, isSearching: true, error: null });
        try {
          const results = await tmApi.concordanceSearch(
            query,
            sourceLang,
            targetLang,
            tmIds,
            50
          );
          if (requestToken !== concordanceRequestToken || get().concordanceProjectId !== requestProjectId || get().concordanceSettingsKey !== requestSettingsKey) return;
          set(state => ({ concordanceResults: results, concordanceProjectId: requestProjectId, concordanceSettingsKey: requestSettingsKey, isConcordanceSearching: false, isSearching: state.isMatchSearching }));
        } catch (error) {
          if (requestToken !== concordanceRequestToken || get().concordanceProjectId !== requestProjectId || get().concordanceSettingsKey !== requestSettingsKey) return;
          set(state => ({
            error: error instanceof Error ? error.message : 'Concordance search failed',
            isConcordanceSearching: false,
            isSearching: state.isMatchSearching,
          }));
        }
      },

      // Clear concordance results
      clearConcordance: () => {
        concordanceRequestToken += 1;
        set(state => ({ concordanceResults: [], concordanceProjectId: null, concordanceSettingsKey: null, isConcordanceSearching: false, isSearching: state.isMatchSearching }));
      },

      // Import TMX file
      importTmx: async (tmId, filePath) => {
        tmPendingOperations += 1;
        const finish = () => {
          tmPendingOperations = Math.max(0, tmPendingOperations - 1);
          if (tmPendingOperations === 0) set({ isLoading: false });
        };
        const requestToken = ++tmManagementRequestToken;
        const existingTm = get().tms.find(tm => tm.id === tmId);
        const durableEntryCount = (existingTm?.entry_count ?? 0);
        set({ isLoading: true, error: null });
        try {
          const count = await fileApi.importTmx(tmId, filePath);
          tmDurableCompletionToken += 1;
          // Refresh TM list to get updated entry count
          await get().loadTms({ preserveExisting: true, suppressError: true });
          // The import is durable even when a later management request has
          // taken the UI token. Reconcile the known row/count independently
          // of that token; only the import invocation may clear its error.
          set(state => {
            const importedCount = durableEntryCount + count;
            const found = state.tms.some(tm => tm.id === tmId);
            return {
              ...(requestToken === tmManagementRequestToken ? { error: null } : {}),
              // A successful list may be an older snapshot or omit the TM
              // entirely. Preserve the durable row/count instead of allowing
              // the refresh to erase the known import result.
              tms: found
                ? state.tms.map(tm => tm.id === tmId
                  ? { ...tm, entry_count: Math.max(tm.entry_count, importedCount) }
                  : tm)
                : existingTm
                  ? [...state.tms, { ...existingTm, entry_count: importedCount }]
                  : state.tms,
            };
          });
          finish();
          return count;
        } catch (error) {
          if (requestToken !== tmManagementRequestToken) { finish(); throw error; }
          set({
            error: error instanceof Error ? error.message : 'Failed to import TMX',
          });
          finish();
          throw error;
        }
      },

      // Export TMX file
      exportTmx: async (tmId, outputPath) => {
        tmPendingOperations += 1;
        const finish = () => {
          tmPendingOperations = Math.max(0, tmPendingOperations - 1);
          if (tmPendingOperations === 0) set({ isLoading: false });
        };
        const requestToken = ++tmManagementRequestToken;
        set({ isLoading: true, error: null });
        try {
          await fileApi.exportTmx(tmId, outputPath);
          if (requestToken !== tmManagementRequestToken) { finish(); return; }
          finish();
        } catch (error) {
          if (requestToken !== tmManagementRequestToken) { finish(); throw error; }
          set({
            error: error instanceof Error ? error.message : 'Failed to export TMX',
          });
          finish();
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
        tmPendingOperations += 1;
        const requestToken = ++tmManagementRequestToken;
        const finish = () => {
          tmPendingOperations = Math.max(0, tmPendingOperations - 1);
          if (tmPendingOperations === 0) set({ isLoading: false });
        };
        set({ isLoading: true, error: null });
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
          tmDurableCompletionToken += 1;
          // Update TM entry count
          set((state) => ({
            tms: state.tms.map((tm) =>
              tm.id === tmId
                ? { ...tm, entry_count: tm.entry_count + 1 }
                : tm
            ),
            ...(requestToken === tmManagementRequestToken ? { error: null } : {}),
          }));
          finish();
          return tu;
        } catch (error) {
          if (requestToken === tmManagementRequestToken) {
            set({ error: error instanceof Error ? error.message : 'Failed to add TU' });
          }
          finish();
          throw error;
        }
      },

      // Go to source of selected match
      // Returns the complete owner if available, null otherwise.
      goToMatchSource: () => {
        const { currentMatches, selectedMatchIndex, matchRequest } = get();
        const match = currentMatches[selectedMatchIndex];
        if (!match || !matchRequest || matchRequest.status !== 'ready') return null;
        
        // Internal project-TM rows may carry their complete source owner in
        // metadata. Do not infer file/project from the lookup request: a
        // result can refer to another source row (or an external TM).
        const properties = match.tu.metadata?.properties ?? {};
        const segmentId = properties.segment_id;
        const projectId = properties.project_id ?? properties.source_project_id;
        const fileId = properties.file_id ?? properties.source_file_id;
        if (segmentId && projectId && fileId) {
          return {
            projectId,
            fileId,
            segmentId,
          };
        }
        
        // For external TMs, we don't have segment reference
        // This would need backend support to track origin
        return null;
      },

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'tm-store' }
  )
);
