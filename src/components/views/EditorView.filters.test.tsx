import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { EditorView } from './EditorView';
import { useEditorWorkspaceData } from '../../hooks/useEditorWorkspaceData';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import { useVoiceStore } from '../../stores/voiceStore';
import { useUIStore } from '../../stores/uiStore';
import { mockProjects } from '../../lib/mockData';
import type { ProjectFile, Segment } from '../../types';

// Geometry belongs to native acceptance; keep the real grid controls and editor.
vi.mock('../editor/AutoSizer', () => ({ default: () => null }));
vi.mock('../editor/RightPanelToolbar', () => ({ EditorTools: () => null }));
const observe = vi.fn();
const loadSegments = vi.fn();
const loadProjectSegments = vi.fn();
const segment: Segment = {
  id: 'draft-row', revision: 0, file_id: 'file-one', project_id: 'proj-1', segment_number: 1,
  source: 'Welcome home', target: '', status: 'draft', locked: false, staged: false,
  metadata: { properties: {} }, notes: [], created_at: '', modified_at: '',
};
const file = { id: 'file-one', project_id: 'proj-1' } as ProjectFile;

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe = observe; disconnect() {} });
  observe.mockClear(); loadSegments.mockClear(); loadProjectSegments.mockClear();
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useUIStore.setState(useUIStore.getInitialState(), true);
  useProjectStore.setState(useProjectStore.getInitialState(), true);
  useTmStore.setState({ findMatches: vi.fn(), clearMatches: vi.fn(), currentMatches: [] });
  useVoiceStore.setState({ setProjectId: vi.fn() });
  useProjectStore.setState({ currentProject: { ...mockProjects[0]!, settings: { ...mockProjects[0]!.settings, glossary_ids: [] } }, currentFile: file });
  useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, currentSegmentIndex: 0, editingTarget: 'Unfinished translation', isDirty: true, loadSegments, loadProjectSegments });
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

it('keeps controls and the active draft when search has no results, then resets', () => {
  render(<EditorView />);
  fireEvent.change(screen.getByLabelText('Search source or target'), { target: { value: 'no such text' } });
  expect(screen.getByText('No segments match your filters or search')).toBeTruthy();
  expect(screen.getByLabelText('Segment status filter')).toBeTruthy();
  expect((screen.getByPlaceholderText('Enter translation...') as HTMLTextAreaElement).value).toBe('Unfinished translation');
  expect(useEditorStore.getState().currentSegmentIndex).toBe(-1);
  fireEvent.click(screen.getByRole('button', { name: 'Reset filters and search' }));
  expect(useEditorStore.getState().filteredSegments).toHaveLength(1);
  expect(useEditorStore.getState().editingTarget).toBe('Unfinished translation');
  expect(useEditorStore.getState().isDirty).toBe(true);
  expect(useEditorStore.getState().currentSegmentIndex).toBe(0);
  expect(screen.queryByText('No segments match your filters or search')).toBeNull();
});

it('preserves the draft through every filter family', () => {
  for (const filter of [() => useEditorStore.getState().setFilterStatus('approved'), () => useEditorStore.getState().setFilterMatchType('exact'), () => useEditorStore.getState().setFilterQaIssues(true)]) {
    filter();
    expect(useEditorStore.getState().currentSegment?.id).toBe(segment.id);
    expect(useEditorStore.getState().editingTarget).toBe('Unfinished translation');
    expect(useEditorStore.getState().isDirty).toBe(true);
  }
});

it('applies the toolbar select values and exposes the active QA filter', () => {
  useEditorStore.setState({ loadQaResults: vi.fn() });
  render(<EditorView />);
  fireEvent.change(screen.getByLabelText('Segment status filter'), { target: { value: 'approved' } });
  expect(useEditorStore.getState().filterStatus).toBe('approved');
  fireEvent.change(screen.getByLabelText('Match type filter'), { target: { value: 'exact' } });
  expect(useEditorStore.getState().filterMatchType).toBe('exact');
  fireEvent.click(screen.getByRole('button', { name: 'QA' }));
  expect(screen.getByRole('button', { name: 'QA Issues (0)' }).getAttribute('aria-pressed')).toBe('true');
  fireEvent.click(screen.getByRole('button', { name: 'Reset filters and search' }));
  expect(screen.getByRole('button', { name: 'QA' }).getAttribute('aria-pressed')).toBe('false');
  expect(useEditorStore.getState().editingTarget).toBe('Unfinished translation');
});

it('does not reload typed next-row work when delayed statistics replace project and file objects', async () => {
  // Match App's session-owned data effect alongside the editor panel.
  function EditorSession() {
    useEditorWorkspaceData(true);
    return <EditorView />;
  }
  render(<EditorSession />);
  expect(loadSegments).toHaveBeenCalledTimes(1);
  const next = { ...segment, id: 'next-row', segment_number: 2 };
  act(() => useEditorStore.setState({ currentSegment: next, editingTarget: 'Next row draft', isDirty: true }));
  await act(async () => {
    await Promise.resolve();
    const project = useProjectStore.getState().currentProject!;
    useProjectStore.setState({ currentProject: { ...project, stats: { ...project.stats, translated_segments: 1 } }, currentFile: { ...file } });
  });
  expect(loadSegments).toHaveBeenCalledTimes(1);
  expect(useEditorStore.getState().editingTarget).toBe('Next row draft');
  act(() => useProjectStore.setState({ currentFile: { ...file, id: 'file-two' } }));
  expect(loadSegments).toHaveBeenLastCalledWith('file-two');
  act(() => useProjectStore.setState({ currentFile: null, currentProject: mockProjects[1]! }));
  expect(loadProjectSegments).toHaveBeenLastCalledWith(mockProjects[1]!.id);
});

it('attaches workspace measurement when loaded segments replace the true empty state', () => {
  useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null });
  render(<EditorView />);
  expect(screen.getByText('No segments found')).toBeTruthy();
  expect(observe).not.toHaveBeenCalled();
  act(() => useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment }));
  expect(screen.getByLabelText('Search source or target')).toBeTruthy();
  expect(observe).toHaveBeenCalled();
});
