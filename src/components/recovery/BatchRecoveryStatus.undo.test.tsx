import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useEditorStore, type RecoveredPropagationResult } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { registerEditorAuthority } from '../../lib/editorAuthority';
import { getPropagationUndoCandidate } from '../../lib/propagationUndo';
import { batchEditApi } from '../../lib/batchEditApi';
import { createHousecatActions } from '../workspace/actions';
import { SegmentGrid } from '../editor/SegmentGrid';
import { BatchRecoveryStatus } from './BatchRecoveryStatus';
import type { BatchRecoveryPhase } from '../../types/batchRecovery';
import type { SegmentSnapshot } from '../../types/operation';

// Keep the real toolbar, stores, and exact-candidate helper; no virtual rows are
// needed to verify that dismissing presentation leaves the live undo route.
vi.mock('../editor/AutoSizer', () => ({ default: () => null }));

const snapshot = (revision: number): SegmentSnapshot => ({
  segment_id: 'target', revision, target: revision ? 'Translated' : '', status: 'draft',
  locked: false, staged: false, notes: [], match_info: null,
  voice: { speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null },
  modified_by: null,
});
const original: RecoveredPropagationResult = {
  recovered: true, kind: 'grid', projectId: 'project', scopeFileId: null,
  operationId: 'original', operationToken: 'recovery-token', projectSessionToken: 7,
  donorIdentities: [{ project_id: 'project', file_id: 'file', segment_id: 'donor' }],
  targetIdentities: [{ projectId: 'project', fileId: 'file', segmentId: 'target' }],
  changedTargetIdentities: [{ projectId: 'project', fileId: 'file', segmentId: 'target' }],
  receipt: { changes: [{ segment_id: 'target', changed: true, before: snapshot(0), after: snapshot(1) }] },
  count: 1,
};
const recovery: BatchRecoveryPhase = {
  phase: 'ready', projectId: 'project', projectSessionToken: 7,
  notices: [{ operationId: 'original', kind: 'grid', acknowledgedAt: '2026-09-09T00:00:00Z',
    outcome: { applied: { operation_id: 'original', value: original.receipt } } }],
  latestUndo: { operationId: 'original', undoState: { state: 'ready' } },
};
let release: () => void;
beforeEach(() => {
  release = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
  useEditorStore.setState(useEditorStore.getInitialState());
  useProjectStore.setState({ currentProject: { id: 'project', settings: { glossary_ids: [] } } as never,
    currentFile: null, isTransitioning: false });
  vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockReturnValue(7);
  useEditorStore.setState({ lastPropagation: original, batchRecovery: recovery });
  vi.spyOn(batchEditApi, 'acknowledgeBatchOperation');
  vi.spyOn(useEditorStore.getState(), 'undoLastPropagation').mockImplementation(async expected => {
    expect(expected).toBe(original);
    useEditorStore.setState({ lastPropagation: null });
    return { operation_id: 'undo-original', outcome: { applied: {
      operation_id: 'undo-original', value: { changes: [] },
    } } };
  });
});
afterEach(() => { cleanup(); release(); vi.restoreAllMocks(); });

it.each(['toolbar', 'palette'])('keeps the exact recovered undo available through the %s after complete dismissal', async route => {
  const action = createHousecatActions().find(value => value.id === 'undo-propagation')!;
  render(<><BatchRecoveryStatus recovery={recovery} onRetry={vi.fn()} /><SegmentGrid /></>);
  const before = useEditorStore.getState();
  fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
  expect(screen.queryByRole('region', { name: 'Batch recovery status' })).toBeNull();
  expect(useEditorStore.getState()).toBe(before);
  expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  expect(getPropagationUndoCandidate()?.propagation).toBe(original);
  expect(action.disabled).not.toBe(true);
  const toolbar = screen.getByRole('button', { name: 'Undo propagation' }) as HTMLButtonElement;
  expect(toolbar.disabled).toBe(false);
  if (route === 'toolbar') fireEvent.click(toolbar);
  else await act(async () => { await action.onInvoke(); });
  await waitFor(() => expect(useEditorStore.getState().undoLastPropagation).toHaveBeenCalledTimes(1));
  expect(useEditorStore.getState().undoLastPropagation).toHaveBeenCalledWith(original);
  expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
});

it('does not let a palette action captured before dismissal undo a newer propagation', async () => {
  const action = createHousecatActions().find(value => value.id === 'undo-propagation')!;
  render(<BatchRecoveryStatus recovery={recovery} onRetry={vi.fn()} />);
  fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
  const newer = { ...original, operationId: 'newer', operationToken: 'newer-token' };
  useEditorStore.setState({ lastPropagation: newer });
  await action.onInvoke();
  expect(useEditorStore.getState().undoLastPropagation).not.toHaveBeenCalled();
  expect(useEditorStore.getState().lastPropagation).toBe(newer);
  expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
});
