import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ToastProvider } from '../components/ui/Toast';
import { projectApi, segmentApi } from './api';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  invoke.mockReset();
  invoke.mockImplementation((command: string) => {
    if (command === 'record_backend_failure') return Promise.resolve();
    return Promise.reject(new Error('Database is locked'));
  });
});

afterEach(cleanup);

it('surfaces an API backend failure in the rendered toast provider', async () => {
  render(<ToastProvider><div /></ToastProvider>);

  await expect(projectApi.get('project-id')).rejects.toThrow('Database is locked');
  await waitFor(() => {
    expect(screen.getByRole('alert').textContent).toContain('Database is locked');
  });
});

it('does not toast a silent context refresh while still recording its backend failure', async () => {
  render(<ToastProvider><div /></ToastProvider>);

  await expect(
    segmentApi.getWithContext('segment-id', { notification: 'silent' })
  ).rejects.toThrow('Database is locked');

  await waitFor(() => {
    const recordBackendFailureCalls = invoke.mock.calls.filter(
      ([command]) => command === 'record_backend_failure'
    );
    expect(recordBackendFailureCalls).toHaveLength(1);
  });
  expect(screen.queryByRole('alert')).toBeNull();
});

it('keeps distinct interactive failures visible even when they use the same command', async () => {
  render(<ToastProvider><div /></ToastProvider>);

  await expect(projectApi.get('first-project')).rejects.toThrow('Database is locked');
  await expect(projectApi.get('second-project')).rejects.toThrow('Database is locked');

  await waitFor(() => {
    expect(screen.getAllByRole('alert')).toHaveLength(2);
  });
  const recordBackendFailureCalls = invoke.mock.calls.filter(
    ([command]) => command === 'record_backend_failure'
  );
  expect(recordBackendFailureCalls).toHaveLength(2);
});

it('deduplicates repeated interactive failures under an explicit aggregate operation', async () => {
  render(<ToastProvider><div /></ToastProvider>);

  const options = { notification: 'interactive' as const, operation: 'segment-batch-save' };
  await expect(segmentApi.updateTarget('first-segment', 'Bonjour', 'draft', options))
    .rejects.toThrow('Database is locked');
  await expect(segmentApi.updateTarget('second-segment', 'Salut', 'draft', options))
    .rejects.toThrow('Database is locked');

  await waitFor(() => {
    expect(screen.getAllByRole('alert')).toHaveLength(1);
  });
  const recordBackendFailureCalls = invoke.mock.calls.filter(
    ([command]) => command === 'record_backend_failure'
  );
  expect(recordBackendFailureCalls).toHaveLength(2);
});
