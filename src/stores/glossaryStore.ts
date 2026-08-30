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
  deleteEntry: (id: string) => Promise<void>;
}

export const useGlossaryStore = create<GlossaryState>()(
  devtools(
    (set, get) => ({
      glossaries: [],
      entries: [],
      selectedGlossaryId: null,
      isLoading: false,
      error: null,

      loadGlossaries: async () => {
        set({ isLoading: true, error: null });
        try {
          const glossaries = await glossaryApi.list();
          set({ glossaries, isLoading: false });
        } catch (error) {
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
        } catch (error) {
          set({ error: String(error) });
        }
      },

      selectGlossary: async (id) => {
        set({ selectedGlossaryId: id, entries: [] });
        if (!id) return;
        try {
          const entries = await glossaryApi.listEntries(id);
          set({ entries });
        } catch (error) {
          set({ error: String(error) });
        }
      },

      addEntry: async (sourceTerm, targetTerm) => {
        const { selectedGlossaryId } = get();
        if (!selectedGlossaryId) return;
        try {
          const entry = await glossaryApi.addEntry(
            selectedGlossaryId,
            sourceTerm,
            targetTerm
          );
          set((state) => ({
            entries: [...state.entries, entry],
            glossaries: state.glossaries.map((g) =>
              g.id === selectedGlossaryId
                ? { ...g, entry_count: g.entry_count + 1 }
                : g
            ),
          }));
        } catch (error) {
          set({ error: String(error) });
        }
      },

      deleteEntry: async (id) => {
        try {
          await glossaryApi.deleteEntry(id);
          set((state) => ({
            entries: state.entries.filter((e) => e.id !== id),
            glossaries: state.glossaries.map((g) =>
              g.id === state.selectedGlossaryId
                ? { ...g, entry_count: Math.max(0, g.entry_count - 1) }
                : g
            ),
          }));
        } catch (error) {
          set({ error: String(error) });
        }
      },
    }),
    { name: 'glossary-store' }
  )
);
