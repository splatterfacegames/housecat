import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const findMatchingTerms = vi.hoisted(() => vi.fn());
const state = vi.hoisted(() => ({
  editor: { currentSegment: null as null },
  project: { id: 'project-a', settings: { glossary_ids: [] as string[] } },
}));

vi.mock('../../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => ({ currentSegment: state.editor.currentSegment, selectionGeneration: 1, selectionToken: 'selection-a' }), {
    getState: () => ({ currentSegment: state.editor.currentSegment, selectionGeneration: 1, selectionToken: 'selection-a' }),
  }),
}));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({ currentProject: state.project }), {
    getState: () => ({ currentProject: state.project }),
  }),
}));
vi.mock('../../stores/uiStore', () => ({
  useUIStore: () => ({ openAddGlossaryTermModal: vi.fn() }),
}));
vi.mock('../../lib/api', () => ({ glossaryApi: { findMatchingTerms } }));

import { GlossaryPanel } from './GlossaryPanel';

beforeEach(() => {
  state.project.id = 'project-a';
  state.project.settings.glossary_ids = [];
  findMatchingTerms.mockReset();
});

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('rejects a search result after glossary settings change on the same panel', async () => {
  let resolveSearch!: (terms: unknown[]) => void;
  findMatchingTerms.mockReturnValueOnce(new Promise(resolve => { resolveSearch = resolve; }));
  state.project.settings.glossary_ids = ['g1'];
  const view = render(<GlossaryPanel />);

  const input = screen.getByPlaceholderText('Search terms...');
  fireEvent.change(input, { target: { value: 'hello' } });
  fireEvent.keyDown(input, { key: 'Enter' });

  // The settings replacement invalidates both the request and the rendered
  // result surface synchronously, before the old promise can settle.
  state.project.settings.glossary_ids = ['g2'];
  view.rerender(<GlossaryPanel />);
  expect(screen.queryByText('bonjour')).toBeNull();

  resolveSearch([{ id: 'g1-term', source_term: 'hello', target_term: 'bonjour', status: 'approved' }]);
  await Promise.resolve();
  expect(screen.queryByText('bonjour')).toBeNull();
});

it('hides settled search results immediately after switching projects', async () => {
  findMatchingTerms.mockResolvedValueOnce([{ id: 'g1-term', source_term: 'hello', target_term: 'bonjour', status: 'approved' }]);
  state.project.settings.glossary_ids = ['g1'];
  const view = render(<GlossaryPanel />);
  const input = screen.getByPlaceholderText('Search terms...');
  fireEvent.change(input, { target: { value: 'hello' } });
  fireEvent.keyDown(input, { key: 'Enter' });
  await waitFor(() => expect(screen.getByText('bonjour')).toBeTruthy());

  state.project.id = 'project-b';
  view.rerender(<GlossaryPanel />);
  expect(screen.queryByText('bonjour')).toBeNull();
  expect((screen.getByPlaceholderText('Search terms...') as HTMLInputElement).value).toBe('');
});
