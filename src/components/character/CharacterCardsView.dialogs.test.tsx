import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { CharacterCardEditor } from './CharacterCardEditor';
import { CharacterCardsView } from './CharacterCardsView';
import { useCharacterCardStore } from '../../stores/characterCardStore';
import { useEditorStore } from '../../stores/editorStore';
import { useKeyboardShortcuts } from '../../hooks/useKeyboardShortcuts';
import type { CharacterCardGroup } from '../../types/characterCard';

const groups = [{ id: 'cast', name: 'Cast' }] as CharacterCardGroup[];
function Shortcuts() { useKeyboardShortcuts(); return null; }
beforeEach(() => {
  useCharacterCardStore.setState(useCharacterCardStore.getInitialState(), true);
  useCharacterCardStore.setState({ groups, setProjectId: vi.fn() });
  useEditorStore.setState(useEditorStore.getInitialState(), true);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('gives the character editor dialog semantics and blocks background confirmation', () => {
  const confirmSegment = vi.fn();
  const close = vi.fn();
  useEditorStore.setState({ confirmSegment });
  render(<><Shortcuts /><CharacterCardEditor card={null} groups={groups} selectedGroupId="cast" onClose={close} /></>);
  expect(screen.getByRole('dialog', { name: 'New Character' }).getAttribute('aria-modal')).toBe('true');
  fireEvent.keyDown(screen.getByPlaceholderText('e.g., Sir Reginald'), { key: 'Enter', ctrlKey: true });
  expect(confirmSegment).not.toHaveBeenCalled();
  fireEvent.keyDown(screen.getByPlaceholderText('e.g., Sir Reginald'), { key: 'Escape' });
  expect(close).toHaveBeenCalledOnce();
});

it('keeps entered character fields after a failed save', async () => {
  useCharacterCardStore.setState({ createCard: vi.fn().mockRejectedValue(new Error('Offline')) });
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const close = vi.fn();
  render(<CharacterCardEditor card={null} groups={groups} selectedGroupId="cast" onClose={close} />);
  fireEvent.change(screen.getByPlaceholderText('e.g., Sir Reginald'), { target: { value: 'Ada' } });
  fireEvent.click(screen.getByRole('button', { name: 'Create Character' }));
  await waitFor(() => expect(useCharacterCardStore.getState().createCard).toHaveBeenCalled());
  expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'Could not save character. Your changes are still here. Try again.');
  expect(close).not.toHaveBeenCalled();
  expect((screen.getByPlaceholderText('e.g., Sir Reginald') as HTMLInputElement).value).toBe('Ada');
});

it('freezes character editing and dismissal while saving, then allows retry after failure', async () => {
  let reject!: (error: Error) => void;
  const save = vi.fn().mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; })).mockResolvedValue({});
  useCharacterCardStore.setState({ createCard: save });
  const close = vi.fn();
  render(<CharacterCardEditor card={null} groups={groups} selectedGroupId="cast" onClose={close} />);
  const name = screen.getByLabelText('Character Name');
  fireEvent.change(name, { target: { value: 'Ada' } });
  fireEvent.click(screen.getByRole('button', { name: 'Create Character' }));
  expect(name.matches(':disabled')).toBe(true);
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
  expect(close).not.toHaveBeenCalled();
  await act(async () => reject(new Error('Offline')));
  expect(name.matches(':disabled')).toBe(false);
  expect((name as HTMLInputElement).value).toBe('Ada');
  fireEvent.click(screen.getByRole('button', { name: 'Create Character' }));
  await waitFor(() => expect(close).toHaveBeenCalledOnce());
});

it('requires shared confirmation before deleting a group and preserves cancellation', async () => {
  const remove = vi.fn().mockRejectedValueOnce(new Error('Offline')).mockResolvedValue(undefined);
  useCharacterCardStore.setState({ deleteGroup: remove });
  render(<CharacterCardsView />);
  fireEvent.click(screen.getByLabelText('Delete group'));
  expect(screen.getByRole('dialog', { name: 'Delete group?' })).toBeTruthy();
  expect(remove).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(remove).not.toHaveBeenCalled();
  fireEvent.click(screen.getByLabelText('Delete group'));
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Delete group' }));
  expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'Could not delete. Try again.');
  expect(screen.getByRole('dialog', { name: 'Delete group?' })).toBeTruthy();
  fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Delete group' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
});

it('opens the new group as a named dialog and closes it with Escape', () => {
  render(<CharacterCardsView />);
  fireEvent.click(screen.getByTitle('Create new group'));
  expect(screen.getByRole('dialog', { name: 'Create New Group' })).toBeTruthy();
  fireEvent.keyDown(screen.getByPlaceholderText('e.g., Fantasy RPG Project'), { key: 'Escape' });
  expect(screen.queryByRole('dialog')).toBeNull();
});
