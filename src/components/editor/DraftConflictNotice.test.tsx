import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useEditorStore } from '../../stores/editorStore';
import { DraftConflictNotice } from './DraftConflictNotice';

beforeEach(() => {
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useEditorStore.setState({ committedConflict: 'Saved translation changed.', editingTarget: 'My preserved draft', isDirty: true });
});
afterEach(cleanup);

it('shows nothing when there is no conflict', () => {
  useEditorStore.setState({ committedConflict: null });
  render(<DraftConflictNotice />);
  expect(screen.queryByRole('button')).toBeNull();
});

it('lets the user review and copy the preserved draft without discarding it', async () => {
  const copy = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: copy } });
  render(<DraftConflictNotice />);
  fireEvent.click(screen.getByRole('button', { name: 'Review draft' }));
  expect((screen.getByRole('textbox', { name: 'Your unsaved draft' }) as HTMLTextAreaElement).readOnly).toBe(true);
  fireEvent.click(screen.getByRole('button', { name: 'Copy draft' }));
  await screen.findByText('Draft copied.');
  expect(copy).toHaveBeenCalledWith('My preserved draft');
  expect(useEditorStore.getState().isDirty).toBe(true);
});

it('keeps the draft available when copying fails', async () => {
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: vi.fn().mockRejectedValue(new Error('Unavailable')) } });
  render(<DraftConflictNotice />);
  fireEvent.click(screen.getByRole('button', { name: 'Review draft' }));
  fireEvent.click(screen.getByRole('button', { name: 'Copy draft' }));
  await screen.findByText('Could not copy. Select the draft text and copy it manually.');
  expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('My preserved draft');
});

it('requires confirmation, prevents duplicate reloads, and retains newer text on failure', async () => {
  let finish!: (result: boolean) => void;
  const discard = vi.fn(() => new Promise<boolean>(resolve => { finish = resolve; }));
  useEditorStore.setState({ discardConflictedDraft: discard });
  render(<DraftConflictNotice />);
  fireEvent.click(screen.getByRole('button', { name: 'Review draft' }));
  fireEvent.click(screen.getByRole('button', { name: 'Discard draft and reload…' }));
  expect(discard).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Discard and reload' }));
  expect(screen.getByRole('button', { name: /Discard and reload/ }).hasAttribute('disabled')).toBe(true);
  act(() => useEditorStore.setState({ editingTarget: 'Newer typing' }));
  await act(async () => finish(false));
  await screen.findByText('Could not reload safely. Your draft is still here. Try again.');
  expect((screen.getByRole('textbox', { name: 'Your unsaved draft' }) as HTMLTextAreaElement).value).toBe('Newer typing');
  expect(useEditorStore.getState().isDirty).toBe(true);
  expect(discard).toHaveBeenCalledTimes(1);
});

it('closes recovery only after a successful discard and reload', async () => {
  useEditorStore.setState({ discardConflictedDraft: vi.fn().mockResolvedValue(true) });
  render(<DraftConflictNotice />);
  fireEvent.click(screen.getByRole('button', { name: 'Review draft' }));
  fireEvent.click(screen.getByRole('button', { name: 'Discard draft and reload…' }));
  fireEvent.click(screen.getByRole('button', { name: 'Discard and reload' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
});
