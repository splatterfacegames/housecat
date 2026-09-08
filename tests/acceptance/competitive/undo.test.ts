import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { segmentApi } from '../../../src/lib/api';
import { batchEditApi } from '../../../src/lib/batchEditApi';
import { registerEditorAuthority } from '../../../src/lib/editorAuthority';
import { registerEditorNativeBindingProvider, useEditorStore } from '../../../src/stores/editorStore';
import { useProjectStore } from '../../../src/stores/projectStore';
import type { Segment } from '../../../src/types';
import type { BatchEditResponse, BatchSegmentEditRequest, NativeWindowHostBinding,
  SegmentChangeReceipt, UndoSegmentBatchRequest } from '../../../src/types/batchOperation';
import type { SegmentSnapshot } from '../../../src/types/operation';

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const segment = (id: string, target: string, status: Segment['status'], revision: number): Segment => ({
  id, file_id: fileId, project_id: projectId, segment_number: 0,
  source: 'Shared source', target, status, locked: false, staged: false, match_info: null,
  metadata: { original_id: id, context_group: 'dialogue', resname: id, max_length: null,
    size_unit: null, state_qualifier: null, properties: { preserve: `metadata-${id}` } },
  notes: [{ id: `note-${id}`, content: `Keep ${id}: 日本語 e\u0301`, author: 'translator',
    created_at: '2026-09-08T00:00:00Z', note_type: 'comment' }],
  created_at: '', modified_at: '', modified_by: `original-${id}`, revision,
  speaker_raw: `Speaker ${id}`, speaker_id: `speaker-${id}`, speaker_source: 'manual',
  phase_id: `phase-${id}`, phase_source: 'manual',
});

// Wire-shape projection only. Fixed receipts never read request patches or
// the store's post-call state; the store must publish the authority's snapshots.
const snapshot = (row: Segment): SegmentSnapshot => ({
  segment_id: row.id, revision: row.revision, target: row.target, status: row.status,
  locked: row.locked, staged: row.staged, notes: structuredClone(row.notes),
  match_info: structuredClone(row.match_info), modified_by: row.modified_by,
  voice: { speaker_raw: row.speaker_raw, speaker_id: row.speaker_id,
    speaker_source: row.speaker_source, phase_id: row.phase_id, phase_source: row.phase_source },
});
const applied = (operationId: string, changes: SegmentChangeReceipt[]): BatchEditResponse => ({
  operation_id: operationId,
  outcome: { applied: { operation_id: operationId, value: { changes: structuredClone(changes) } } },
});
const deferred = <T,>() => {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>(done => { resolve = done; });
  return { promise, resolve };
};

let releaseAuthority: () => void;
let releaseBinding: () => void;
let releaseSubscription: () => void;
let publications: Segment[][];
let caseNumber = 0;
let projectId: string;
let fileId: string;
let liveBinding: NativeWindowHostBinding;
let original: Segment[];
let propagated: Segment[];
let restored: Segment[];
let propagationReceipt: SegmentChangeReceipt[];
let undoReceipt: SegmentChangeReceipt[];

const expectRows = (rows: Segment[]) => {
  const state = useEditorStore.getState();
  expect(state.segments).toEqual(rows);
  expect(state.filteredSegments).toEqual(rows);
  expect(state.currentSegment).toEqual(original[0]);
  expect(state.editingTarget).toBe('Donor');
  expect(state.isDirty).toBe(false);
  expect(state.segments[0]).toEqual(original[0]);
};
const expectPublishedOnly = (...allowed: Segment[][]) => {
  for (const rows of publications) expect(allowed).toContainEqual(rows);
};
const expectPropagationRequest = (request: BatchSegmentEditRequest) => {
  expect(request.operation_id).toEqual(expect.any(String));
  expect(request.operation_id.length).toBeGreaterThan(0);
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledTimes(1);
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledWith({
    operation_id: request.operation_id, project_id: projectId,
    intent: { kind: 'propagation', source_segment_id: 'A', source_expected_revision: 4, scope_file_id: fileId },
    changes: [
      { segment_id: 'B', expected_revision: 7, patch: { target: { set: 'Donor' }, status: { set: 'draft' } } },
      { segment_id: 'C', expected_revision: 11, patch: { target: { set: 'Donor' }, status: { set: 'draft' } } },
    ],
  }, liveBinding);
};

beforeEach(() => {
  vi.useFakeTimers();
  invoke.mockClear();
  // Revision queues also live outside Zustand; isolate acknowledged bases.
  projectId = `undo-acceptance-project-${++caseNumber}`;
  fileId = `undo-acceptance-file-${caseNumber}`;
  liveBinding = { app_id: 'housecat', project_id: projectId, session_id: `session-${caseNumber}`,
    window_id: 'acceptance-main', generation: 1 };
  releaseAuthority = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
  releaseBinding = registerEditorNativeBindingProvider(() => liveBinding);
  original = [segment('A', 'Donor', 'translated', 4), segment('B', 'Original B', 'reviewed', 7),
    segment('C', 'Original C', 'translated', 11)];
  original[1].staged = true;
  original[2].match_info = { match_type: 'fuzzy', match_percentage: 87, tu_id: 'original-tu-C',
    tm_id: 'original-tm', from_client_tm: true, original_source: 'Original source C' };
  propagated = [structuredClone(original[0]),
    { ...structuredClone(original[1]), target: 'Donor', status: 'draft', revision: 8, modified_by: 'desktop:local' },
    { ...structuredClone(original[2]), target: 'Donor', status: 'draft', revision: 12, modified_by: 'desktop:local' }];
  restored = [structuredClone(original[0]),
    { ...structuredClone(original[1]), revision: 9, modified_by: 'desktop:local' },
    { ...structuredClone(original[2]), revision: 13, modified_by: 'desktop:local' }];
  propagationReceipt = [
    { segment_id: 'B', changed: true, before: snapshot(original[1]), after: snapshot(propagated[1]) },
    { segment_id: 'C', changed: true, before: snapshot(original[2]), after: snapshot(propagated[2]) },
  ];
  undoReceipt = [
    { segment_id: 'B', changed: true, before: snapshot(propagated[1]), after: snapshot(restored[1]) },
    { segment_id: 'C', changed: true, before: snapshot(propagated[2]), after: snapshot(restored[2]) },
  ];
  useProjectStore.setState({ currentProject: { id: projectId } as never,
    currentFile: { id: fileId, project_id: projectId } as never, files: [], isTransitioning: false });
  useEditorStore.setState({ ...useEditorStore.getInitialState(),
    segments: structuredClone(original), filteredSegments: structuredClone(original),
    currentSegment: structuredClone(original[0]), editingTarget: 'Donor',
    selectionOwnerToken: `acceptance-owner-${caseNumber}` });
  publications = [];
  releaseSubscription = useEditorStore.subscribe(state => { publications.push(structuredClone(state.segments)); });
  vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('Obsolete per-row route used'));
  vi.spyOn(batchEditApi, 'applySegmentBatch').mockRejectedValue(new Error('Missing batch receipt fixture'));
  vi.spyOn(batchEditApi, 'undoSegmentBatch').mockRejectedValue(new Error('Missing undo receipt fixture'));
});
afterEach(() => {
  releaseSubscription();
  releaseBinding();
  releaseAuthority();
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it('restores distinct preexisting text and states through one exact durable operation undo', async () => {
  const dispatched = deferred<BatchSegmentEditRequest>();
  const response = deferred<BatchEditResponse>();
  vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(request => {
    dispatched.resolve(structuredClone(request));
    return response.promise;
  });
  const propagating = useEditorStore.getState().propagateTranslation('A', ['B', 'C']);
  const request = await dispatched.promise;
  expectPropagationRequest(request);
  expectRows(original);
  response.resolve(applied(request.operation_id, propagationReceipt));
  const result = await propagating;
  expect(result).toMatchObject({ count: 2, failed: 0, targetSegmentIds: ['B', 'C'], operationId: request.operation_id });
  expectRows(propagated);
  expect(useEditorStore.getState().lastPropagation).toEqual(result);

  // A new operation must consult the current host provider, including generation.
  liveBinding = { ...liveBinding, generation: 2 };
  const undoDispatched = deferred<UndoSegmentBatchRequest>();
  const undoResponse = deferred<BatchEditResponse>();
  vi.mocked(batchEditApi.undoSegmentBatch).mockImplementation(undoRequest => {
    undoDispatched.resolve(structuredClone(undoRequest));
    return undoResponse.promise;
  });
  const undoing = useEditorStore.getState().undoLastPropagation(result);
  const undoRequest = await undoDispatched.promise;
  expect(undoRequest.operation_id).toEqual(expect.any(String));
  expect(undoRequest.operation_id.length).toBeGreaterThan(0);
  expect(undoRequest.operation_id).not.toBe(request.operation_id);
  expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledTimes(1);
  expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledWith({
    operation_id: undoRequest.operation_id, project_id: projectId, original_operation_id: request.operation_id,
  }, liveBinding);
  expectRows(propagated);
  await useEditorStore.getState().undoLastPropagation(result);
  expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledTimes(1);
  expectRows(propagated);
  undoResponse.resolve(applied(undoRequest.operation_id, undoReceipt));
  await undoing;
  expectRows(restored);
  // Historical oracle retained: exact content/status, never clearing targets.
  const fields = (row: Segment) => ({ id: row.id, target: row.target, status: row.status });
  expect(useEditorStore.getState().segments.map(fields)).toEqual(original.map(fields));
  expect(useEditorStore.getState()).toMatchObject({ lastPropagation: null, pendingUndoOperation: null });
  await expect(useEditorStore.getState().undoLastPropagation(result)).rejects.toThrow('No propagation to undo');
  expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledTimes(1);
  expectRows(restored);
  expectPublishedOnly(original, propagated, restored);
  expect(segmentApi.updateTarget).not.toHaveBeenCalled();
});

it.each(['conflict', 'rejected'] as const)('publishes zero rows when the whole propagation batch is %s', async kind => {
  const dispatched = deferred<BatchSegmentEditRequest>();
  const response = deferred<BatchEditResponse>();
  vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(request => {
    dispatched.resolve(structuredClone(request));
    return response.promise;
  });
  const propagating = useEditorStore.getState().propagateTranslation('A', ['B', 'C']);
  const request = await dispatched.promise;
  expectPropagationRequest(request);
  expectRows(original);
  // The conflict receipt represents authority rejection of stale B revision 7.
  // It rejects the entire batch, so C must not appear as a success.
  response.resolve({ operation_id: request.operation_id, outcome: kind === 'conflict'
    ? { conflict: { entity_ids: ['B'] } }
    : { rejected: { code: 'permission_denied', message: 'Batch authority revoked' } } });
  const result = await propagating;
  expect(result).toMatchObject({ count: 0, failed: 2, targetSegmentIds: [], targetIdentities: [] });
  expect(result.operationId).toBeUndefined();
  expectRows(original);
  expect(useEditorStore.getState()).toMatchObject({ lastPropagation: null, pendingPropagationOperation: null });
  expect(useEditorStore.getState().error).toContain(kind === 'conflict' ? 'B' : 'Batch authority revoked');
  expectPublishedOnly(original);
  expect(segmentApi.updateTarget).not.toHaveBeenCalled();
  expect(batchEditApi.undoSegmentBatch).not.toHaveBeenCalled();
});

it('keeps a newer B revision and all propagated rows intact when exact-operation undo conflicts', async () => {
  vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(async request => applied(request.operation_id, propagationReceipt));
  const result = await useEditorStore.getState().propagateTranslation('A', ['B', 'C']);
  expect(result.count).toBe(2);
  expectRows(propagated);
  const newerRows = [structuredClone(propagated[0]),
    { ...structuredClone(propagated[1]), target: 'External B edit', status: 'approved' as const,
      revision: 9, modified_by: 'cli:other' }, structuredClone(propagated[2])];
  // Independently refreshed state after another actor edited B. Undo sends the
  // original operation ID, leaving revision comparison to the authority.
  useEditorStore.setState({ segments: structuredClone(newerRows), filteredSegments: structuredClone(newerRows) });
  const dispatched = deferred<UndoSegmentBatchRequest>();
  const response = deferred<BatchEditResponse>();
  vi.mocked(batchEditApi.undoSegmentBatch).mockImplementation(request => {
    dispatched.resolve(structuredClone(request));
    return response.promise;
  });
  const undoing = useEditorStore.getState().undoLastPropagation(result);
  const request = await dispatched.promise;
  expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledTimes(1);
  expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledWith({
    operation_id: request.operation_id, project_id: projectId, original_operation_id: result.operationId,
  }, liveBinding);
  expectRows(newerRows);
  response.resolve({ operation_id: request.operation_id, outcome: { conflict: { entity_ids: ['B'] } } });
  await undoing;
  expectRows(newerRows);
  expect(useEditorStore.getState().error).toContain('B');
  expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
  expect(useEditorStore.getState().lastPropagation).toEqual(result);
  expectPublishedOnly(original, propagated, newerRows);
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledTimes(1);
  expect(segmentApi.updateTarget).not.toHaveBeenCalled();
});
