import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { glossaryApi } from '../../lib/api';
import { mockGlossaryEntries, mockProjects, mockSegments } from '../../lib/mockData';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import type { GlossaryEntry } from '../../types';
import { GlossaryPanel } from './GlossaryPanel';
import { useUIStore } from '../../stores/uiStore';
const entry = (target_term: string) => ({ ...mockGlossaryEntries[0]!, target_term });
function deferred() { let resolve!: (rows: GlossaryEntry[]) => void; const promise = new Promise<GlossaryEntry[]>(r => { resolve = r; }); return { promise, resolve }; }
beforeEach(() => {
  useEditorStore.setState({ currentSegment: mockSegments[0]! });
  useProjectStore.setState({ currentProject: mockProjects[0]! });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });
it('retains matches without fetching on committed row and settings identity refresh', async () => {
  const find = vi.spyOn(glossaryApi, 'findMatchingTerms').mockResolvedValue([entry('Retained')]);
  render(<GlossaryPanel />); await act(async () => {});
  act(() => { useEditorStore.setState({ currentSegment: { ...mockSegments[0]!, revision: 20 } });
    useProjectStore.setState({ currentProject: { ...mockProjects[0]!, settings: { ...mockProjects[0]!.settings, glossary_ids: [...mockProjects[0]!.settings.glossary_ids!] } } }); });
  await act(async () => {});
  expect(find).toHaveBeenCalledOnce(); expect(screen.getByText('Retained')).toBeTruthy();
});
it('drops a previous segment response and clears matches when glossary scope disappears', async () => {
  const old = deferred(); const fresh = deferred();
  vi.spyOn(glossaryApi, 'findMatchingTerms').mockReturnValueOnce(old.promise).mockReturnValueOnce(fresh.promise);
  render(<GlossaryPanel />);
  act(() => useEditorStore.setState({ currentSegment: mockSegments[1]! }));
  await act(async () => fresh.resolve([entry('Fresh')]));
  await act(async () => old.resolve([entry('Obsolete')]));
  expect(screen.getByText('Fresh')).toBeTruthy(); expect(screen.queryByText('Obsolete')).toBeNull();
  act(() => useProjectStore.setState({ currentProject: null })); expect(screen.queryByText('Fresh')).toBeNull();
});
it('ignores search results from a replaced query and from a closed project', async () => {
  const old = deferred(); const fresh = deferred(); const closed = deferred();
  vi.spyOn(glossaryApi, 'findMatchingTerms').mockResolvedValueOnce([]).mockReturnValueOnce(old.promise).mockReturnValueOnce(fresh.promise).mockReturnValueOnce(closed.promise);
  render(<GlossaryPanel />); await act(async () => {});
  const input = screen.getByPlaceholderText('Search terms...');
  fireEvent.change(input, { target: { value: 'old' } }); fireEvent.keyDown(input, { key: 'Enter' });
  fireEvent.change(input, { target: { value: 'fresh' } }); fireEvent.keyDown(input, { key: 'Enter' });
  await act(async () => fresh.resolve([entry('Fresh search')])); await act(async () => old.resolve([entry('Old search')]));
  expect(screen.getByText('Fresh search')).toBeTruthy(); expect(screen.queryByText('Old search')).toBeNull();
  fireEvent.keyDown(input, { key: 'Enter' }); act(() => useProjectStore.setState({ currentProject: null }));
  await act(async () => closed.resolve([entry('Closed project')])); expect(screen.queryByText('Closed project')).toBeNull();
});

it('ignores IME confirmation while searching and keeps the add-term action working', async () => {
  const find = vi.spyOn(glossaryApi, 'findMatchingTerms').mockResolvedValueOnce([]).mockResolvedValue([entry('Search result')]);
  useUIStore.setState({ addGlossaryTermModalOpen: false });
  render(<GlossaryPanel />); await act(async () => {});
  const input = screen.getByRole('textbox', { name: 'Search terms' });
  fireEvent.change(input, { target: { value: 'term' } });
  fireEvent.keyDown(input, { key: 'Enter', isComposing: true });
  expect(find).toHaveBeenCalledOnce();
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(await screen.findByText('Search result')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: /Add new term/ }));
  expect(useUIStore.getState().addGlossaryTermModalOpen).toBe(true);
});
