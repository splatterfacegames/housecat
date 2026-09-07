import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { TMPanel } from './TMPanel';
import { tmApi } from '../../lib/api';
import { registerEditorIntentDispatcher } from '../../lib/editorCommands';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import { useUIStore } from '../../stores/uiStore';
import type { Project, ProjectFile, Segment, TmMatch } from '../../types';

const segment = (id: string) => ({ id, project_id: 'p', file_id: 'f', source: 'Same source', target: 'Saved' } as Segment);
const result: TmMatch = { tu: { id: 'tu', source: 'Same source', target: 'TM translation', metadata: { properties: {} } } as TmMatch['tu'], match_percentage: 100, match_type: 'exact' };
beforeEach(() => {
  useProjectStore.setState({ currentProject: { id: 'p' } as Project, currentFile: { id: 'f' } as ProjectFile });
  useEditorStore.setState({ currentSegment: segment('s1'), editingTarget: 'Saved', isDirty: false, error: null });
  useTmStore.getState().clearMatches();
  useUIStore.setState({ tmPanelTab: 'matches' });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

async function lookup() {
  vi.spyOn(tmApi, 'findMatches').mockResolvedValue([result]);
  await useTmStore.getState().findMatches('Same source', 'en', 'ja', [], 'p', undefined, undefined, 's1');
}

it('routes a TM insertion to the owner without creating a detached draft', async () => {
  await lookup();
  const dispatch = vi.fn().mockResolvedValue(undefined);
  const unregister = registerEditorIntentDispatcher(dispatch);
  try {
    render(<TMPanel />);
    await act(async () => fireEvent.click(screen.getByTitle('Insert (Ctrl+Num)')));
    expect(dispatch).toHaveBeenCalledWith({ type: 'insert-text', text: 'TM translation' });
    expect(useEditorStore.getState().editingTarget).toBe('Saved');
    expect(useEditorStore.getState().isDirty).toBe(false);
  } finally { unregister(); }
});

for (const changed of ['project', 'file', 'segment']) {
  it(`rejects a delayed TM result after the ${changed} changes`, async () => {
    let resolve!: (matches: TmMatch[]) => void;
    vi.spyOn(tmApi, 'findMatches').mockReturnValue(new Promise(done => { resolve = done; }));
    const pending = useTmStore.getState().findMatches('Same source', 'en', 'ja', [], 'p', undefined, undefined, 's1');
    if (changed === 'project') useProjectStore.setState({ currentProject: { id: 'other' } as Project });
    if (changed === 'file') useProjectStore.setState({ currentFile: { id: 'other' } as ProjectFile });
    if (changed === 'segment') useEditorStore.setState({ currentSegment: segment('s2') });
    resolve([result]); await pending;
    render(<TMPanel />);
    await act(async () => fireEvent.click(screen.getByTitle('Insert (Ctrl+Num)')));
    expect(screen.getByRole('alert').textContent).toContain('selection changed');
    expect(useEditorStore.getState().editingTarget).toBe('Saved');
  });
}

it('does not run a concordance search on the Enter that commits an IME candidate', async () => {
  const search = vi.spyOn(tmApi, 'concordanceSearch').mockResolvedValue([]);
  useProjectStore.setState({ currentProject: { id: 'p', source_lang: 'ja', target_lang: 'en', settings: { tm_ids: [] } } as unknown as Project });
  useUIStore.setState({ tmPanelTab: 'concordance' });
  render(<TMPanel />);
  const input = screen.getByPlaceholderText('Search TM...');
  fireEvent.change(input, { target: { value: '日本' } });
  fireEvent.keyDown(input, { key: 'Enter', isComposing: true });
  expect(search).not.toHaveBeenCalled();
  fireEvent.change(input, { target: { value: '日本語' } });
  await act(async () => fireEvent.keyDown(input, { key: 'Enter' }));
  expect(search).toHaveBeenCalledOnce();
  expect(search.mock.calls[0]![0]).toBe('日本語');
});

it('shows an owner rejection in the tool panel', async () => {
  await lookup();
  const unregister = registerEditorIntentDispatcher(async () => { throw new Error('Owner disconnected'); });
  try {
    render(<TMPanel />);
    await act(async () => fireEvent.click(screen.getByTitle('Insert (Ctrl+Num)')));
    expect(screen.getByRole('alert').textContent).toContain('Owner disconnected');
  } finally { unregister(); }
});
