/**
 * Machine Translation Store
 * 
 * Manages MT state including current result, provider selection,
 * and translation history.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { TranslationResponse, MtProvider } from '../types';

interface MtState {
  // State
  currentResult: TranslationResponse | null;
  lastTranslatedSource: string | null;
  resultIdentity: string | null;
  isTranslating: boolean;
  error: string | null;
  provider: MtProvider;

  // Actions
  setResult: (result: TranslationResponse, sourceText: string, identity: string) => void;
  setTranslating: (isTranslating: boolean) => void;
  setError: (error: string | null) => void;
  setProvider: (provider: MtProvider) => void;
  clearResult: () => void;
}

export const useMtStore = create<MtState>()(
  devtools(
    (set) => ({
      // Initial state
      currentResult: null,
      lastTranslatedSource: null,
      resultIdentity: null,
      isTranslating: false,
      error: null,
      provider: 'deepl',

      // Set MT result
      setResult: (result, sourceText, identity) => set({
        currentResult: result,
        lastTranslatedSource: sourceText,
        resultIdentity: identity,
        error: null,
      }),

      // Set translating state
      setTranslating: (isTranslating) => set({ isTranslating }),

      // Set error
      setError: (error) => set({ error }),

      // Set provider
      setProvider: (provider) => set({ provider }),

      // Clear result
      clearResult: () => set({
        currentResult: null,
        lastTranslatedSource: null,
        resultIdentity: null,
        error: null,
      }),
    }),
    { name: 'mt-store' }
  )
);
