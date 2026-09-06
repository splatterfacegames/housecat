import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ProjectSettingsView } from './ProjectSettingsView';
import { projectApi } from '../../lib/api';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import type { Project } from '../../types';

beforeEach(() => {
  const project: Project = {
    id: 'p', name: 'Original', source_lang: 'en', target_lang: 'ja', path: '/project', created_at: '', modified_at: '',
    stats: { total_segments: 0, translated_segments: 0, reviewed_segments: 0, approved_segments: 0, total_words: 0, translated_words: 0 },
    settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, match_threshold: 75, auto_propagate: false },
  };
  useProjectStore.setState({ currentProject: project, error: null });
  useTmStore.setState({ tms: [] });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('saves changes from the labelled settings controls while languages stay read-only', async () => {
  vi.spyOn(projectApi, 'update').mockResolvedValue(undefined);
  render(<ProjectSettingsView />);
  fireEvent.change(screen.getByLabelText('Project Name'), { target: { value: 'Renamed' } });
  fireEvent.change(screen.getByLabelText(/Fuzzy Match Threshold/), { target: { value: '88' } });
  fireEvent.click(screen.getByLabelText('Auto-propagate 100% matches'));
  expect((screen.getByLabelText('Source Language') as HTMLInputElement).disabled).toBe(true);
  expect((screen.getByLabelText('Target Language') as HTMLInputElement).disabled).toBe(true);
  await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Save Changes' })));
  expect(useProjectStore.getState().currentProject).toMatchObject({ name: 'Renamed', settings: { match_threshold: 88, auto_propagate: true } });
});

it('requires an exact project name before enabling deletion and resets confirmation on cancel', () => {
  render(<ProjectSettingsView />);
  fireEvent.click(screen.getByRole('button', { name: 'Delete Project' }));
  const confirm = screen.getByLabelText('Confirm project name');
  fireEvent.change(confirm, { target: { value: 'Other' } });
  expect((screen.getByRole('button', { name: 'Delete Project' }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.change(confirm, { target: { value: 'Original' } });
  expect((screen.getByRole('button', { name: 'Delete Project' }) as HTMLButtonElement).disabled).toBe(false);
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  fireEvent.click(screen.getByRole('button', { name: 'Delete Project' }));
  expect((screen.getByLabelText('Confirm project name') as HTMLInputElement).value).toBe('');
});
