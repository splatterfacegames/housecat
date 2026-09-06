import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { glossaryApi } from '../../lib/api';
import { projectContextApi } from '../../lib/projectContextApi';
import { mockGlossaries, mockGlossaryEntries, mockProjects, mockTMs } from '../../lib/mockData';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import { DEFAULT_PROJECT_CONTEXT } from '../../types/projectContext';
import { ProjectContextView } from '../context/ProjectContextView';
import { AddGlossaryTermDialog } from '../glossary/AddGlossaryTermDialog';
import { TMView } from './TMView';
import { GlossaryView } from './GlossaryView';

beforeEach(() => {
  useProjectStore.setState({ currentProject: mockProjects[0]! });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('preserves context field labels, datalists, multiline values and form submission', async () => {
  vi.spyOn(projectContextApi, 'getContext').mockResolvedValue({ ...DEFAULT_PROJECT_CONTEXT });
  const save = vi.spyOn(projectContextApi, 'saveContext').mockResolvedValue(undefined);
  render(<ProjectContextView />);
  const title = await screen.findByLabelText(/Project Title/);
  expect(screen.getByRole('button', { name: 'Save Changes' }).hasAttribute('disabled')).toBe(true);
  fireEvent.change(title, { target: { value: 'New title' } });
  fireEvent.change(screen.getByLabelText(/Description/), { target: { value: 'First line\nSecond line' } });
  expect(screen.getByLabelText('Genre').getAttribute('list')).toBe('genre-suggestions');
  fireEvent.submit(title.closest('form')!);
  await act(async () => {});
  expect(save).toHaveBeenCalledWith(mockProjects[0]!.id, expect.objectContaining({ title: 'New title', description: 'First line\nSecond line' }));
});

it('preserves glossary selection and Ctrl+Enter quick-add through shared controls', async () => {
  const glossary = { ...mockGlossaries[0]!, id: 'chosen-glossary' };
  vi.spyOn(glossaryApi, 'list').mockResolvedValue([mockGlossaries[0]!, glossary]);
  const add = vi.spyOn(glossaryApi, 'addEntry').mockResolvedValue(mockGlossaryEntries[0]!);
  render(<AddGlossaryTermDialog isOpen onClose={vi.fn()} />);
  await act(async () => {});
  expect(screen.getByRole('button', { name: 'Add Term' }).hasAttribute('disabled')).toBe(true);
  fireEvent.change(screen.getByLabelText('Glossary'), { target: { value: glossary.id } });
  fireEvent.change(screen.getByLabelText(/Source Term/), { target: { value: ' source ' } });
  const target = screen.getByLabelText(/Target Term/);
  fireEvent.change(target, { target: { value: ' target ' } });
  fireEvent.keyDown(target, { key: 'Enter', ctrlKey: true });
  await act(async () => {});
  expect(add).toHaveBeenCalledWith(glossary.id, 'source', 'target');
  expect((target as HTMLInputElement).value).toBe('');
  expect(screen.getByText(/Term added successfully/)).toBeTruthy();
});

it('preserves TM search, row selection and confirmed deletion', async () => {
  const tm = { ...mockTMs[0]!, name: 'Searchable memory' };
  const remove = vi.fn().mockResolvedValue(undefined);
  useTmStore.setState({ tms: [tm], isLoading: false, loadTms: vi.fn(), deleteTm: remove });
  vi.spyOn(window, 'confirm').mockReturnValue(true);
  render(<TMView />);
  const search = screen.getByRole('textbox', { name: 'Search TMs' });
  fireEvent.change(search, { target: { value: 'missing' } });
  expect(screen.queryByRole('button', { name: /Searchable memory/ })).toBeNull();
  fireEvent.change(search, { target: { value: 'Searchable' } });
  const row = screen.getByRole('button', { name: /Searchable memory/ });
  fireEvent.click(row);
  expect(row.getAttribute('aria-pressed')).toBe('true');
  fireEvent.click(screen.getByRole('button', { name: 'Delete' }));
  await act(async () => {});
  expect(remove).toHaveBeenCalledWith(tm.id);
});

it('preserves glossary entry Enter submission and disabled empty state', async () => {
  const glossary = mockGlossaries[0]!;
  vi.spyOn(glossaryApi, 'list').mockResolvedValue([glossary]);
  vi.spyOn(glossaryApi, 'listEntries').mockResolvedValue([]);
  const add = vi.spyOn(glossaryApi, 'addEntry').mockResolvedValue(mockGlossaryEntries[0]!);
  render(<GlossaryView />);
  fireEvent.click(await screen.findByText(glossary.name));
  await act(async () => {});
  expect(screen.getByRole('button', { name: 'Add term' }).hasAttribute('disabled')).toBe(true);
  fireEvent.change(screen.getByPlaceholderText(`Source term (${glossary.source_lang})`), { target: { value: 'source' } });
  const target = screen.getByPlaceholderText(`Target term (${glossary.target_lang})`);
  fireEvent.change(target, { target: { value: 'target' } });
  fireEvent.keyDown(target, { key: 'Enter' });
  await act(async () => {});
  expect(add).toHaveBeenCalledWith(glossary.id, 'source', 'target');
  expect((target as HTMLInputElement).value).toBe('');
});
