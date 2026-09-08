import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useEditorStore, type GridPropagationResult, type PropagationResult, type UndoablePropagation } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { registerEditorAuthority } from './editorAuthority';
import { getPropagationUndoCandidate, invokePropagationUndo } from './propagationUndo';
import type { BatchEditResponse } from '../types/batchOperation';

let release: () => void;
let session: number;
let allowed: boolean;
const direct = (operationId = 'direct'): PropagationResult => ({
  projectId: 'p', fileId: 'f', scopeFileId: null, sourceSegmentId: 'a',
  targetSegmentIds: ['b'], targetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 'b' }],
  translatedText: 'Donor', count: 1, operationId, operationToken: `token-${operationId}`, projectSessionToken: 1,
});
const grid = (): GridPropagationResult => ({
  projectId: 'p', scopeFileId: null, donorIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 'a' }],
  targetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 'b' }],
  propagated: 1, skipped: 0, failed: 0, operationId: 'grid', operationToken: 'token-grid',
  projectSessionToken: 1, selectionOwnerToken: 'owner', outcome: { kind: 'applied' },
});
const pendingUndo = (propagation: UndoablePropagation, uncertain = true) => ({
  request: { operation_id: 'undo-fixed', project_id: 'p', original_operation_id: propagation.operationId! },
  propagation, affectedKeys: [], originalOperationId: propagation.operationId!, uncertain,
  selectionToken: 0, ownerToken: 'owner', projectSessionToken: 1,
});
const applied: BatchEditResponse = { operation_id: 'undo-fixed',
  outcome: { applied: { operation_id: 'undo-fixed', value: { changes: [] } } } };
const candidate = () => {
  const value = getPropagationUndoCandidate();
  expect(value).not.toBeNull();
  return value!;
};

beforeEach(() => {
  session = 1; allowed = true;
  release = registerEditorAuthority({ canEdit: () => allowed, canSave: () => allowed });
  useEditorStore.setState(useEditorStore.getInitialState());
  useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, isTransitioning: false });
  vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
  vi.spyOn(useEditorStore.getState(), 'undoLastPropagation').mockResolvedValue(undefined);
});
afterEach(() => { release(); vi.restoreAllMocks(); });

it.each(['direct', 'grid'] as const)('captures and invokes the exact %s result object', async kind => {
  const propagation = kind === 'direct' ? direct() : grid();
  useEditorStore.setState({ lastPropagation: propagation });
  const captured = candidate();
  expect(captured.propagation).toBe(propagation);
  expect(captured.label).toBe('Undo propagation');
  vi.mocked(useEditorStore.getState().undoLastPropagation).mockImplementation(async expected => {
    expect(expected).toBe(propagation);
    useEditorStore.setState({ lastPropagation: null });
    return applied;
  });
  await expect(invokePropagationUndo(captured)).resolves.toMatchObject({ kind: 'applied' });
  expect(useEditorStore.getState().undoLastPropagation).toHaveBeenCalledTimes(1);
});

it('does not offer no-op, missing-ID, unknown-session or non-applied history', () => {
  const missingId = direct();
  delete missingId.operationId;
  const unknownSession = direct();
  delete unknownSession.projectSessionToken;
  for (const propagation of [{ ...direct(), count: 0 }, { ...grid(), propagated: 0 },
    missingId, unknownSession,
    { ...grid(), outcome: { kind: 'uncertain', message: 'lost response' } as const }]) {
    useEditorStore.setState({ lastPropagation: propagation });
    expect(getPropagationUndoCandidate()).toBeNull();
  }
});

it('does not retarget a stale candidate to a newer operation', async () => {
  useEditorStore.setState({ lastPropagation: direct() });
  const captured = candidate();
  useEditorStore.setState({ lastPropagation: direct('newer') });
  await expect(invokePropagationUndo(captured)).resolves.toEqual({ kind: 'stale' });
  expect(useEditorStore.getState().undoLastPropagation).not.toHaveBeenCalled();
});

it('rejects an old candidate after A-B-A reopen even when the same result remains loaded', async () => {
  useEditorStore.setState({ lastPropagation: direct() });
  const captured = candidate();
  useProjectStore.setState({ currentProject: { id: 'other' } as never });
  session++;
  useProjectStore.setState({ currentProject: { id: 'p' } as never });
  session++;
  await expect(invokePropagationUndo(captured)).resolves.toEqual({ kind: 'stale' });
  expect(getPropagationUndoCandidate()).toBeNull();
  expect(useEditorStore.getState().undoLastPropagation).not.toHaveBeenCalled();
});

it.each(['scope', 'authority', 'transition'] as const)('rechecks %s before invoking a displayed candidate', async change => {
  useProjectStore.setState({ currentFile: { id: 'f', project_id: 'p' } as never });
  useEditorStore.setState({ lastPropagation: { ...direct(), scopeFileId: 'f' } });
  const captured = candidate();
  if (change === 'scope') useProjectStore.setState({ currentFile: { id: 'other', project_id: 'p' } as never });
  if (change === 'authority') allowed = false;
  if (change === 'transition') useProjectStore.setState({ isTransitioning: true });
  expect(getPropagationUndoCandidate()).toBeNull();
  expect((await invokePropagationUndo(captured)).kind).toMatch(/stale|unavailable/);
  expect(useEditorStore.getState().undoLastPropagation).not.toHaveBeenCalled();
});

it('disables queued undo and competing direct/grid operations but offers uncertain undo', () => {
  const propagation = direct();
  useEditorStore.setState({ lastPropagation: propagation, pendingUndoOperation: pendingUndo(propagation, false) });
  expect(getPropagationUndoCandidate()).toBeNull();
  useEditorStore.setState({ pendingUndoOperation: pendingUndo(propagation) });
  expect(candidate().kind).toBe('retry');
  // Only presence is read for competing aggregate state; no fake request is dispatched.
  useEditorStore.setState({ pendingGridPropagationOperation: { phase: 'uncertain' } as never });
  expect(getPropagationUndoCandidate()).toBeNull();
  useEditorStore.setState({ pendingGridPropagationOperation: null, pendingPropagationOperation: { uncertain: true } as never });
  expect(getPropagationUndoCandidate()).toBeNull();
});

it('blocks double invocation while an uncertain retry promise is in flight', async () => {
  const propagation = direct();
  useEditorStore.setState({ lastPropagation: propagation, pendingUndoOperation: pendingUndo(propagation) });
  const captured = candidate();
  let finish!: () => void;
  vi.mocked(useEditorStore.getState().undoLastPropagation).mockImplementation(() => new Promise(resolve => {
    finish = () => resolve(undefined);
  }));
  const first = invokePropagationUndo(captured);
  expect(getPropagationUndoCandidate()).toBeNull();
  await expect(invokePropagationUndo(captured)).resolves.toMatchObject({ kind: 'unavailable' });
  expect(useEditorStore.getState().undoLastPropagation).toHaveBeenCalledTimes(1);
  finish();
  await expect(first).resolves.toMatchObject({ kind: 'uncertain' });
  expect(candidate().undoOperationId).toBe('undo-fixed');
});

it.each(['applied', 'conflict', 'rejected'] as const)('retries older retained undo with its exact ID and reports %s without changing newer history', async kind => {
  const older = direct();
  const newer = direct('newer');
  useEditorStore.setState({ lastPropagation: newer, pendingUndoOperation: pendingUndo(older) });
  const captured = candidate();
  expect(captured.propagation).toBe(older);
  expect(captured.label).toBe('Retry propagation undo');
  const response: BatchEditResponse = kind === 'applied' ? applied : { operation_id: 'undo-fixed', outcome: kind === 'conflict'
    ? { conflict: { entity_ids: ['b'] } } : { rejected: { code: 'locked', message: 'Unlock the target before retrying.' } } };
  vi.mocked(useEditorStore.getState().undoLastPropagation).mockImplementation(async expected => {
    expect(expected).toBe(older);
    expect(useEditorStore.getState().pendingUndoOperation?.request.operation_id).toBe('undo-fixed');
    useEditorStore.setState({ pendingUndoOperation: null });
    return response;
  });
  await expect(invokePropagationUndo(captured)).resolves.toMatchObject({ kind });
  expect(useEditorStore.getState().lastPropagation).toBe(newer);
});

it('does not claim success from a resolved promise or cleared history without a validated response', async () => {
  useEditorStore.setState({ lastPropagation: direct() });
  const captured = candidate();
  vi.mocked(useEditorStore.getState().undoLastPropagation).mockImplementation(async () => {
    useEditorStore.setState({ lastPropagation: null });
    return undefined;
  });
  await expect(invokePropagationUndo(captured)).resolves.toMatchObject({ kind: 'unconfirmed' });
});

it('retains actionable uncertainty after a resolved attempt', async () => {
  const propagation = direct();
  useEditorStore.setState({ lastPropagation: propagation });
  const captured = candidate();
  vi.mocked(useEditorStore.getState().undoLastPropagation).mockImplementation(async () => {
    useEditorStore.setState({ pendingUndoOperation: pendingUndo(propagation), error: 'Lost response' });
    return undefined;
  });
  await expect(invokePropagationUndo(captured)).resolves.toMatchObject({ kind: 'uncertain' });
  expect(candidate().kind).toBe('retry');
});

it('suppresses terminal feedback after the project session changes while awaiting undo', async () => {
  useEditorStore.setState({ lastPropagation: direct() });
  const captured = candidate();
  vi.mocked(useEditorStore.getState().undoLastPropagation).mockImplementation(async () => {
    session++;
    return applied;
  });
  await expect(invokePropagationUndo(captured)).resolves.toEqual({ kind: 'stale' });
});
