import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { PromptsView } from './PromptsView';
import { usePromptStore } from '../../stores/promptStore';
import { promptApi, BUILTIN_PROMPTS } from '../../lib/promptApi';

beforeEach(() => {
  usePromptStore.setState({ prompts: [BUILTIN_PROMPTS[0]!], selectedPrompt: BUILTIN_PROMPTS[0]!, promptVersions: [], isLoading: false, isSaving: false, error: null, searchQuery: '', modelTargetFilter: 'all' });
  vi.spyOn(promptApi, 'listPrompts').mockResolvedValue([BUILTIN_PROMPTS[0]!]);
  vi.spyOn(promptApi, 'getPromptVersions').mockResolvedValue([]);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('keeps duplicate naming available after a failed request and closes only after retry succeeds', async () => {
  vi.spyOn(promptApi, 'duplicatePrompt').mockRejectedValueOnce(new Error('Copy failed')).mockResolvedValueOnce({ ...BUILTIN_PROMPTS[0]!, id: 'copy', name: 'My copy' });
  render(<PromptsView />);
  fireEvent.click(await screen.findByRole('button', { name: 'Duplicate to Edit' }));
  const dialog = screen.getByRole('dialog', { name: 'Duplicate Prompt' });
  fireEvent.change(within(dialog).getByRole('textbox', { name: 'New prompt name' }), { target: { value: 'My copy' } });
  fireEvent.click(within(dialog).getByRole('button', { name: 'Duplicate' }));
  expect(await within(dialog).findByRole('alert')).toHaveProperty('textContent', 'Copy failed');
  expect(within(dialog).getByRole('textbox')).toHaveProperty('value', 'My copy');
  fireEvent.click(within(dialog).getByRole('button', { name: 'Duplicate' }));
  await screen.findByText('My copy');
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('requires confirmation before deleting a user prompt', async () => {
  const userPrompt = { ...BUILTIN_PROMPTS[0]!, id: 'user', name: 'User prompt', is_builtin: false };
  vi.mocked(promptApi.listPrompts).mockResolvedValue([userPrompt]);
  vi.spyOn(promptApi, 'deletePrompt').mockResolvedValue();
  usePromptStore.setState({ prompts: [userPrompt], selectedPrompt: userPrompt });
  render(<PromptsView />);
  fireEvent.click(await screen.findByRole('button', { name: 'Delete' }));
  const dialog = screen.getByRole('dialog', { name: 'Delete prompt' });
  expect(usePromptStore.getState().prompts).toHaveLength(1);
  fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
  expect(usePromptStore.getState().prompts).toHaveLength(1);
  expect(screen.queryByRole('dialog')).toBeNull();
});
