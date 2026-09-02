import { useSyncExternalStore } from 'react';

/**
 * MT credentials and endpoint/model settings live for the application session,
 * rather than for one mounted panel. This module deliberately has no Zustand
 * devtools or persistence middleware: credentials stay in memory only.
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

let configuration: MtApiConfiguration = DEFAULT_CONFIGURATION;
const listeners = new Set<() => void>();

const notify = (): void => {
  for (const listener of listeners) listener();
};

export const getMtApiConfiguration = (): MtApiConfiguration => configuration;

export const subscribeMtApiConfiguration = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

export const setMtApiConfiguration = <K extends keyof MtApiConfiguration>(
  key: K,
  value: MtApiConfiguration[K]
): boolean => {
  if (configuration[key] === value) return false;
  configuration = Object.freeze({ ...configuration, [key]: value });
  notify();
  return true;
};

/** Reset the process-local configuration, without writing credentials anywhere. */
export const resetMtApiConfiguration = (): void => {
  if (configuration === DEFAULT_CONFIGURATION) return;
  configuration = DEFAULT_CONFIGURATION;
  notify();
};

export const useMtApiConfiguration = (): MtApiConfiguration => useSyncExternalStore(
  subscribeMtApiConfiguration,
  getMtApiConfiguration,
  getMtApiConfiguration
);
