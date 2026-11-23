import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const stored = new Map<string, string>();
const secretSet = vi.fn(async (key: string, value: string) => {
  if (value) stored.set(key, value);
  else stored.delete(key);
});
const secretGet = vi.fn(async (key: string) => stored.get(key) ?? null);

vi.mock('../lib/api', () => ({
  secretsApi: {
    set: (key: string, value: string) => secretSet(key, value),
    get: (key: string) => secretGet(key),
  },
}));

import {
  MT_SECRET_SAVE_DELAY_MS,
  flushMtApiConfiguration,
  getMtApiConfiguration,
  hydrateMtApiConfiguration,
  resetMtApiConfiguration,
  setMtApiConfiguration,
  subscribeMtApiConfiguration,
} from './mtConfigStore';

describe('mt config store', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    stored.clear();
    secretSet.mockClear();
    secretGet.mockClear();
    resetMtApiConfiguration();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('returns a frozen configuration object', () => {
    expect(Object.isFrozen(getMtApiConfiguration())).toBe(true);
    expect(getMtApiConfiguration().ollamaEndpoint).toBe('http://localhost:11434');
  });

  it('reports and notifies only when a value actually changes', () => {
    const listener = vi.fn();
    subscribeMtApiConfiguration(listener);

    expect(setMtApiConfiguration('ollamaEndpoint', 'http://localhost:11434')).toBe(false);
    expect(listener).not.toHaveBeenCalled();

    expect(setMtApiConfiguration('deepl', 'some-key')).toBe(true);
    expect(listener).toHaveBeenCalledTimes(1);
    expect(getMtApiConfiguration().deepl).toBe('some-key');
  });

  it('stops notifying after unsubscribe', () => {
    const listener = vi.fn();
    const unsubscribe = subscribeMtApiConfiguration(listener);
    unsubscribe();
    setMtApiConfiguration('openai', 'k');
    expect(listener).not.toHaveBeenCalled();
  });

  it('reset restores defaults and notifies once', () => {
    const listener = vi.fn();
    subscribeMtApiConfiguration(listener);

    setMtApiConfiguration('deepl', 'some-key');
    listener.mockClear();

    resetMtApiConfiguration();
    expect(getMtApiConfiguration().deepl).toBe('');
    expect(listener).toHaveBeenCalledTimes(1);

    // Resetting an already-default configuration is a no-op.
    resetMtApiConfiguration();
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it('writes an API key to the credential store once typing settles', () => {
    setMtApiConfiguration('deepl', 'a');
    setMtApiConfiguration('deepl', 'ab');
    setMtApiConfiguration('deepl', 'abc:fx');
    // Nothing is written per keystroke.
    expect(secretSet).not.toHaveBeenCalled();

    vi.advanceTimersByTime(MT_SECRET_SAVE_DELAY_MS);
    expect(secretSet).toHaveBeenCalledTimes(1);
    expect(secretSet).toHaveBeenCalledWith('deepl_api_key', 'abc:fx');

    setMtApiConfiguration('openai', 'sk-test');
    vi.advanceTimersByTime(MT_SECRET_SAVE_DELAY_MS);
    expect(secretSet).toHaveBeenLastCalledWith('openai_api_key', 'sk-test');
  });

  it('clearing a key deletes the stored entry', () => {
    stored.set('deepl_api_key', 'old');
    setMtApiConfiguration('deepl', 'x');
    setMtApiConfiguration('deepl', '');
    vi.advanceTimersByTime(MT_SECRET_SAVE_DELAY_MS);
    expect(secretSet).toHaveBeenLastCalledWith('deepl_api_key', '');
    expect(stored.has('deepl_api_key')).toBe(false);
  });

  it('never stores the Ollama endpoint or model as a secret', () => {
    setMtApiConfiguration('ollamaEndpoint', 'http://box:11434');
    setMtApiConfiguration('ollamaModel', 'some-model');
    vi.advanceTimersByTime(MT_SECRET_SAVE_DELAY_MS * 2);
    expect(secretSet).not.toHaveBeenCalled();
  });

  it('loads stored keys once and notifies', async () => {
    stored.set('deepl_api_key', 'stored-deepl');
    stored.set('openai_api_key', 'stored-openai');
    const listener = vi.fn();
    subscribeMtApiConfiguration(listener);

    await hydrateMtApiConfiguration();
    expect(getMtApiConfiguration().deepl).toBe('stored-deepl');
    expect(getMtApiConfiguration().openai).toBe('stored-openai');
    expect(listener).toHaveBeenCalledTimes(2);

    // A second call does not read the store again, and loading writes nothing.
    await hydrateMtApiConfiguration();
    expect(secretGet).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(MT_SECRET_SAVE_DELAY_MS * 2);
    expect(secretSet).not.toHaveBeenCalled();
  });

  it('a key typed before loading finishes is not overwritten by the stored one', async () => {
    stored.set('deepl_api_key', 'stored-deepl');
    setMtApiConfiguration('deepl', 'typed-now');
    await hydrateMtApiConfiguration();
    expect(getMtApiConfiguration().deepl).toBe('typed-now');
  });

  it('flush writes a pending key at once, and reset drops it without writing', () => {
    setMtApiConfiguration('openai', 'sk-pending');
    flushMtApiConfiguration();
    expect(secretSet).toHaveBeenCalledWith('openai_api_key', 'sk-pending');

    secretSet.mockClear();
    setMtApiConfiguration('openai', 'sk-other');
    resetMtApiConfiguration();
    vi.advanceTimersByTime(MT_SECRET_SAVE_DELAY_MS * 2);
    expect(secretSet).not.toHaveBeenCalled();
    // Sign-out forgets memory; the stored key is still there to load again.
    expect(stored.get('openai_api_key')).toBe('sk-pending');
  });

  it('a credential store that cannot be read leaves the configuration usable', async () => {
    secretGet.mockRejectedValueOnce(new Error('keyring unavailable'));
    stored.set('openai_api_key', 'stored-openai');
    await hydrateMtApiConfiguration();
    expect(getMtApiConfiguration().deepl).toBe('');
    expect(getMtApiConfiguration().openai).toBe('stored-openai');
  });
});
