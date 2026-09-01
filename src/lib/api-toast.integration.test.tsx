import { render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { ToastProvider } from '../components/ui/Toast';
import { projectApi } from './api';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  invoke.mockRejectedValue('Database is locked');
});

it('surfaces an API backend failure in the rendered toast provider', async () => {
  render(<ToastProvider><div /></ToastProvider>);

  await expect(projectApi.get('project-id')).rejects.toThrow('Database is locked');
  await waitFor(() => {
    expect(screen.getByRole('alert').textContent).toContain('Database is locked');
  });
});
