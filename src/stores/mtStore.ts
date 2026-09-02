/**
 * Machine Translation Store
 * 
 * Manages MT state including current result, provider selection,
 * and translation history.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { TranslationResponse, MtProvider } from '../types';

export interface MtResultOwner {
  /** Opaque fingerprint; never carries source text, glossary text, or endpoints. */
  requestIdentity: string;
  projectId: string;
  projectSourceLang: string;
  projectTargetLang: string;
  fileId: string;
  segmentId: string;
  segmentSource: string;
  segmentTarget: string;
  selectionGeneration: number;
  selectionToken: string;
  provider: MtProvider;
  configurationRevision: number;
  glossaryIds: string[];
  glossaryRevision: number;
}

/** Stable, non-sensitive fingerprint for event-time ownership checks. */
export const opaqueMtRequestIdentity = (identity: string): string => {
  let hash = 2166136261;
  for (let index = 0; index < identity.length; index += 1) {
    hash ^= identity.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return `mt-${(hash >>> 0).toString(16).padStart(8, '0')}`;
};

const normalizeOpaqueRequestIdentity = (identity: string): string =>
  /^mt-[0-9a-f]{8}$/.test(identity) ? identity : opaqueMtRequestIdentity(identity);

interface MtState {
  // State
  currentResult: TranslationResponse | null;
  lastTranslatedSource: string | null;
  resultIdentity: string | null;
  /** Whether the current result has been validated by the mounted MT panel. */
  resultOwned: boolean;
  /** Instance token that last claimed result ownership. */
  resultOwnerToken: string | null;
  /** Immutable live-state snapshot captured when the result was accepted. */
  resultOwner: MtResultOwner | null;
  isTranslating: boolean;
  error: string | null;
  provider: MtProvider;
  /** Monotonic, non-secret generation for credentials and MT configuration. */
  configurationRevision: number;

  // Actions
  setResult: (result: TranslationResponse, sourceText: string, identity: string, owner?: MtResultOwner) => void;
  setTranslating: (isTranslating: boolean) => void;
  setError: (error: string | null) => void;
  setProvider: (provider: MtProvider) => void;
  bumpConfigurationRevision: () => void;
  setResultOwnership: (identity: string, owned: boolean, ownerToken: string, owner?: MtResultOwner) => void;
  clearResult: () => void;
}

/** Shared insertion guard used by the panel and global keyboard shortcuts. */
export const hasOwnedMtResult = (
  result: TranslationResponse | null,
  identity: string | null,
  owned: boolean
): result is TranslationResponse => Boolean(result && identity && owned);

/**
 * The global shortcut has no panel render/effect boundary. Compare every
 * identity-bearing field against the stores synchronously at event time.
 */
export const hasOwnedMtResultAtEvent = (
  result: TranslationResponse | null,
  identity: string | null,
  _owned: boolean,
  owner: MtResultOwner | null,
  current: MtResultOwner | null,
): result is TranslationResponse => {
  if (!result || !identity || !owner || !current) return false;
  if (owner.requestIdentity !== opaqueMtRequestIdentity(identity)) return false;
  return (Object.keys(owner) as Array<keyof MtResultOwner>).every((key) => {
    const left = owner[key];
    const right = current[key];
    return Array.isArray(left) && Array.isArray(right)
      ? left.length === right.length && left.every((value, index) => value === right[index])
      : left === right;
  });
};

export const useMtStore = create<MtState>()(
  devtools(
    (set) => ({
      // Initial state
      currentResult: null,
      lastTranslatedSource: null,
      resultIdentity: null,
      resultOwned: false,
      resultOwnerToken: null,
      resultOwner: null,
      isTranslating: false,
      error: null,
      provider: 'deepl',
      configurationRevision: 0,

      // Set MT result
      setResult: (result, sourceText, identity, owner = undefined) => set({
        currentResult: result,
        lastTranslatedSource: sourceText,
        resultIdentity: identity,
        resultOwned: false,
        resultOwnerToken: null,
        resultOwner: owner ? { ...owner, requestIdentity: normalizeOpaqueRequestIdentity(owner.requestIdentity) } : null,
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
      setResultOwnership: (identity, owned, ownerToken, owner = undefined) => set((state) => {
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
          resultOwner: owned
            ? (owner
              ? { ...owner, requestIdentity: normalizeOpaqueRequestIdentity(owner.requestIdentity) }
              : state.resultOwner)
            : null,
        };
      }),

      // Clear result
      clearResult: () => set({
        currentResult: null,
        lastTranslatedSource: null,
        resultIdentity: null,
        resultOwned: false,
        resultOwnerToken: null,
        resultOwner: null,
        error: null,
      }),
    }),
    {
      name: 'mt-store',
      // State snapshots sent to Redux DevTools must not expose source text,
      // glossary payloads, or endpoint-bearing request identities.
      serialize: {
        replacer: (key: string, value: unknown) =>
          key === 'resultIdentity' || key === 'lastTranslatedSource' ? '[redacted]' : value,
      },
    }
  )
);
