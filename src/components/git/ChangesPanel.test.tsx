import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { StrictMode } from 'react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ChangesPanel } from './ChangesPanel';

const mocks = vi.hoisted(() => ({
  getUncommittedChanges: vi.fn(),
  stageSegments: vi.fn(),
  commitTranslationChanges: vi.fn(),
  detectOllama: vi.fn(),
  generateCommitMessage: vi.fn(),
}));
const projectState = vi.hoisted(() => ({
  currentProject: { id: 'project-a', path: '/a' },
  sessionToken: 1,
}));

vi.mock('../../lib/api', () => ({
  gitApi: {
    getUncommittedChanges: mocks.getUncommittedChanges,
    stageSegments: mocks.stageSegments,
    commitTranslationChanges: mocks.commitTranslationChanges,
  },
  mtApi: {
    detectOllama: mocks.detectOllama,
    generateCommitMessage: mocks.generateCommitMessage,
  },
}));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(
    () => ({ currentProject: projectState.currentProject, getProjectSessionToken: () => projectState.sessionToken }),
    { getState: () => ({ currentProject: projectState.currentProject, getProjectSessionToken: () => projectState.sessionToken }) },
  ),
}));

const summary = (filename: string) => ({
  changes: [{ segment_id: filename, file_id: `${filename}-file`, filename, segment_index: 0, source: 'source', old_target: '', new_target: 'target', staged: false }],
  files_changed: 1,
  segments_changed: 1,
});

beforeEach(() => {
  vi.clearAllMocks();
  projectState.currentProject = { id: 'project-a', path: '/a' };
  projectState.sessionToken = 1;
  mocks.detectOllama.mockResolvedValue({ running: false, models: [] });
  mocks.stageSegments.mockResolvedValue(undefined);
  mocks.commitTranslationChanges.mockResolvedValue(undefined);
});

afterEach(cleanup);

it('does not let an older project change response overwrite the active project', async () => {
  let resolveA!: (value: unknown) => void;
  let resolveB!: (value: unknown) => void;
  mocks.getUncommittedChanges
    .mockReturnValueOnce(new Promise(resolve => { resolveA = resolve; }))
    .mockReturnValueOnce(new Promise(resolve => { resolveB = resolve; }));

  const { rerender } = render(<ChangesPanel />);
  projectState.currentProject = { id: 'project-b', path: '/b' };
  projectState.sessionToken = 2;
  rerender(<ChangesPanel />);

  resolveB(summary('new-project.po'));
  await waitFor(() => expect(screen.getByText('new-project.po')).toBeTruthy());
  resolveA(summary('old-project.po'));
  await Promise.resolve();
  expect(screen.queryByText('old-project.po')).toBeNull();
});

it('restores mounted ownership when StrictMode replays the effects', async () => {
  mocks.getUncommittedChanges.mockResolvedValue(summary('strict-mode.po'));

  render(
    <StrictMode>
      <ChangesPanel />
    </StrictMode>,
  );

  await waitFor(() => expect(screen.getByText('strict-mode.po')).toBeTruthy());
});

it('admits the commit owner before staging and suppresses commit after project replacement', async () => {
  mocks.getUncommittedChanges.mockResolvedValue(summary('project-a.po'));
  let resolveStage!: () => void;
  mocks.stageSegments.mockReturnValue(new Promise<void>(resolve => { resolveStage = resolve; }));

  const { rerender } = render(<ChangesPanel />);
  await waitFor(() => expect(screen.getByText('project-a.po')).toBeTruthy());
  fireEvent.click(screen.getByRole('button', { name: 'Commit All' }));
  fireEvent.change(screen.getByPlaceholderText('Describe the changes...'), { target: { value: 'Commit A' } });
  fireEvent.click(screen.getByRole('button', { name: 'Commit' }));
  expect(screen.getByRole('button', { name: 'Committing...' })).toBeTruthy();

  projectState.currentProject = { id: 'project-b', path: '/b' };
  projectState.sessionToken = 2;
  rerender(<ChangesPanel />);
  resolveStage();
  await Promise.resolve();
  expect(mocks.commitTranslationChanges).not.toHaveBeenCalled();
});
