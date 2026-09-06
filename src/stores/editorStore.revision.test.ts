import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { useEditorStore } from './editorStore';
import type { Segment } from '../types';
import type { EditRequest, EditResponse } from '../types/operation';

const applied = (request: EditRequest, target: string, revision: number): EditResponse => ({
  operation_id: request.operation_id,
  outcome: { applied: { operation_id: request.operation_id, value: { changed: true, segment: {
    segment_id: request.segment_id, revision, target, status: request.patch.status && request.patch.status !== 'keep' ? request.patch.status.set : 'draft',
    locked: false, staged: false, notes: [], match_info: null,
    voice: { speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null }, modified_by: null,
  } } } },
});

beforeEach(() => {
  vi.useFakeTimers();
  (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  const segment = { id: 'segment', revision: 7, target: 'Saved', source: 'Source', status: 'draft', locked: false, notes: [], metadata: { properties: {} } } as unknown as Segment;
  useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, currentSegmentIndex: 0, editingTarget: 'Draft', isDirty: true, committedConflict: null, error: null });
});
afterEach(() => {
  delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  vi.restoreAllMocks(); vi.useRealTimers();
});

it('preserves a stale draft on a checked-save conflict without invoking legacy writes', async () => {
  const legacy = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
  const edit = vi.spyOn(segmentApi, 'applyEdit').mockImplementation(async request => ({ operation_id: request.operation_id, outcome: { conflict: { entity_ids: [request.segment_id] } } }));
  expect(await useEditorStore.getState().saveSegment()).toBe(false);
  expect(edit).toHaveBeenCalledWith(expect.objectContaining({ segment_id: 'segment', expected_revision: 7, patch: { target: { set: 'Draft' }, status: { set: 'draft' } } }));
  expect(legacy).not.toHaveBeenCalled();
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'Draft', isDirty: true, currentSegment: { revision: 7, target: 'Saved' }, committedConflict: expect.stringMatching(/conflict/i) });
});

it('uses the authoritative saved revision for confirmation and preserves typing during acknowledgement', async () => {
  vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue();
  const legacyConfirm = vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
  const revisions: number[] = [];
  vi.spyOn(segmentApi, 'applyEdit').mockImplementation(async request => {
    revisions.push(request.expected_revision);
    if (revisions.length === 1) return applied(request, 'Draft', 8);
    useEditorStore.getState().setEditingTarget('Newer draft');
    return applied(request, 'Draft', 9);
  });
  await useEditorStore.getState().confirmSegment();
  expect(revisions).toEqual([7, 8]);
  expect(legacyConfirm).not.toHaveBeenCalled();
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'Newer draft', isDirty: true, currentSegment: { revision: 9, target: 'Draft', status: 'reviewed' } });
});

it('retains selection on a confirmation conflict', async () => {
  useEditorStore.setState({ isDirty: false, editingTarget: 'Saved' });
  vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
  vi.spyOn(segmentApi, 'applyEdit').mockImplementation(async request => ({ operation_id: request.operation_id, outcome: { conflict: { entity_ids: [request.segment_id] } } }));
  await useEditorStore.getState().confirmSegment();
  expect(useEditorStore.getState()).toMatchObject({ currentSegment: { revision: 7, status: 'draft' }, committedConflict: expect.stringMatching(/conflict/i) });
});

it('takes the committed target and revision from the receipt while retaining an unacknowledged buffer', async () => {
  vi.spyOn(segmentApi, 'applyEdit').mockImplementation(async request => applied(request, 'Authoritative target', 12));
  expect(await useEditorStore.getState().saveSegment()).toBe(true);
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'Draft', isDirty: true, currentSegment: { target: 'Authoritative target', revision: 12 } });
  expect(useEditorStore.getState().segments[0]).toMatchObject({ target: 'Authoritative target', revision: 12 });
});

it('queues autosave behind confirmation and saves against its acknowledged revision', async () => {
  useEditorStore.setState({ isDirty: false, editingTarget: 'Saved' });
  let complete!: () => void;
  const requests: EditRequest[] = [];
  vi.spyOn(segmentApi, 'applyEdit').mockImplementation(async request => {
    requests.push(request);
    if (requests.length === 1) {
      await new Promise<void>(resolve => { complete = resolve; });
      return applied(request, 'Saved', 8);
    }
    return applied(request, 'New draft', 9);
  });
  const confirm = useEditorStore.getState().confirmSegment();
  useEditorStore.getState().setEditingTarget('New draft');
  const save = useEditorStore.getState().saveSegment();
  const beforeAcknowledgement = requests.length;
  complete();
  await Promise.all([confirm, save]);
  expect(beforeAcknowledgement).toBe(1);
  expect(requests.map(request => request.expected_revision)).toEqual([7, 8]);
  expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'New draft', isDirty: false, committedConflict: null, currentSegment: { revision: 9, target: 'New draft' } });
});

it('keeps a clean transfer flush pending until confirmation acknowledges', async () => {
  useEditorStore.setState({ isDirty: false, editingTarget: 'Saved' });
  let complete!: () => void;
  vi.spyOn(segmentApi, 'applyEdit').mockImplementation(async request => {
    await new Promise<void>(resolve => { complete = resolve; });
    return applied(request, 'Saved', 8);
  });
  const confirm = useEditorStore.getState().confirmSegment();
  let flushed = false;
  const flush = useEditorStore.getState().saveSegment().then(result => { flushed = true; return result; });
  await Promise.resolve();
  const flushedEarly = flushed;
  complete();
  expect(await flush).toBe(true);
  await confirm;
  expect(flushedEarly).toBe(false);
  expect(useEditorStore.getState().currentSegment?.revision).toBe(8);
});

it('keeps transfer flush pending across the save that precedes confirmation', async () => {
  const completions: Array<() => void> = [];
  vi.spyOn(segmentApi, 'applyEdit').mockImplementation(async request => {
    await new Promise<void>(resolve => { completions.push(resolve); });
    return applied(request, 'Draft', request.expected_revision + 1);
  });
  const confirm = useEditorStore.getState().confirmSegment();
  let flushed = false;
  const flush = useEditorStore.getState().saveSegment().then(result => { flushed = true; return result; });
  completions[0]!();
  for (let index = 0; index < 12; index++) await Promise.resolve();
  const flushedBeforeConfirmation = flushed;
  completions[1]!();
  await Promise.all([confirm, flush]);
  expect(flushedBeforeConfirmation).toBe(false);
  expect(useEditorStore.getState().currentSegment?.revision).toBe(9);
});
