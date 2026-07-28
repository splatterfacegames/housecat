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
  isTranslating: boolean;
  error: string | null;
  provider: MtProvider;

  // Actions
  setResult: (result: TranslationResponse, sourceText: string) => void;
  setTranslating: (isTranslating: boolean) => void;
  setError: (error: string | null) => void;
  setProvider: (provider: MtProvider) => void;
  clearResult: () => void;
}

const savedProvider = localStorage.getItem('housecat_mt_provider');
const initialProvider: MtProvider = (
  savedProvider === 'deepl' ||
  savedProvider === 'openai' ||
  savedProvider === 'ollama' ||
  savedProvider === 'lmstudio' ||
  savedProvider === 'openai_compatible'
) ? savedProvider : 'lmstudio';

export const useMtStore = create<MtState>()(
  devtools(
    (set) => ({
      // Initial state
      currentResult: null,
      lastTranslatedSource: null,
      isTranslating: false,
      error: null,
      provider: initialProvider,

      // Set MT result
      setResult: (result, sourceText) => set({
        currentResult: result,
        lastTranslatedSource: sourceText,
        error: null,
      }),

      // Set translating state
      setTranslating: (isTranslating) => set({ isTranslating }),

      // Set error
      setError: (error) => set({ error }),

      // Set provider
      setProvider: (provider) => {
        localStorage.setItem('housecat_mt_provider', provider);
        set({ provider });
      },

      // Clear result
      clearResult: () => set({
        currentResult: null,
        lastTranslatedSource: null,
        error: null,
      }),
    }),
    { name: 'mt-store' }
  )
);
