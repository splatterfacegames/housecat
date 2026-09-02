import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ToastProvider } from '../components/ui/Toast';
import { characterApi, gitApi, mtApi, projectApi, qaApi, segmentApi, tmApi } from './api';
import { openLogsDirectory } from './tauri';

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

it('supports diagnostic intent for character derived refreshes at the invoke boundary', async () => {
  render(<ToastProvider><div /></ToastProvider>);

  await expect(characterApi.listStaleSegments('card-id', 'project-id', {
    notification: 'silent', operation: 'character-stale-refresh',
    context: { cardId: 'card-id', projectId: 'project-id' },
  })).rejects.toThrow('Database is locked');
  await expect(characterApi.listReworkRequests('project-id', 'pending', {
    notification: 'silent', operation: 'character-rework-refresh',
    context: { projectId: 'project-id' },
  })).rejects.toThrow('Database is locked');

  await waitFor(() => {
    const diagnostics = invoke.mock.calls
      .filter(([command]) => command === 'record_backend_failure')
      .map(([, args]) => args.diagnostic);
    expect(diagnostics).toHaveLength(2);
    expect(diagnostics.map((diagnostic: { operation: string }) => diagnostic.operation)).toEqual([
      'character-stale-refresh', 'character-rework-refresh',
    ]);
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

it('keeps automatic wrapper fallbacks silent while recording each backend failure', async () => {
  render(<ToastProvider><div /></ToastProvider>);

  const failures = [
    tmApi.findMatches('Hello', 'en', 'ja', [], 'project-id', undefined, undefined, undefined, { notification: 'silent' }),
    qaApi.runCheck('segment-id', undefined, { notification: 'silent' }),
    mtApi.detectOllama({ notification: 'silent' }),
    characterApi.readAvatar('card-id', { notification: 'silent' }),
    characterApi.getVoiceContext('segment-id', { notification: 'silent' }),
    gitApi.isLfsAvailable({ notification: 'silent' }),
    gitApi.analyzeExtensions('project-path', { notification: 'silent' }),
    openLogsDirectory(),
  ];

  await Promise.all(failures.map((failure) => expect(failure).rejects.toThrow('Database is locked')));
  await waitFor(() => {
    const recordBackendFailureCalls = invoke.mock.calls.filter(
      ([command]) => command === 'record_backend_failure'
    );
    expect(recordBackendFailureCalls).toHaveLength(8);
  });
  expect(screen.queryByRole('alert')).toBeNull();
});

it('redacts backend error text and sensitive context before recording diagnostics', async () => {
  render(<ToastProvider><div /></ToastProvider>);
  const sentinel = 'BACKEND_SECRET_SOURCE_TARGET_GLOSSARY_RESPONSE';
  invoke.mockImplementation((command: string) => {
    if (command === 'record_backend_failure') return Promise.resolve();
    return Promise.reject(new Error(`failed at C:\\private\\${sentinel}: ${sentinel}`));
  });

  await expect(
    gitApi.analyzeExtensions('C:\\private\\project', {
      notification: 'silent',
      operation: 'git-extension-probe',
      context: {
        projectId: 'project-opaque-id',
        path: `C:\\private\\${sentinel}`,
        sourceText: sentinel,
        responseBody: sentinel,
      },
    })
  ).rejects.toThrow(sentinel);

  await waitFor(() => {
    const call = invoke.mock.calls.find(([command]) => command === 'record_backend_failure');
    expect(call).toBeDefined();
    const diagnostic = call?.[1]?.diagnostic;
    expect(JSON.stringify(diagnostic)).not.toContain(sentinel);
    expect(JSON.stringify(diagnostic)).not.toContain('C:\\private');
    expect(diagnostic).toMatchObject({
      command: 'git_analyze_extensions',
      operation: 'git-extension-probe',
      context: { projectId: 'project-opaque-id' },
    });
    expect(diagnostic.normalizedError).toBe('backend_command_failed');
  });
});

it('does not send unallowlisted command or operation codes to diagnostics', async () => {
  render(<ToastProvider><div /></ToastProvider>);
  const sentinel = 'C:\\private\\FOREIGN_COMMAND_SECRET';
  invoke.mockImplementation((command: string) => {
    if (command === 'record_backend_failure') return Promise.resolve();
    return Promise.reject(new Error('backend failure'));
  });

  await expect(
    gitApi.analyzeExtensions('project-path', {
      notification: 'silent',
      operation: sentinel,
    })
  ).rejects.toThrow('backend failure');

  await waitFor(() => {
    const call = invoke.mock.calls.find(([command]) => command === 'record_backend_failure');
    expect(call).toBeDefined();
    const diagnostic = call?.[1]?.diagnostic;
    expect(diagnostic.command).toBe('git_analyze_extensions');
    expect(diagnostic.operation).toBe('unknown');
    expect(diagnostic.operationId).toBe('unknown');
    expect(JSON.stringify(diagnostic)).not.toContain(sentinel);
  });
});
