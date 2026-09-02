import { beforeEach, expect, it } from 'vitest';
import { useAuthStore } from './authStore';
import { getMtApiConfiguration, resetMtApiConfiguration, setMtApiConfiguration } from './mtConfigStore';

beforeEach(() => {
  resetMtApiConfiguration();
  useAuthStore.setState({ user: null, isAuthenticated: false, isLoading: false, error: null });
});

it('clears process-local MT credentials and endpoints on logout', () => {
  setMtApiConfiguration('openai', 'secret-key');
  setMtApiConfiguration('ollamaEndpoint', 'http://private-endpoint:11434');

  useAuthStore.getState().logout();

  expect(getMtApiConfiguration()).toMatchObject({
    openai: '',
    ollamaEndpoint: 'http://localhost:11434',
  });
});
