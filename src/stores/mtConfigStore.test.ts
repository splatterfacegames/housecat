import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  getMtApiConfiguration,
  resetMtApiConfiguration,
  setMtApiConfiguration,
  subscribeMtApiConfiguration,
} from './mtConfigStore';

describe('mt config store', () => {
  beforeEach(() => {
    resetMtApiConfiguration();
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
});
