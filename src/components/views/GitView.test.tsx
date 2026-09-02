import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { StrictMode } from 'react';
import { GitView } from './GitView';

const invoke = vi.fn();
const project = {
  id: 'project-opaque-id',
  path: 'C:\\Users\\alice\\Client Project\\repo',
};

vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: () => ({ currentProject: project }),
}));
vi.mock('../../stores/uiStore', () => ({
  useUIStore: (selector: (state: { checkpointRevision: number }) => unknown) =>
    selector({ checkpointRevision: 0 }),
}));
vi.mock('../git/ChangesPanel', () => ({
  ChangesPanel: () => null,
}));

beforeEach(() => {
  Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  invoke.mockReset();
  invoke.mockImplementation((command: string) => {
    if (command === 'record_backend_failure') return Promise.resolve();
    if (command === 'git_is_repo') return Promise.resolve(true);
    if (command === 'git_get_commit_graph') return Promise.resolve({ branches: [], commits: [] });
    if (command === 'git_is_lfs_available' || command === 'git_analyze_extensions') {
      return Promise.reject(new Error('Probe unavailable'));
    }
    return Promise.resolve();
  });
});

afterEach(cleanup);

it('records Git extension probe diagnostics with opaque project metadata only', async () => {
  render(<GitView />);

  await waitFor(() => {
    const diagnostics = invoke.mock.calls.filter(([command]) => command === 'record_backend_failure');
    expect(diagnostics).toHaveLength(2);
  });

  const extensionDiagnosticCall = invoke.mock.calls.find(
    ([command, payload]) =>
      command === 'record_backend_failure' && payload?.diagnostic?.command === 'git_analyze_extensions'
  );
  const diagnostic = extensionDiagnosticCall?.[1]?.diagnostic;

  expect(diagnostic?.context).toEqual({ projectId: 'project-opaque-id' });
  expect(diagnostic?.context).not.toHaveProperty('path');
  expect(JSON.stringify(diagnostic)).not.toContain(project.path);
});

it('restores mounted ownership when StrictMode replays the effects', async () => {
  render(
    <StrictMode>
      <GitView />
    </StrictMode>,
  );

  await waitFor(() => expect(screen.getByRole('button', { name: 'History' })).toBeTruthy());
  screen.getByRole('button', { name: 'History' }).click();
  await waitFor(() => expect(screen.getByText('No version history yet')).toBeTruthy());
});
