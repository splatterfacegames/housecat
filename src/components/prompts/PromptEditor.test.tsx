import { useState } from 'react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { PromptEditor } from './PromptEditor';
import { usePromptStore } from '../../stores/promptStore';
import { useProjectStore } from '../../stores/projectStore';
import { useKeyboardShortcuts } from '../../hooks/useKeyboardShortcuts';
import { registerEditorIntentDispatcher } from '../../lib/editorCommands';
import { promptApi, BUILTIN_PROMPTS } from '../../lib/promptApi';

beforeEach(() => {
  useProjectStore.setState({ currentProject: null, currentFile: null });
  usePromptStore.setState({ prompts: [], promptVersions: [], isSaving: false, error: null });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('owns keyboard input and restores focus when Escape closes the editor', async () => {
  function Harness() {
    useKeyboardShortcuts();
    const [open, setOpen] = useState(false);
    return <><button onClick={() => setOpen(true)}>Create</button>{open && <PromptEditor prompt={null} onClose={() => setOpen(false)} onSave={() => setOpen(false)} />}</>;
  }
  const dispatch = vi.fn();
  const remove = registerEditorIntentDispatcher(dispatch);
  try {
    render(<Harness />);
    const trigger = screen.getByRole('button', { name: 'Create' });
    trigger.focus();
    fireEvent.click(trigger);
    expect(screen.getByRole('dialog', { name: 'Create New Prompt' })).toBeTruthy();
    const input = screen.getByRole('textbox', { name: 'Prompt Name' });
    fireEvent.keyDown(input, { key: 'Enter', ctrlKey: true });
    expect(dispatch).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(document.activeElement).toBe(trigger);
  } finally { remove(); }
});

it('retains authored text after a failed save and allows retry', async () => {
  vi.spyOn(promptApi, 'createPrompt').mockRejectedValueOnce(new Error('Storage unavailable')).mockResolvedValueOnce({ ...BUILTIN_PROMPTS[0]!, id: 'created', name: 'My prompt', user_template: 'Translate {source}' });
  function Harness() {
    const [saved, setSaved] = useState(false);
    return saved ? <p>Saved successfully</p> : <PromptEditor prompt={null} onClose={() => {}} onSave={() => setSaved(true)} />;
  }
  render(<Harness />);
  fireEvent.change(screen.getByRole('textbox', { name: 'Prompt Name' }), { target: { value: 'My prompt' } });
  fireEvent.change(screen.getByRole('textbox', { name: 'User Template' }), { target: { value: 'Translate {source}' } });
  fireEvent.click(screen.getByRole('button', { name: 'Create Prompt' }));
  expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'Storage unavailable');
  expect(screen.getByRole('textbox', { name: 'User Template' })).toHaveProperty('value', 'Translate {source}');
  fireEvent.click(screen.getByRole('button', { name: 'Create Prompt' }));
  expect(await screen.findByText('Saved successfully')).toBeTruthy();
  expect(usePromptStore.getState().prompts[0]?.name).toBe('My prompt');
});
