import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { MTPanel } from './MTPanel';
import { mtApi, secretsApi } from '../../lib/api';
import { registerEditorIntentDispatcher } from '../../lib/editorCommands';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useMtStore } from '../../stores/mtStore';
import type { Project, ProjectFile, Segment, TranslationResponse } from '../../types';

const segment = (id: string) => ({ id, project_id: 'p', file_id: 'f', source: 'Same source', target: 'Saved' } as Segment);
const result: TranslationResponse = { translated_text: 'MT translation', alternatives: ['Alternative'], provider: 'ollama' };
beforeEach(() => {
  useProjectStore.setState({ currentProject: { id: 'p', source_lang: 'en', target_lang: 'ja', settings: {} } as Project, currentFile: { id: 'f' } as ProjectFile });
  useEditorStore.setState({ currentSegment: segment('s1'), editingTarget: 'Saved', isDirty: false, error: null });
  useMtStore.getState().clearResult();
  useMtStore.setState({ provider: 'ollama', isTranslating: false });
  vi.spyOn(secretsApi, 'get').mockResolvedValue(null);
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

async function translate() {
  vi.spyOn(mtApi, 'translateWithOllama').mockResolvedValue(result);
  await act(async () => { render(<MTPanel />); });
  await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Translate with Ollama native' })));
}

it('routes the MT result and alternatives to the owner without mutating a detached draft', async () => {
  const dispatch = vi.fn().mockResolvedValue(undefined);
  const unregister = registerEditorIntentDispatcher(dispatch);
  try {
    await translate();
    await act(async () => fireEvent.click(screen.getByTitle('Insert (Ctrl+M)')));
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Alternative' })));
    expect(dispatch.mock.calls).toEqual([[{ type: 'insert-text', text: 'MT translation' }], [{ type: 'insert-text', text: 'Alternative' }]]);
    expect(useEditorStore.getState().editingTarget).toBe('Saved');
    expect(useEditorStore.getState().isDirty).toBe(false);
  } finally { unregister(); }
});

for (const changed of ['project', 'file', 'segment']) {
  it(`rejects a delayed MT result and alternative after the ${changed} changes`, async () => {
    let resolve!: (value: TranslationResponse) => void;
    vi.spyOn(mtApi, 'translateWithOllama').mockReturnValue(new Promise(done => { resolve = done; }));
    await act(async () => { render(<MTPanel />); });
    fireEvent.click(screen.getByRole('button', { name: 'Translate with Ollama native' }));
    act(() => {
      if (changed === 'project') useProjectStore.setState({ currentProject: { id: 'other', settings: {} } as Project });
      if (changed === 'file') useProjectStore.setState({ currentFile: { id: 'other' } as ProjectFile });
      if (changed === 'segment') useEditorStore.setState({ currentSegment: segment('s2') });
    });
    await act(async () => resolve(result));
    await act(async () => fireEvent.click(screen.getByTitle('Insert (Ctrl+M)')));
    expect(screen.getByRole('alert').textContent).toContain('selection changed');
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Alternative' })));
    expect(useEditorStore.getState().editingTarget).toBe('Saved');
    expect(screen.getByText('(outdated)')).toBeTruthy();
  });
}

it('shows an owner rejection when an MT insertion is refused', async () => {
  const unregister = registerEditorIntentDispatcher(async () => { throw new Error('Owner disconnected'); });
  try {
    await translate();
    await act(async () => fireEvent.click(screen.getByTitle('Insert (Ctrl+M)')));
    expect(screen.getByRole('alert').textContent).toContain('Owner disconnected');
  } finally { unregister(); }
});
