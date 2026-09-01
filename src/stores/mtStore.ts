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
  /** Whether the current result has been validated by the mounted MT panel. */
  resultOwned: boolean;
  /** Instance token that last claimed result ownership. */
  resultOwnerToken: string | null;
  isTranslating: boolean;
  error: string | null;
  provider: MtProvider;
  /** Monotonic, non-secret generation for credentials and MT configuration. */
  configurationRevision: number;

  // Actions
  setResult: (result: TranslationResponse, sourceText: string, identity: string) => void;
  setTranslating: (isTranslating: boolean) => void;
  setError: (error: string | null) => void;
  setProvider: (provider: MtProvider) => void;
  bumpConfigurationRevision: () => void;
  setResultOwnership: (identity: string, owned: boolean, ownerToken: string) => void;
  clearResult: () => void;
}

/** Shared insertion guard used by the panel and global keyboard shortcuts. */
export const hasOwnedMtResult = (
  result: TranslationResponse | null,
  identity: string | null,
  owned: boolean
): result is TranslationResponse => Boolean(result && identity && owned);

export const useMtStore = create<MtState>()(
  devtools(
    (set) => ({
      // Initial state
      currentResult: null,
      lastTranslatedSource: null,
      resultIdentity: null,
      resultOwned: false,
      resultOwnerToken: null,
      isTranslating: false,
      error: null,
      provider: 'deepl',
      configurationRevision: 0,

      // Set MT result
      setResult: (result, sourceText, identity) => set({
        currentResult: result,
        lastTranslatedSource: sourceText,
        resultIdentity: identity,
        resultOwned: false,
        resultOwnerToken: null,
        error: null,
      }),

      // Set translating state
      setTranslating: (isTranslating) => set({ isTranslating }),

      // Set error
      setError: (error) => set({ error }),

      // Set provider
      setProvider: (provider) => set((state) => state.provider === provider
        ? state
        : {
            provider,
            configurationRevision: state.configurationRevision + 1,
          }),

      // Advance the non-secret configuration generation whenever an API
      // credential or model/endpoint setting changes. Keeping this in the
      // shared store makes the generation survive panel remounts.
      bumpConfigurationRevision: () => set((state) => ({
        configurationRevision: state.configurationRevision + 1,
      })),

      // Claim or release the identity that may be inserted. A release from an
      // older panel must not revoke a newer panel's ownership claim.
      setResultOwnership: (identity, owned, ownerToken) => set((state) => {
        if (state.resultIdentity !== identity) return state;
        if (!owned && state.resultOwnerToken && state.resultOwnerToken !== ownerToken) {
          return state;
        }
        const nextOwnerToken = owned ? ownerToken : null;
        if (state.resultOwned === owned && state.resultOwnerToken === nextOwnerToken) {
          return state;
        }
        return {
          resultOwned: owned,
          resultOwnerToken: nextOwnerToken,
        };
      }),

      // Clear result
      clearResult: () => set({
        currentResult: null,
        lastTranslatedSource: null,
        resultIdentity: null,
        resultOwned: false,
        resultOwnerToken: null,
        error: null,
      }),
    }),
    { name: 'mt-store' }
  )
);
