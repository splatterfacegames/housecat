import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { glossaryApi } from '../../lib/api';
import { mockGlossaryEntries, mockProjects, mockSegments } from '../../lib/mockData';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import type { GlossaryEntry } from '../../types';
import { AutoComplete } from './AutoComplete';

function deferred() {
  let resolve!: (entries: GlossaryEntry[]) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<GlossaryEntry[]>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function renderAutocomplete() {
  return render(<AutoComplete isOpen currentText="" cursorPosition={0}
    onSelect={vi.fn()} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
}

const latestEntry = { ...mockGlossaryEntries[0]!, target_term: 'Latest suggestion' };
const staleEntry = { ...mockGlossaryEntries[0]!, target_term: 'Stale suggestion' };

describe('autocomplete glossary request lifecycle', () => {
  beforeEach(() => {
    useEditorStore.setState(useEditorStore.getInitialState(), true);
    useProjectStore.setState(useProjectStore.getInitialState(), true);
    useTmStore.setState(useTmStore.getInitialState(), true);
    useEditorStore.setState({ currentSegment: mockSegments[0]! });
    useProjectStore.setState({ currentProject: mockProjects[0]! });
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });
  it('does not refetch for equivalent committed rows and glossary settings', async () => {
    const find = vi.spyOn(glossaryApi, 'findMatchingTerms').mockResolvedValue([latestEntry]);
    renderAutocomplete(); await act(async () => {});
    act(() => {
      useEditorStore.setState({ currentSegment: { ...mockSegments[0]!, revision: 20 } });
      useProjectStore.setState({ currentProject: { ...mockProjects[0]!, settings: { ...mockProjects[0]!.settings, glossary_ids: [...mockProjects[0]!.settings.glossary_ids!] } } });
    });
    await act(async () => {});
    expect(find).toHaveBeenCalledOnce(); expect(screen.getByText('Latest suggestion')).toBeTruthy();
  });

  it.each(['resolve', 'reject'] as const)('ignores an obsolete request that settles with %s after the next segment', async (outcome) => {
    const stale = deferred();
    const latest = deferred();
    vi.spyOn(glossaryApi, 'findMatchingTerms')
      .mockReturnValueOnce(stale.promise).mockReturnValueOnce(latest.promise);
    renderAutocomplete();
    act(() => useEditorStore.setState({ currentSegment: mockSegments[1]! }));
    await act(async () => latest.resolve([latestEntry]));
    expect(screen.getByText('Latest suggestion')).toBeTruthy();

    await act(async () => {
      if (outcome === 'resolve') stale.resolve([staleEntry]);
      else stale.reject(new Error('Old request failed'));
    });

    expect(screen.getByText('Latest suggestion')).toBeTruthy();
    expect(screen.queryByText('Stale suggestion')).toBeNull();
  });

  it('does not restore glossary suggestions after leaving the project', async () => {
    const pending = deferred();
    vi.spyOn(glossaryApi, 'findMatchingTerms').mockReturnValue(pending.promise);
    renderAutocomplete();
    act(() => useProjectStore.setState({ currentProject: null }));
    await act(async () => pending.resolve([staleEntry]));
    expect(screen.queryByText('Stale suggestion')).toBeNull();
  });

  it.each(['resolve', 'reject'] as const)('allows a pending request to %s after unmount', async (outcome) => {
    const pending = deferred();
    vi.spyOn(glossaryApi, 'findMatchingTerms').mockReturnValue(pending.promise);
    const view = renderAutocomplete();
    view.unmount();
    await act(async () => {
      if (outcome === 'resolve') pending.resolve([staleEntry]);
      else pending.reject(new Error('Request failed after unmount'));
    });
    expect(view.container.childElementCount).toBe(0);
  });
});
