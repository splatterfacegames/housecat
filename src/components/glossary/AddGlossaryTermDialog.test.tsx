import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { AddGlossaryTermDialog } from './AddGlossaryTermDialog';
import { glossaryApi } from '../../lib/api';
import { mockGlossaries, mockGlossaryEntries, mockProjects } from '../../lib/mockData';
import { useProjectStore } from '../../stores/projectStore';

beforeEach(() => {
  useProjectStore.setState({ currentProject: mockProjects[0]! });
  vi.spyOn(glossaryApi, 'list').mockResolvedValue([mockGlossaries[0]!]);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });
const fill = (source = 'Source', target = 'Target') => {
  fireEvent.change(screen.getByLabelText(/Source Term/), { target: { value: source } });
  fireEvent.change(screen.getByLabelText(/Target Term/), { target: { value: target } });
};
const submit = () => fireEvent.keyDown(screen.getByLabelText(/Target Term/), { key: 'Enter', ctrlKey: true });

it('allows only one submission while repeated Ctrl+Enter is pressed', async () => {
  let complete!: () => void;
  const add = vi.spyOn(glossaryApi, 'addEntry').mockImplementation(() => new Promise(resolve => { complete = () => resolve(mockGlossaryEntries[0]!); }));
  render(<AddGlossaryTermDialog isOpen onClose={vi.fn()} />);
  await act(async () => {});
  fill(); submit(); submit();
  const writes = add.mock.calls.length;
  await act(async () => complete());
  expect(writes).toBe(1);
  expect((screen.getByLabelText(/Source Term/) as HTMLInputElement).value).toBe('');
});

it('does not let an older session clear a reopened draft or finish its newer submission', async () => {
  const completions: Array<() => void> = [];
  vi.spyOn(glossaryApi, 'addEntry').mockImplementation(() => new Promise(resolve => { completions.push(() => resolve(mockGlossaryEntries[0]!)); }));
  const close = vi.fn();
  const view = render(<AddGlossaryTermDialog isOpen onClose={close} />);
  await act(async () => {});
  fill(); submit();
  view.rerender(<AddGlossaryTermDialog isOpen={false} onClose={close} />);
  view.rerender(<AddGlossaryTermDialog isOpen onClose={close} />);
  await act(async () => {});
  fill('Next source', 'Next target'); submit();
  await act(async () => completions[0]!());
  expect((screen.getByLabelText(/Source Term/) as HTMLInputElement).value).toBe('Next source');
  expect(screen.getByRole('button', { name: 'Adding...' }).hasAttribute('disabled')).toBe(true);
  expect(screen.queryByText(/Term added successfully/)).toBeNull();
  await act(async () => completions[1]!());
});

it('preserves new typing in the same session while an earlier term is being added', async () => {
  let complete!: () => void;
  vi.spyOn(glossaryApi, 'addEntry').mockImplementation(() => new Promise(resolve => { complete = () => resolve(mockGlossaryEntries[0]!); }));
  render(<AddGlossaryTermDialog isOpen onClose={vi.fn()} />);
  await act(async () => {});
  fill(); submit(); fill('New source', 'New target');
  await act(async () => complete());
  expect((screen.getByLabelText(/Source Term/) as HTMLInputElement).value).toBe('New source');
  expect((screen.getByLabelText(/Target Term/) as HTMLInputElement).value).toBe('New target');
});

it('retains a failed entry and permits retry', async () => {
  vi.spyOn(glossaryApi, 'addEntry').mockRejectedValueOnce(new Error('Database busy')).mockResolvedValueOnce(mockGlossaryEntries[0]!);
  render(<AddGlossaryTermDialog isOpen onClose={vi.fn()} />);
  await act(async () => {});
  fill(); submit();
  expect(await screen.findByText('Database busy')).toBeTruthy();
  expect((screen.getByLabelText(/Source Term/) as HTMLInputElement).value).toBe('Source');
  submit();
  expect(await screen.findByText(/Term added successfully/)).toBeTruthy();
});
