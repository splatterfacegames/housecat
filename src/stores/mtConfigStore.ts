import { useEffect, useSyncExternalStore } from 'react';
import { secretsApi } from '../lib/api';

/**
 * MT credentials and endpoint/model settings for the application session.
 *
 * The two API keys are kept in the OS credential store (Windows Credential
 * Manager, macOS Keychain, libsecret) under the names the headless binary also
 * reads, `deepl_api_key` and `openai_api_key`. They are loaded from there the
 * first time anything asks for the configuration, and written back shortly
 * after they change. They were held in memory only before, so a translator
 * typed them again on every launch. They never go to localStorage, the
 * database, devtools or a log.
 *
 * The Ollama endpoint and model are not secrets and stay in memory, as before.
 */
export type MtApiConfiguration = Readonly<{
  deepl: string;
  openai: string;
  ollamaEndpoint: string;
  ollamaModel: string;
}>;

const DEFAULT_CONFIGURATION: MtApiConfiguration = Object.freeze({
  deepl: '',
  openai: '',
  ollamaEndpoint: 'http://localhost:11434',
  ollamaModel: 'translategemma:12b',
});

/** Credential-store entry for each key that is a secret. */
const SECRET_NAMES = {
  deepl: 'deepl_api_key',
  openai: 'openai_api_key',
} as const;
type SecretKey = keyof typeof SECRET_NAMES;
const isSecretKey = (key: keyof MtApiConfiguration): key is SecretKey => key in SECRET_NAMES;

/** How long after the last change a key is written to the credential store. */
export const MT_SECRET_SAVE_DELAY_MS = 600;

let configuration: MtApiConfiguration = DEFAULT_CONFIGURATION;
const listeners = new Set<() => void>();
let hydration: Promise<void> | null = null;
/** Keys the user has changed in this session: hydration must not overwrite them. */
const touched = new Set<SecretKey>();
const pendingSaves = new Map<SecretKey, ReturnType<typeof setTimeout>>();

const notify = (): void => {
  for (const listener of listeners) listener();
};

export const getMtApiConfiguration = (): MtApiConfiguration => configuration;

export const subscribeMtApiConfiguration = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

const saveSecret = (key: SecretKey): void => {
  pendingSaves.delete(key);
  // An empty value deletes the entry (the credential store API's contract).
  try {
    void Promise.resolve(secretsApi.set(SECRET_NAMES[key], configuration[key])).catch(() => {
      // The API layer has already reported the failure; the key stays usable
      // for this session from memory.
    });
  } catch {
    // No credential store reachable at all (a test double, a broken bridge):
    // the same outcome, memory only.
  }
};

const scheduleSecretSave = (key: SecretKey): void => {
  const existing = pendingSaves.get(key);
  if (existing !== undefined) clearTimeout(existing);
  pendingSaves.set(key, setTimeout(() => saveSecret(key), MT_SECRET_SAVE_DELAY_MS));
};

export const setMtApiConfiguration = <K extends keyof MtApiConfiguration>(
  key: K,
  value: MtApiConfiguration[K]
): boolean => {
  if (configuration[key] === value) return false;
  configuration = Object.freeze({ ...configuration, [key]: value });
  if (isSecretKey(key)) {
    touched.add(key);
    scheduleSecretSave(key);
  }
  notify();
  return true;
};

/**
 * Load the stored API keys, once per session. A key the user has already
 * typed in this session is left alone. Safe to call from every consumer.
 */
export const hydrateMtApiConfiguration = (): Promise<void> => {
  if (hydration) return hydration;
  hydration = (async () => {
    for (const key of Object.keys(SECRET_NAMES) as SecretKey[]) {
      let stored: string | null = null;
      try {
        stored = await secretsApi.get(SECRET_NAMES[key]);
      } catch {
        continue;
      }
      if (!stored || touched.has(key) || configuration[key] === stored) continue;
      configuration = Object.freeze({ ...configuration, [key]: stored });
      notify();
    }
  })();
  return hydration;
};

/** Write any key that is still waiting for its save delay, now. */
export const flushMtApiConfiguration = (): void => {
  for (const [key, timer] of [...pendingSaves]) {
    clearTimeout(timer);
    saveSecret(key);
  }
};

/**
 * Forget the configuration held in memory (sign-out). The credential store is
 * not touched: stored keys are loaded again the next time they are needed.
 */
export const resetMtApiConfiguration = (): void => {
  for (const timer of pendingSaves.values()) clearTimeout(timer);
  pendingSaves.clear();
  touched.clear();
  hydration = null;
  if (configuration === DEFAULT_CONFIGURATION) return;
  configuration = DEFAULT_CONFIGURATION;
  notify();
};

export const useMtApiConfiguration = (): MtApiConfiguration => {
  useEffect(() => {
    void hydrateMtApiConfiguration();
  }, []);
  return useSyncExternalStore(
    subscribeMtApiConfiguration,
    getMtApiConfiguration,
    getMtApiConfiguration
  );
};
