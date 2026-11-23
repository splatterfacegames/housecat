import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { GridPropagationResult, UndoablePropagation } from '../../stores/editorStore';
import { registerEditorAuthority } from '../../lib/editorAuthority';

const state = vi.hoisted(() => ({
  editor: {
    segments: [], filteredSegments: [], currentSegmentIndex: -1, selectSegment: vi.fn(),
    filterStatus: 'all', setFilterStatus: vi.fn(), filterMatchType: 'all', setFilterMatchType: vi.fn(),
    filterQaIssues: false, setFilterQaIssues: vi.fn(), qaLoading: false, loadQaResults: vi.fn(async () => true),
    segmentsWithQaIssues: new Set<string>(), searchQuery: '', setSearchQuery: vi.fn(),
    batchPropagate: vi.fn<() => Promise<GridPropagationResult>>(),
    undoLastPropagation: vi.fn(async () => undefined),
    confirmAllSegments: vi.fn(async () => ({ confirmed: 0, skipped: 0, failed: 0 })),
    clearAllTargets: vi.fn(async () => ({ cleared: 0, skipped: 0, failed: 0 })),
    selectionOwnerToken: 'selection-a', lastPropagation: null as UndoablePropagation | null,
    pendingUndoOperation: null, pendingPropagationOperation: null, error: null as string | null,
    pendingGridPropagationOperation: null,
  },
  project: { currentProject: { id: 'project-a', settings: { glossary_ids: [] as string[] } }, currentFile: null, sessionToken: 1 },
  toast: { success: vi.fn(() => 'success-toast'), warning: vi.fn(() => 'warning-toast'), error: vi.fn(() => 'error-toast'), info: vi.fn(() => 'info-toast') },
}));

vi.mock('../../stores/editorStore', () => ({ useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }) }));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({ currentProject: state.project.currentProject, currentFile: state.project.currentFile, getProjectSessionToken: () => state.project.sessionToken }),
    { getState: () => ({ currentProject: state.project.currentProject, currentFile: state.project.currentFile, getProjectSessionToken: () => state.project.sessionToken }) }),
}));
vi.mock('../../hooks/useGlossaryHighlight', () => ({ useGlossaryHighlight: () => ({ terms: [] }) }));
vi.mock('./AutoSizer', () => ({ default: () => null }));
vi.mock('./SegmentRow', () => ({ SegmentRow: () => null }));
vi.mock('../ui/Toast', () => ({ toast: state.toast }));

import { SegmentGrid } from './SegmentGrid';

let releaseAuthority: () => void;
beforeEach(() => {
  releaseAuthority = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
  state.editor.batchPropagate.mockReset();
  for (const toastMock of Object.values(state.toast)) toastMock.mockClear();
});
afterEach(() => { cleanup(); releaseAuthority(); });

it('reports protected present-empty recipients as kept, never as failed', async () => {
  const result: GridPropagationResult = {
    projectId: 'project-a', scopeFileId: null, projectSessionToken: 1, operationToken: 'token', selectionOwnerToken: 'selection-a',
    operationId: 'grid-operation-a', donorIdentities: [], targetIdentities: [], propagated: 1, kept: 2, skipped: 0, failed: 0,
    outcome: { kind: 'applied' },
  };
  state.editor.batchPropagate.mockImplementation(async () => { state.editor.lastPropagation = result; return result; });
  render(<SegmentGrid />);
  fireEvent.click(screen.getByRole('button', { name: 'Propagate all identical segments' }));
  await waitFor(() => expect(state.toast.success).toHaveBeenCalledWith('Propagated 1 segment; 2 kept', expect.objectContaining({ title: 'Batch Propagation Complete' })));
  expect(state.toast.warning).not.toHaveBeenCalled();
  expect(state.toast.error).not.toHaveBeenCalled();
});
