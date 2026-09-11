/**
 * Glossary Store
 *
 * Manages glossaries and their entries.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { Glossary, GlossaryEntry } from '../types';
import { glossaryApi } from '../lib/api';

interface GlossaryState {
  glossaries: Glossary[];
  entries: GlossaryEntry[];
  selectedGlossaryId: string | null;
  /** Monotonic generation for glossary content that can affect MT matches. */
  contentRevision: number;
  isLoading: boolean;
  error: string | null;

  loadGlossaries: () => Promise<void>;
  createGlossary: (
    name: string,
    sourceLang: string,
    targetLang: string
  ) => Promise<Glossary>;
  deleteGlossary: (id: string) => Promise<void>;
  selectGlossary: (id: string | null) => Promise<void>;
  addEntry: (sourceTerm: string, targetTerm: string) => Promise<void>;
  addEntryToGlossary: (
    glossaryId: string,
    sourceTerm: string,
    targetTerm: string
  ) => Promise<GlossaryEntry>;
  updateEntry: (entry: GlossaryEntry) => Promise<void>;
  deleteEntry: (id: string) => Promise<void>;
  importEntries: (entries: GlossaryEntry[]) => Promise<void>;
  /** Import a local TBX file into a glossary; returns the entries inserted. */
  importTbx: (glossaryId: string, filePath: string) => Promise<number>;
  /** Export a glossary to a local TBX file. */
  exportTbx: (glossaryId: string, outputPath: string) => Promise<void>;
}

let glossaryListRequestToken = 0;
let glossaryEntriesRequestToken = 0;

function nextContentRevision(set: (updater: (state: GlossaryState) => Partial<GlossaryState>) => void) {
  set((state) => ({ contentRevision: state.contentRevision + 1 }));
}

function mergeImportedEntries(
  set: (updater: (state: GlossaryState) => Partial<GlossaryState>) => void,
  importedEntries: GlossaryEntry[]
): boolean {
  if (importedEntries.length === 0) return false;
  set((state) => {
    const existingIds = new Set(state.entries.map((entry) => entry.id));
    const importedById = new Map(importedEntries.map((entry) => [entry.id, entry]));
    const importedIds = new Set(importedById.keys());
    const nextEntries = [
      ...state.entries.filter((entry) => !importedIds.has(entry.id)),
      ...Array.from(importedById.values()).filter((entry) => entry.glossary_id === state.selectedGlossaryId),
    ];
    const counts = new Map<string, number>();
    for (const entry of importedById.values()) {
      if (!existingIds.has(entry.id)) {
        counts.set(entry.glossary_id, (counts.get(entry.glossary_id) ?? 0) + 1);
      }
    }
    return {
      entries: nextEntries,
      glossaries: state.glossaries.map((glossary) => {
        const importedCount = counts.get(glossary.id);
        return importedCount === undefined
          ? glossary
          : { ...glossary, entry_count: glossary.entry_count + importedCount };
      }),
    };
  });
  return true;
}

function committedEntriesFromImportError(error: unknown): GlossaryEntry[] {
  if (!error || typeof error !== 'object') return [];
  const committedEntries = (error as { committedEntries?: unknown }).committedEntries;
  if (!Array.isArray(committedEntries)) return [];
  return committedEntries.filter((entry): entry is GlossaryEntry => {
    if (!entry || typeof entry !== 'object') return false;
    const candidate = entry as { id?: unknown; glossary_id?: unknown };
    return typeof candidate.id === 'string' && typeof candidate.glossary_id === 'string';
  });
}

export const useGlossaryStore = create<GlossaryState>()(
  devtools(
    (set, get) => ({
      glossaries: [],
      entries: [],
      selectedGlossaryId: null,
      contentRevision: 0,
      isLoading: false,
      error: null,

      loadGlossaries: async () => {
        const requestToken = ++glossaryListRequestToken;
        set({ isLoading: true, error: null });
        try {
          const glossaries = await glossaryApi.list();
          if (requestToken !== glossaryListRequestToken) return;
          set({ glossaries, isLoading: false });
        } catch (error) {
          if (requestToken !== glossaryListRequestToken) return;
          set({ error: String(error), isLoading: false });
        }
      },

      createGlossary: async (name, sourceLang, targetLang) => {
        set({ isLoading: true, error: null });
        try {
          const glossary = await glossaryApi.create(name, sourceLang, targetLang);
          set((state) => ({
            glossaries: [...state.glossaries, glossary],
            isLoading: false,
          }));
          return glossary;
        } catch (error) {
          set({ error: String(error), isLoading: false });
          throw error;
        }
      },

      deleteGlossary: async (id) => {
        try {
          await glossaryApi.delete(id);
          set((state) => ({
            glossaries: state.glossaries.filter((g) => g.id !== id),
            selectedGlossaryId:
              state.selectedGlossaryId === id ? null : state.selectedGlossaryId,
            entries: state.selectedGlossaryId === id ? [] : state.entries,
          }));
          nextContentRevision(set);
        } catch (error) {
          set({ error: String(error) });
        }
      },

      selectGlossary: async (id) => {
        const requestToken = ++glossaryEntriesRequestToken;
        set({ selectedGlossaryId: id, entries: [] });
        if (!id) return;
        try {
          const entries = await glossaryApi.listEntries(id);
          if (requestToken === glossaryEntriesRequestToken && get().selectedGlossaryId === id) set({ entries });
        } catch (error) {
          if (requestToken === glossaryEntriesRequestToken && get().selectedGlossaryId === id) set({ error: String(error) });
        }
      },

      addEntryToGlossary: async (glossaryId, sourceTerm, targetTerm) => {
        try {
          const entry = await glossaryApi.addEntry(
            glossaryId,
            sourceTerm,
            targetTerm
          );
          set((state) => ({
            // A mutation may finish after the user selected another
            // glossary. Only the selected glossary owns the visible entries;
            // never leak a durable row into the wrong list.
            entries: state.selectedGlossaryId === glossaryId && entry.glossary_id === glossaryId
              ? [...state.entries, entry]
              : state.entries,
            glossaries: state.glossaries.map((g) =>
              g.id === glossaryId
                ? { ...g, entry_count: g.entry_count + 1 }
                : g
            ),
          }));
          nextContentRevision(set);
          return entry;
        } catch (error) {
          set({ error: String(error) });
          throw error;
        }
      },

      addEntry: async (sourceTerm, targetTerm) => {
        const { selectedGlossaryId } = get();
        if (!selectedGlossaryId) return;
        try {
          await get().addEntryToGlossary(selectedGlossaryId, sourceTerm, targetTerm);
        } catch {
          // The mutation action has already recorded the failure in the store.
        }
      },

      updateEntry: async (entry) => {
        try {
          await glossaryApi.updateEntry(entry);
          set((state) => ({
            entries: state.entries.map((current) =>
              current.id === entry.id ? entry : current
            ),
          }));
          nextContentRevision(set);
        } catch (error) {
          set({ error: String(error) });
          throw error;
        }
      },

      deleteEntry: async (id) => {
        try {
          const existingEntry = get().entries.find((entry) => entry.id === id);
          await glossaryApi.deleteEntry(id);
          set((state) => ({
            entries: state.entries.filter((e) => e.id !== id),
            glossaries: state.glossaries.map((g) =>
              g.id === existingEntry?.glossary_id
                ? { ...g, entry_count: Math.max(0, g.entry_count - 1) }
                : g
            ),
          }));
          nextContentRevision(set);
        } catch (error) {
          set({ error: String(error) });
        }
      },

      importEntries: async (entries) => {
        if (entries.length === 0) return;
        try {
          const importedEntries = await glossaryApi.importEntries(entries);
          const resolvedEntries = importedEntries ?? entries;
          if (mergeImportedEntries(set, resolvedEntries)) {
            nextContentRevision(set);
          }
        } catch (error) {
          // Native CRUD import can reject after a committed prefix. Make that
          // durable change visible before rethrowing so MT ownership observes
          // the new revision even though the overall import failed.
          const committedEntries = committedEntriesFromImportError(error);
          if (mergeImportedEntries(set, committedEntries)) {
            nextContentRevision(set);
          }
          set({ error: String(error) });
          throw error;
        }
      },

      importTbx: async (glossaryId, filePath) => {
        set({ error: null });
        try {
          const imported = await glossaryApi.importTbx(glossaryId, filePath);
          // The native import lands in one transaction; resync the list count
          // and, when the glossary is on screen, its entries.
          const glossaries = await glossaryApi.list();
          set({ glossaries });
          if (get().selectedGlossaryId === glossaryId) {
            const entries = await glossaryApi.listEntries(glossaryId);
            if (get().selectedGlossaryId === glossaryId) set({ entries });
          }
          if (imported > 0) nextContentRevision(set);
          return imported;
        } catch (error) {
          set({ error: String(error) });
          throw error;
        }
      },

      exportTbx: async (glossaryId, outputPath) => {
        try {
          await glossaryApi.exportTbx(glossaryId, outputPath);
        } catch (error) {
          set({ error: String(error) });
          throw error;
        }
      },
    }),
    { name: 'glossary-store' }
  )
);
