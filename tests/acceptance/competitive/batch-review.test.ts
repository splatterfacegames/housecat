import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { registerEditorNativeBindingProvider, useEditorStore, settleEditorWrites } from '../../../src/stores/editorStore';
import { useProjectStore } from '../../../src/stores/projectStore';
import { batchEditApi } from '../../../src/lib/batchEditApi';
import { registerEditorAuthority } from '../../../src/lib/editorAuthority';
import type { Segment } from '../../../src/types';
import type { BatchEditResponse, NativeWindowHostBinding } from '../../../src/types/batchOperation';

let release: () => void;
let releaseBinding: () => void;
let binding: NativeWindowHostBinding;
let caseNumber = 0;
let projectId: string;
let fileId: string;
let session = 1;
const row = (id: string, target: string) => ({ id, project_id: projectId, file_id: fileId, source: 'same', target,
  revision: 0, status: 'translated', locked: false, staged: false, notes: [], match_info: null,
  speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null,
  metadata: { properties: {} }, modified_by: null } as Segment);
const rejected = (operation_id: string): BatchEditResponse => ({ operation_id,
  outcome: { rejected: { code: 'test', message: 'old operation rejected' } } });
beforeEach(() => {
  vi.restoreAllMocks();
  vi.useFakeTimers();
  projectId = `batch-review-project-${++caseNumber}`;
  fileId = `batch-review-file-${caseNumber}`;
  release = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
  session = 1;
  binding = { app_id: 'housecat', project_id: projectId, session_id: `native-session-${caseNumber}-1`,
    window_id: 'main', generation: 1 };
  releaseBinding = registerEditorNativeBindingProvider(() => binding);
  vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
  useProjectStore.setState({ currentProject: { id: projectId } as never, currentFile: null,
    files: [], isTransitioning: false });
  const donor = row('d', 'donor');
  const target = row('t', 'old');
  useEditorStore.setState({ ...useEditorStore.getInitialState(),
    segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor,
    editingTarget: 'donor', isDirty: false, error: null, committedConflict: null,
    pendingPropagationOperation: null, pendingUndoOperation: null, lastPropagation: null,
    selectionOwnerToken: `owner-${caseNumber}` });
  vi.spyOn(batchEditApi, 'applySegmentBatch').mockImplementation(async request => rejected(request.operation_id));
  vi.spyOn(batchEditApi, 'undoSegmentBatch').mockImplementation(async request => rejected(request.operation_id));
});
afterEach(() => {
  releaseBinding(); release();
  vi.clearAllTimers(); vi.useRealTimers(); vi.restoreAllMocks();
});

const reopenSession = () => {
  session = 2;
  binding = { ...binding, session_id: `native-session-${caseNumber}-2`, generation: 2 };
};

it('does not dispatch propagation when native editor authority is denied', async () => {
  const denied = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
  try {
    await useEditorStore.getState().propagateTranslation('d', ['t']);
    expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
  } finally { denied(); }
});

it('does not dispatch an undo detached before its grouped task starts', async () => {
  useEditorStore.setState({ lastPropagation: {
    projectId, fileId, sourceSegmentId: 'd', targetSegmentIds: ['t'],
    targetIdentities: [{ projectId, fileId, segmentId: 't' }],
    translatedText: 'donor', count: 1, failed: 0, operationId: 'original', scopeFileId: null,
    operationToken: 'toast', projectSessionToken: 1,
  } });
  const undoing = useEditorStore.getState().undoLastPropagation();
  useProjectStore.setState({ currentProject: null });
  await undoing;
  expect(batchEditApi.undoSegmentBatch).not.toHaveBeenCalled();
});

it('keeps handoff blocked after a transport-uncertain batch has settled', async () => {
  vi.spyOn(batchEditApi, 'applySegmentBatch').mockRejectedValue(new Error('timeout'));
  await useEditorStore.getState().propagateTranslation('d', ['t']);
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledTimes(1);
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledWith(expect.objectContaining({ project_id: projectId }), binding);
  expect(useEditorStore.getState().pendingPropagationOperation?.uncertain).toBe(true);
  await expect(settleEditorWrites()).resolves.toBe(false);
});

it('does not treat a duplicate queued request as authority to dispatch in a reopened session', async () => {
  const first = useEditorStore.getState().propagateTranslation('d', ['t']);
  const second = useEditorStore.getState().propagateTranslation('d', ['t']);
  reopenSession();
  await Promise.all([first, second]);
  expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
});

it('does not publish a late rejection into a different project', async () => {
  let finish!: (response: BatchEditResponse) => void;
  let operationId = '';
  vi.spyOn(batchEditApi, 'applySegmentBatch').mockImplementation(request => {
    operationId = request.operation_id;
    return new Promise(resolve => { finish = resolve; });
  });
  const applying = useEditorStore.getState().propagateTranslation('d', ['t']);
  await vi.waitFor(() => expect(operationId).not.toBe(''));
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledWith(expect.objectContaining({ operation_id: operationId }), binding);
  useProjectStore.setState({ currentProject: { id: 'other' } as never });
  binding = { ...binding, project_id: 'other', session_id: 'other-native-session', generation: 2 };
  useEditorStore.setState({ error: 'new project message' });
  finish(rejected(operationId));
  await applying;
  expect(useEditorStore.getState().error).toBe('new project message');
});

it('replays the immutable uncertain request after a reload shows an empty donor', async () => {
  vi.spyOn(batchEditApi, 'applySegmentBatch').mockRejectedValueOnce(new Error('timeout'))
    .mockImplementation(async request => rejected(request.operation_id));
  await useEditorStore.getState().propagateTranslation('d', ['t']);
  const original = structuredClone(vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0]);
  expect(batchEditApi.applySegmentBatch).toHaveBeenNthCalledWith(1, original, binding);
  const donor = row('d', '');
  const target = row('t', 'old');
  reopenSession();
  useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target],
    currentSegment: donor, editingTarget: '', isDirty: false });
  await expect(useEditorStore.getState().propagateTranslation('d', ['t'])).resolves.toMatchObject({ count: 0, failed: 1 });
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledTimes(2);
  expect(batchEditApi.applySegmentBatch).toHaveBeenNthCalledWith(2, original, binding);
  expect(useEditorStore.getState().segments).toEqual([donor, target]);
  expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
});

it('does not clear a new project error when old undo succeeds', async () => {
  useEditorStore.setState({ lastPropagation: {
    projectId, fileId, sourceSegmentId: 'd', targetSegmentIds: ['t'],
    targetIdentities: [{ projectId, fileId, segmentId: 't' }],
    translatedText: 'old', count: 0, failed: 0, operationId: 'original-noop', scopeFileId: null,
    operationToken: 'toast', projectSessionToken: 1,
  } });
  let finish!: (response: BatchEditResponse) => void;
  let operationId = '';
  vi.spyOn(batchEditApi, 'undoSegmentBatch').mockImplementation(request => {
    operationId = request.operation_id;
    return new Promise(resolve => { finish = resolve; });
  });
  const undoing = useEditorStore.getState().undoLastPropagation();
  await vi.waitFor(() => expect(operationId).not.toBe(''));
  expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledWith({ operation_id: operationId,
    original_operation_id: 'original-noop', project_id: projectId }, binding);
  useProjectStore.setState({ currentProject: { id: 'other' } as never });
  binding = { ...binding, project_id: 'other', session_id: 'other-native-session', generation: 2 };
  useEditorStore.setState({ error: 'new project message' });
  finish({ operation_id: operationId, outcome: { applied: { operation_id: operationId, value: { changes: [] } } } });
  await undoing;
  expect(useEditorStore.getState().error).toBe('new project message');
});

it('replays an uncertain request when neither donor nor target is loaded', async () => {
  vi.spyOn(batchEditApi, 'applySegmentBatch').mockRejectedValueOnce(new Error('timeout'))
    .mockImplementation(async request => rejected(request.operation_id));
  await useEditorStore.getState().propagateTranslation('d', ['t']);
  const original = structuredClone(vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0]);
  expect(batchEditApi.applySegmentBatch).toHaveBeenNthCalledWith(1, original, binding);
  reopenSession();
  useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, editingTarget: '', isDirty: false });
  await useEditorStore.getState().propagateTranslation('d', ['t']);
  expect(batchEditApi.applySegmentBatch).toHaveBeenCalledTimes(2);
  expect(batchEditApi.applySegmentBatch).toHaveBeenNthCalledWith(2, original, binding);
  expect(useEditorStore.getState().segments).toEqual([]);
  expect(useEditorStore.getState().currentSegment).toBeNull();
  expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
  await expect(settleEditorWrites()).resolves.toBe(true);
});

