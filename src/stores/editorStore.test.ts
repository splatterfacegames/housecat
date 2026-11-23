import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createElement } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ToastProvider } from '../components/ui/Toast';
import { projectApi, segmentApi, SegmentRevisionConflict } from '../lib/api';
import { batchEditApi } from '../lib/batchEditApi';
import type { BatchEditOutcome, BatchEditReceipt, BatchEditResponse, BatchRecoveryState, BatchSegmentEditRequest, RecoverableBatchRequest, RecoveredPropagation, UndoSegmentBatchRequest } from '../types/batchOperation';
import type { BatchEditReceiptV2, BatchSegmentEditRequestV2, GridPropagationRequestV2, RecoverableBatchRequestV2, SegmentChangeReceiptV2, SegmentSnapshot, SegmentSnapshotV2, UndoSegmentBatchRequestV2 } from '../types/operation';
import { registerEditorNativeBindingProvider, settleEditorCloseWrites, settleEditorWrites, useEditorStore } from './editorStore';
import { useSettingsStore } from './settingsStore';
import { useProjectStore } from './projectStore';
import { useTmStore } from './tmStore';
import { TargetEditor } from '../components/editor/TargetEditor';
import type { Segment } from '../types';
import { registerEditorAuthority } from '../lib/editorAuthority';
import { createStoreNativeWorkspaceDomain } from '../lib/nativeWorkspace';
import { getPropagationUndoCandidate } from '../lib/propagationUndo';
import recoveryCoreFixtures from '../../tests/fixtures/recovery-core-fixtures.json';

const emittedRecoveryFixtures = recoveryCoreFixtures as unknown as {
  artifact: 'housecat-core-recovery-fixtures';
  cases: Array<{
    id: string;
    operation_id: string;
    pending_recovery: BatchRecoveryState;
    resumed_outcome: import('../types/batchOperation').BatchEditOutcome;
    completed_recovery: BatchRecoveryState;
    acknowledgement: { operation_id: string; acknowledged_at: string };
    after_ack_recovery: BatchRecoveryState;
  }>;
  latest_propagation_lifecycle_cases: Array<{
    id: string;
    recovery: BatchRecoveryState;
  }>;
};

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const seg = (id: string, target = ''): Segment => ({ id, file_id: 'f', project_id: 'p', segment_number: Number(id.slice(1)), source: `Source ${id}`, target, target_present: target !== '', status: target ? 'translated' : 'draft', locked: false, staged: false, match_info: null, metadata: { original_id: null, context_group: null, resname: null, max_length: null, size_unit: null, state_qualifier: null, properties: {} }, notes: [], created_at: '', modified_at: '', modified_by: null, revision: 0, speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null });
const toIdentityForTest = (segment: Segment) => ({ projectId: segment.project_id, fileId: segment.file_id, segmentId: segment.id });
/** Receipts by operation, schema 2: everything the store dispatches. */
const batchReceipts = new Map<string, BatchEditReceiptV2>();
const desktop = () => { (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}; };
/** The schema-1 snapshot: recovery fixtures for ledger operations that predate the cutover. */
const toSnapshot = (segment: Segment, revision = segment.revision): SegmentSnapshot => ({
  segment_id: segment.id,
  revision,
  target: segment.target,
  status: segment.status,
  locked: segment.locked,
  staged: segment.staged,
  notes: segment.notes,
  match_info: segment.match_info,
  voice: {
    speaker_raw: segment.speaker_raw,
    speaker_id: segment.speaker_id,
    speaker_source: segment.speaker_source,
    phase_id: segment.phase_id,
    phase_source: segment.phase_source,
  },
  modified_by: segment.modified_by,
});
/** The schema-2 snapshot every store dispatch receives: the pair is stated, never derived. */
const toSnapshotV2 = (segment: Segment, revision = segment.revision): SegmentSnapshotV2 =>
  ({ ...toSnapshot(segment, revision), target_present: segment.target_present });
const mergeSnapshotForTest = (segment: Segment, snapshot: SegmentSnapshotV2): Segment => ({
  ...segment,
  target: snapshot.target,
  target_present: snapshot.target_present,
  status: snapshot.status,
  locked: snapshot.locked,
  staged: snapshot.staged,
  notes: snapshot.notes,
  match_info: snapshot.match_info,
  speaker_raw: snapshot.voice.speaker_raw,
  speaker_id: snapshot.voice.speaker_id,
  speaker_source: snapshot.voice.speaker_source,
  phase_id: snapshot.voice.phase_id,
  phase_source: snapshot.voice.phase_source,
  revision: snapshot.revision,
  modified_by: snapshot.modified_by,
});

const appliedBatchResponse = (request: BatchSegmentEditRequestV2, rows = useEditorStore.getState().segments) => {
  const changes: SegmentChangeReceiptV2[] = request.changes.map(change => {
    const row = rows.find(segment => segment.id === change.segment_id)!;
    const before = toSnapshotV2(row, change.expected_revision);
    const target = (change.patch.target as { set: string }).set;
    const status = (change.patch.status as { set: Segment['status'] }).set;
    const changed = before.target !== target || !before.target_present || before.status !== status;
    return {
      segment_id: row.id,
      changed,
      before,
      after: changed
        ? { ...before, target, target_present: true, status, revision: before.revision + 1, modified_by: 'desktop:local' }
        : before,
    };
  });
  const receipt = { changes };
  batchReceipts.set(request.operation_id, receipt);
  return { operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: receipt } } } as const;
};

/** Reverses the receipt the original left. */
const appliedUndoResponse = (request: UndoSegmentBatchRequest | UndoSegmentBatchRequestV2) => {
  const original = batchReceipts.get(request.original_operation_id)!;
  const changes: SegmentChangeReceiptV2[] = original.changes.filter(change => change.changed).map(change => ({
    segment_id: change.segment_id,
    changed: true,
    before: change.after,
    after: {
      ...change.before,
      revision: change.after.revision + 1,
      modified_by: 'desktop:local',
    },
  }));
  return { operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: { changes } } } } as const;
};

const appliedGridResponse = (request: GridPropagationRequestV2, rows = useEditorStore.getState().segments) => {
  const changes: SegmentChangeReceiptV2[] = request.groups.flatMap(group => group.targets.map(target => {
    const row = rows.find(segment => segment.id === target.segment_id && segment.file_id === target.file_id)!;
    const donor = rows.find(segment => segment.id === group.donor_segment_id && segment.file_id === group.donor_file_id)!;
    const before = toSnapshotV2(row, target.expected_revision);
    return {
      segment_id: row.id,
      changed: true,
      before,
      after: { ...before, target: donor.target, target_present: true, status: 'draft' as const, revision: before.revision + 1, modified_by: 'desktop:local' },
    };
  }));
  const receipt = { changes };
  batchReceipts.set(request.operation_id, receipt);
  return { operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: receipt } } } as const;
};

/** Answers the schema-2 edit command from the store's own rows; records nothing else. */
function answerEditV2() {
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    if (command !== 'apply_segment_edit_v2') return Promise.resolve();
    const request = (args as { request: { operation_id: string; segment_id: string; expected_revision: number; patch: { target?: 'keep' | 'unset' | { set: string }; status?: { set: Segment['status'] } } } }).request;
    const state = useEditorStore.getState();
    const current = state.segments.find(segment => segment.id === request.segment_id) ??
      (state.currentSegment?.id === request.segment_id ? state.currentSegment : undefined);
    if (!current) throw new Error(`no row ${request.segment_id} to answer for`);
    const change = request.patch.target ?? 'keep';
    const target = change === 'unset' ? '' : change === 'keep' ? current.target : change.set;
    const target_present = change === 'unset' ? false : change === 'keep' ? current.target_present : true;
    const segment = toSnapshotV2({ ...current, target, target_present, status: request.patch.status?.set ?? current.status }, request.expected_revision + 1);
    return Promise.resolve({ operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: { changed: true, segment } } } });
  });
}
const editRequestsV2 = () => invoke.mock.calls.filter(([command]) => command === 'apply_segment_edit_v2').map(([, args]) => (args as { request: unknown }).request);

const RECOVERY_PROJECT = '10000000-0000-4000-8000-000000000001';
const RECOVERY_FILE = '20000000-0000-4000-8000-000000000001';
const RECOVERY_DONOR = '30000000-0000-4000-8000-000000000001';
const RECOVERY_TARGET = '30000000-0000-4000-8000-000000000002';
const RECOVERY_OPERATION = '40000000-0000-4000-8000-000000000001';
const RECOVERY_UNDO = '40000000-0000-4000-8000-000000000002';
const RECOVERY_BINDING = {
  app_id: 'housecat', project_id: RECOVERY_PROJECT, session_id: 'recovery-session', window_id: 'main', generation: 7,
} as const;

const recoverySegment = (id: string, target = '', revision = 0): Segment => ({
  ...seg('s1', target),
  id,
  file_id: RECOVERY_FILE,
  project_id: RECOVERY_PROJECT,
  source: id === RECOVERY_DONOR ? 'Shared source' : 'Shared source',
  revision,
});

const canonicalDirectRecoveryRequest = (changes: BatchSegmentEditRequest['changes'] = [{
  segment_id: RECOVERY_TARGET,
  expected_revision: 0,
  patch: {
    target: { set: 'Recovered' }, status: { set: 'draft' }, notes: 'keep', locked: 'keep', match_info: 'keep', voice: 'keep',
  },
}]): RecoverableBatchRequest => ({
  kind: 'direct',
  request: {
    operation_id: RECOVERY_OPERATION,
    actor_id: 'desktop:local',
    project_id: RECOVERY_PROJECT,
    intent: {
      kind: 'propagation', source_segment_id: RECOVERY_DONOR, source_expected_revision: 0, scope_file_id: RECOVERY_FILE,
    },
    changes,
  },
});

const recoveredDirectReceipt = (): BatchEditReceipt => {
  const before = toSnapshot(recoverySegment(RECOVERY_TARGET), 0);
  return { changes: [{
    segment_id: RECOVERY_TARGET,
    changed: true,
    before,
    after: { ...before, target: 'Recovered', status: 'draft', revision: 1, modified_by: 'desktop:local' },
  }] };
};

const recoveryAppliedOutcome = () => ({
  applied: { operation_id: RECOVERY_OPERATION, value: recoveredDirectReceipt() },
} as const);

// Schema-2 twins: what a retained (in-memory) request looks like in the
// ledger, since the store's own dispatches are schema 2.
// A `{ set }` target is shape-identical across schemas; only the command and list differ.
const canonicalDirectRecoveryRequestV2 = (): RecoverableBatchRequestV2 =>
  canonicalDirectRecoveryRequest() as unknown as RecoverableBatchRequestV2;

const recoveredDirectReceiptV2 = (): BatchEditReceiptV2 => {
  const before = toSnapshotV2(recoverySegment(RECOVERY_TARGET), 0);
  return { changes: [{
    segment_id: RECOVERY_TARGET,
    changed: true,
    before,
    after: { ...before, target: 'Recovered', target_present: true, status: 'draft', revision: 1, modified_by: 'desktop:local' },
  }] };
};

const recoveryAppliedOutcomeV2 = () => ({
  applied: { operation_id: RECOVERY_OPERATION, value: recoveredDirectReceiptV2() },
} as const);

/** The ledger listing a retained direct request as completed, under schema 2. */
const completedRetainedDiscovery = (): BatchRecoveryState => ({
  unacknowledged: [], latest_propagation: null,
  unacknowledged_v2: [{ state: 'completed', operation_id: RECOVERY_OPERATION, request: canonicalDirectRecoveryRequestV2(), outcome: recoveryAppliedOutcomeV2() }],
} as BatchRecoveryState);

const recoveredLatest = (undoState: RecoveredPropagation['undo_state'] = { state: 'ready' }): RecoveredPropagation => ({
  operation_id: RECOVERY_OPERATION,
  kind: 'direct',
  project_id: RECOVERY_PROJECT,
  scope_file_id: RECOVERY_FILE,
  donors: [{ project_id: RECOVERY_PROJECT, file_id: RECOVERY_FILE, segment_id: RECOVERY_DONOR }],
  targets: [{ project_id: RECOVERY_PROJECT, file_id: RECOVERY_FILE, segment_id: RECOVERY_TARGET }],
  receipt: recoveredDirectReceipt(),
  undo_state: undoState,
});

function installRecoverySelection(rows = [recoverySegment(RECOVERY_DONOR, 'Recovered'), recoverySegment(RECOVERY_TARGET, 'Recovered', 1)]): void {
  useProjectStore.setState({
    currentProject: { id: RECOVERY_PROJECT } as never,
    currentFile: { id: RECOVERY_FILE, project_id: RECOVERY_PROJECT } as never,
    files: [],
    isTransitioning: false,
  });
  const current = rows[0] ?? null;
  useEditorStore.setState({
    segments: rows,
    filteredSegments: rows,
    currentSegment: current,
    currentSegmentIndex: current ? 0 : -1,
    editingTarget: current?.target ?? '',
    isDirty: false,
    committedConflict: null,
  });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue(rows);
}

function retainedDirectRecoveryOperation() {
  const donor = recoverySegment(RECOVERY_DONOR, 'Recovered');
  const target = recoverySegment(RECOVERY_TARGET);
  const canonical = canonicalDirectRecoveryRequest();
  const { actor_id: _actorId, ...request } = canonical.request;
  return {
    signature: 'retained', request, sourceSnapshot: donor, targetSnapshots: [target], affectedKeys: [],
    selectionToken: 0, ownerToken: 'old-owner', projectSessionToken: 0,
    sourceIdentity: toIdentityForTest(donor), targetIdentities: [toIdentityForTest(target)],
    operationToken: 'retained-operation', uncertain: true,
  };
}

describe('editor store', () => {
  let releaseAuthority: () => void;
  let releaseNativeBinding: () => void;
  beforeEach(() => {
    releaseAuthority = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
    releaseNativeBinding = registerEditorNativeBindingProvider(() => ({
      app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: 1,
    }));
    useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, currentSegmentIndex: 0, editingTarget: '', editingTargetPresent: false, isDirty: false, error: null, committedConflict: null, segmentContext: null, segmentContextRequest: null, selectionGeneration: 0, selectionToken: 'selection-0', selectionOwnerToken: 'selection-0', navigationHistory: [], navigationHistoryIndex: -1 });
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [], isTransitioning: false });
    useSettingsStore.setState({ settings: { ...useSettingsStore.getState().settings, go_to_next_untranslated_after_confirm: true } });
    vi.restoreAllMocks();
    batchReceipts.clear();
    useEditorStore.setState({ pendingPropagationOperation: null, pendingGridPropagationOperation: null,
      pendingUndoOperation: null, lastPropagation: null, batchRecovery: { phase: 'idle' } });
    vi.spyOn(batchEditApi, 'applySegmentBatchV2').mockImplementation(async request => appliedBatchResponse(request));
    vi.spyOn(batchEditApi, 'applyGridPropagationV2').mockImplementation(async request => appliedGridResponse(request));
    vi.spyOn(batchEditApi, 'undoSegmentBatchV2').mockImplementation(async request => appliedUndoResponse(request));
    // Schema 1 remains only for a recovered schema-1 original's undo; a schema-1 propagation must never be dispatched.
    vi.spyOn(batchEditApi, 'applySegmentBatch').mockRejectedValue(new Error('schema-1 propagation must not be dispatched'));
    vi.spyOn(batchEditApi, 'applyGridPropagation').mockRejectedValue(new Error('schema-1 grid propagation must not be dispatched'));
    vi.spyOn(batchEditApi, 'undoSegmentBatch').mockImplementation(async request => appliedUndoResponse(request) as unknown as BatchEditResponse);
    vi.spyOn(batchEditApi, 'discoverBatchRecovery').mockResolvedValue({ unacknowledged: [], latest_propagation: null });
    vi.spyOn(batchEditApi, 'resumeBatchOperation').mockRejectedValue(new Error('unexpected recovery resume'));
    vi.spyOn(batchEditApi, 'acknowledgeBatchOperation').mockImplementation(async request => ({
      operation_id: request.operation_id,
      acknowledged_at: '2026-09-08T00:00:00Z',
    }));
    invoke.mockReset();
    invoke.mockImplementation((command: string) => {
      if (command === 'record_backend_failure') return Promise.resolve();
      return Promise.resolve();
    });
  });

  afterEach(() => {
    cleanup(); releaseNativeBinding(); releaseAuthority();
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it('holds native handoff until a clean-buffer confirmation has committed', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'saved', isDirty: false });
    let acknowledge!: (value: Segment) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { acknowledge = resolve; }));
    const confirming = useEditorStore.getState().confirmSegment();
    let flushed = false;
    const flushing = createStoreNativeWorkspaceDomain().flushDraft().then(result => { flushed = result; });
    await Promise.resolve();
    expect(flushed).toBe(false);
    acknowledge({ ...segment, status: 'reviewed', revision: 1 });
    await Promise.all([confirming, flushing]);
    expect(flushed).toBe(true);
    expect(useEditorStore.getState().currentSegment?.revision).toBe(1);
  });

  it('refuses native handoff when the pending confirmation fails', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'saved', isDirty: false });
    let reject!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise((_, fail) => { reject = fail; }));
    const confirming = useEditorStore.getState().confirmSegment();
    const flushing = createStoreNativeWorkspaceDomain().flushDraft();
    reject(new Error('write failed'));
    await confirming;
    await expect(flushing).resolves.toBe(false);
  });

  it('advances queued saves only through their own acknowledged revisions', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'first', isDirty: true });
    let acknowledge!: (value: Segment) => void;
    const update = vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise(resolve => { acknowledge = resolve; }))
      .mockResolvedValueOnce({ ...segment, target: 'second', revision: 2 });
    const first = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('second');
    const second = useEditorStore.getState().saveSegment();
    acknowledge({ ...segment, target: 'first', revision: 1 });
    await Promise.all([first, second]);
    expect(update.mock.calls.map(call => call[4])).toEqual([0, 1]);
    expect(useEditorStore.getState()).toMatchObject({ isDirty: false, currentSegment: { target: 'second', revision: 2 } });
  });

  it('confirms the acknowledged draft revision and carries the confirmation revision forward', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ ...segment, target: 'draft', revision: 1 });
    const confirm = vi.spyOn(segmentApi, 'confirm').mockResolvedValue({ ...segment, target: 'draft', status: 'reviewed', revision: 2 });
    await useEditorStore.getState().confirmSegment();
    expect(confirm).toHaveBeenCalledWith('s1', { notification: 'interactive' }, 1);
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'draft', status: 'reviewed', revision: 2 });
  });

  it('preserves the draft and selection when confirmation conflicts with an external edit', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'saved', isDirty: false });
    vi.spyOn(segmentApi, 'confirm').mockRejectedValue(new SegmentRevisionConflict());
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'saved', currentSegment: segment });
    expect(useEditorStore.getState().committedConflict).toBeTruthy();
  });

  it('refuses direct draft edits and saves when another native window owns the editor', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, editingTarget: 'draft', isDirty: true });
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    const release = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      useEditorStore.getState().setEditingTarget('stale keystroke');
      useEditorStore.getState().copySourceToTarget();
      useEditorStore.getState().insertMatch('stale match');
      expect(useEditorStore.getState().editingTarget).toBe('draft');
      await expect(useEditorStore.getState().saveSegment()).resolves.toBe(false);
      expect(update).not.toHaveBeenCalled();
    } finally { release(); }
  });

  it('allows the frozen owner to flush its existing draft without accepting new edits', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, editingTarget: 'draft', editingTargetPresent: true, isDirty: true });
    desktop(); answerEditV2();
    const release = registerEditorAuthority({ canEdit: () => false, canSave: () => true });
    try {
      useEditorStore.getState().setEditingTarget('late keystroke');
      await expect(useEditorStore.getState().saveSegment()).resolves.toBe(true);
      // Re-targeted under root authority (L02-10): the flush is the schema-2
      // request, Set("draft") against the revision the draft was read at.
      expect(editRequestsV2()).toEqual([{ operation_id: expect.any(String), segment_id: 's1', expected_revision: 0,
        patch: { target: { set: 'draft' }, status: { set: 'draft' } } }]);
    } finally { release(); }
  });

  it('navigates to the next and previous segment', async () => {
    const segments = [seg('s1'), seg('s2'), seg('s3')];
    useEditorStore.setState({ segments, filteredSegments: segments, currentSegment: segments[0]! });
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: segments[1]! });
    await useEditorStore.getState().nextSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    await useEditorStore.getState().previousSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
  });

  it('does not apply a stale select index after a dirty-save filter replacement', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, currentSegmentIndex: 0, editingTarget: 'edited', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });

    const selecting = useEditorStore.getState().selectSegment(1);
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveSave();
    await selecting;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().filteredSegments.map(s => s.id)).toEqual(['s1']);
  });

  it('does not apply a stale select index when an aggregate replaces the list without a generation change', async () => {
    const first = seg('s1', 'one');
    const requested = seg('s2', 'two');
    const replacement = seg('s3', 'three');
    useEditorStore.setState({
      segments: [first, requested, replacement], filteredSegments: [first, requested, replacement],
      currentSegment: first, currentSegmentIndex: 0, editingTarget: 'edited', isDirty: true,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: first });

    const selecting = useEditorStore.getState().selectSegment(1);
    await Promise.resolve();
    // An aggregate publisher may replace rows without changing the filter
    // generation. The requested composite is now absent and index 1 is C.
    useEditorStore.setState({
      filteredSegments: [first, replacement],
    });
    resolveSave();
    await selecting;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
  });

  it('does not navigate history to a row removed while the draft save waits', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: second,
      currentSegmentIndex: 1, editingTarget: 'edited', isDirty: true,
      navigationHistory: [toIdentityForTest(first), toIdentityForTest(second)], navigationHistoryIndex: -1,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const navigating = useEditorStore.getState().historyBack();
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s2');
    resolveSave();
    await navigating;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().navigationHistoryIndex).toBe(-1);
  });

  it('does not navigate to a bookmark removed while the draft save waits', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: first,
      currentSegmentIndex: 0, editingTarget: 'edited', isDirty: true,
      bookmarkedSegments: new Set(['p\u0000f\u0000s2']),
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const navigating = useEditorStore.getState().nextBookmark();
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveSave();
    await navigating;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
  });

  it('confirms and advances to the next untranslated segment when configured', async () => {
    const first = seg('s1', 'Bonjour'); const translated = seg('s2', 'Salut'); const untranslated = seg('s3');
    useEditorStore.setState({ segments: [first, translated, untranslated], filteredSegments: [first, translated, untranslated], currentSegment: first, editingTarget: 'Bonjour' });
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue(); vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: untranslated });
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s3');
  });

  it('confirms and advances to the immediate next segment when preference is disabled', async () => {
    const first = seg('s1', 'Bonjour'); const next = seg('s2', 'Salut'); const untranslated = seg('s3');
    useSettingsStore.setState({ settings: { ...useSettingsStore.getState().settings, go_to_next_untranslated_after_confirm: false } });
    useEditorStore.setState({ segments: [first, next, untranslated], filteredSegments: [first, next, untranslated], currentSegment: first, editingTarget: 'Bonjour' });
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue(); vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: next });
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
  });

  it('reconciles confirm status after the current segment is re-acquired', async () => {
    const segment = { ...seg('s1', 'v1'), status: 'translated' as const };
    const other = seg('s2', 'other');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment, other], filteredSegments: [segment, other], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveConfirm!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));

    const confirming = useEditorStore.getState().confirmSegment();
    useEditorStore.setState({ currentSegment: other, editingTarget: 'other', isDirty: false, selectionOwnerToken: 'selection-b' });
    useEditorStore.setState({ currentSegment: segment, currentSegmentIndex: 1, editingTarget: 'v1', isDirty: false, selectionOwnerToken: 'selection-a-again' });
    resolveConfirm();
    await confirming;

    expect(useEditorStore.getState().segments[0]?.status).toBe('reviewed');
    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's1', status: 'reviewed' });
  });

  it('does not auto-navigate when a confirm completes after A-B-A navigation', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: first,
      currentSegmentIndex: 0, editingTarget: 'one', isDirty: false,
    });
    let resolveConfirm!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: first });

    const confirming = useEditorStore.getState().confirmSegment();
    await useEditorStore.getState().selectSegment(1);
    await useEditorStore.getState().selectSegment(0);
    resolveConfirm();
    await confirming;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().currentSegment?.status).toBe('reviewed');
  });

  it('continues a dirty confirm when a filter retains the exact editor owner', async () => {
    const segment = seg('s1', 'v0');
    useEditorStore.setState({
      segments: [segment], filteredSegments: [segment], currentSegment: segment,
      currentSegmentIndex: 0, editingTarget: 'v1', isDirty: true,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
    const confirming = useEditorStore.getState().confirmSegment();
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveSave();
    await confirming;

    expect(useEditorStore.getState().currentSegment?.status).toBe('reviewed');
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
  });

  it('reconciles lock state after the current segment is re-acquired', async () => {
    const segment = seg('s1', 'v1');
    const other = seg('s2', 'other');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment, other], filteredSegments: [segment, other], currentSegment: segment, editingTarget: 'new draft', isDirty: true });
    let resolveLock!: () => void;
    vi.spyOn(segmentApi, 'lock').mockImplementation(() => new Promise(resolve => { resolveLock = resolve; }));

    const locking = useEditorStore.getState().lockSegment(true);
    useEditorStore.setState({ currentSegment: other, editingTarget: 'other', isDirty: false, selectionOwnerToken: 'selection-b' });
    useEditorStore.setState({ currentSegment: { ...segment, target: 'v1' }, editingTarget: 'new draft', isDirty: true, selectionOwnerToken: 'selection-a-again' });
    resolveLock();
    await locking;

    expect(useEditorStore.getState().segments[0]?.locked).toBe(true);
    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's1', locked: true, target: 'v1' });
    expect(useEditorStore.getState().editingTarget).toBe('new draft');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('updates target optimistically and inserts a match as dirty input', () => {
    useEditorStore.setState({ currentSegment: seg('s1'), editingTarget: '' });
    useEditorStore.getState().setEditingTarget('Draft');
    expect(useEditorStore.getState().isDirty).toBe(true);
    useEditorStore.getState().insertMatch('Bonjour');
    expect(useEditorStore.getState().editingTarget).toBe('Bonjour');
  });

  it('keeps selection while project statistics refresh is scheduled', async () => {
    vi.useFakeTimers();
    const segments = [seg('s1'), seg('s2')];
    useEditorStore.setState({ segments, filteredSegments: segments, currentSegment: segments[1]!, currentSegmentIndex: 1 });
    useEditorStore.getState().setEditingTarget('Deux');
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    const project = { id: 'p', name: 'P', source_lang: 'en', target_lang: 'fr', path: '/p', created_at: '', modified_at: '', stats: { total_segments: 2, translated_segments: 0, reviewed_segments: 0, approved_segments: 0, total_words: 2, translated_words: 0 }, settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 } };
    useProjectStore.setState({ currentProject: project, projects: [project] });
    const refresh = vi.spyOn(projectApi, 'getStats').mockResolvedValue({ ...project.stats, translated_segments: 1 });
    await useEditorStore.getState().saveSegment();
    await vi.advanceTimersByTimeAsync(400);
    expect(refresh).toHaveBeenCalledWith('p');
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().currentSegmentIndex).toBe(1);
    vi.useRealTimers();
  });

  it('keeps a successful selection when its silent context refresh fails', async () => {
    const segments = [seg('s1'), seg('s2')];
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      segmentContext: { current: segments[0]!, previous: segments[0]!, next: segments[0]! },
    });
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    invoke.mockImplementation((command: string) => {
      if (command === 'get_segment_with_context') {
        return Promise.reject(new Error('Context unavailable'));
      }
      if (command === 'record_backend_failure') return Promise.resolve();
      return Promise.resolve();
    });
    render(createElement(ToastProvider, null, createElement('div')));

    await useEditorStore.getState().selectSegment(1);

    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().error).toBeNull();
    await waitFor(() => {
      const recordBackendFailureCalls = invoke.mock.calls.filter(
        ([command]) => command === 'record_backend_failure'
      );
      expect(recordBackendFailureCalls).toHaveLength(1);
    });
    expect(useEditorStore.getState().segmentContext).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('rejects a late context response from the previously selected segment', async () => {
    const segments = [seg('s1'), seg('s2')];
    useProjectStore.setState({ currentProject: { id: 'p' } as never });
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      currentSegmentIndex: 0,
    });
    let resolveFirst!: (value: { current: Segment }) => void;
    let resolveSecond!: (value: { current: Segment }) => void;
    vi.spyOn(segmentApi, 'getWithContext')
      .mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise(resolve => { resolveSecond = resolve; }));

    const firstSelection = useEditorStore.getState().selectSegment(1);
    const secondSelection = useEditorStore.getState().selectSegment(0);
    resolveFirst({ current: segments[1]! });
    await firstSelection;
    expect(useEditorStore.getState().segmentContext).toBeNull();

    resolveSecond({ current: segments[0]! });
    await secondSelection;
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().segmentContext?.current.id).toBe('s1');
  });

  it('does not restore a saved segment after a production filter replacement moves to B', async () => {
    const segments = [seg('s1', 'A'), seg('s2', 'B')];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      currentSegmentIndex: 0,
      editingTarget: 'A edited',
      isDirty: true,
      selectionGeneration: 1,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const save = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s2');
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    resolveSave();
    await save;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().editingTarget).toBe('B');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('invalidates TM results when the active project is torn down', () => {
    useTmStore.setState({
      currentMatches: [{ tu: { id: 'tu', target: 'stale' } } as never],
      matchRequest: { projectId: 'p', fileId: 'f', segmentId: 's1', selectionGeneration: 1, token: 'tm', status: 'ready' },
    });
    useProjectStore.getState().closeProject();
    expect(useTmStore.getState().currentMatches).toEqual([]);
    expect(useTmStore.getState().matchRequest).toBeNull();
    expect(useEditorStore.getState().currentSegment).toBeNull();
    expect(useEditorStore.getState().segmentContext).toBeNull();
  });

  it('advances selection identity and refreshes context on history navigation', async () => {
    const segments = [seg('same'), { ...seg('same'), file_id: 'file-b', source: 'Other' }];
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[1]!,
      currentSegmentIndex: 1,
      selectionGeneration: 9,
      navigationHistory: [0, 1],
      navigationHistoryIndex: -1,
      segmentContext: { current: segments[1]! },
    });
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    const getContext = vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: segments[0]! });

    await useEditorStore.getState().historyBack();

    expect(useEditorStore.getState().selectionGeneration).toBeGreaterThan(9);
    expect(useEditorStore.getState().segmentContext?.current.file_id).toBe('f');
    expect(getContext).toHaveBeenCalledTimes(1);
    expect(getContext).toHaveBeenCalledWith('same', expect.anything());
  });

  it('does not navigate history back when the dirty draft autosave fails', async () => {
    const first = seg('s1', 'first');
    const second = seg('s2', 'second');
    const context = { current: second };
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: second,
      currentSegmentIndex: 1, editingTarget: 'unsaved second', isDirty: true,
      navigationHistory: [toIdentityForTest(first), toIdentityForTest(second)], navigationHistoryIndex: -1,
      segmentContext: context as never,
    });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('save failed'));

    await useEditorStore.getState().historyBack();

    const state = useEditorStore.getState();
    expect(state.currentSegment?.id).toBe('s2');
    expect(state.editingTarget).toBe('unsaved second');
    expect(state.isDirty).toBe(true);
    expect(state.navigationHistoryIndex).toBe(-1);
    expect(state.segmentContext).toBe(context);
  });

  it('does not navigate history forward when the dirty draft autosave fails', async () => {
    const first = seg('s1', 'first');
    const second = seg('s2', 'second');
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: first,
      currentSegmentIndex: 0, editingTarget: 'unsaved first', isDirty: true,
      navigationHistory: [toIdentityForTest(first), toIdentityForTest(second)], navigationHistoryIndex: 0,
    });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('save failed'));

    await useEditorStore.getState().historyForward();

    const state = useEditorStore.getState();
    expect(state.currentSegment?.id).toBe('s1');
    expect(state.editingTarget).toBe('unsaved first');
    expect(state.isDirty).toBe(true);
    expect(state.navigationHistoryIndex).toBe(0);
  });

  it('truncates redo with the actual value when editing branches after undo', () => {
    const segment = seg('s1', '');
    useEditorStore.setState({
      currentSegment: segment,
      editingTarget: 'a',
      undoStack: [],
      redoStack: [],
    });

    useEditorStore.getState().pushHistory('a', 'ab');
    useEditorStore.getState().setEditingTarget('ab');
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().editingTarget).toBe('a');
    expect(useEditorStore.getState().canRedo()).toBe(true);

    // This is the first edit after undo. It must replace the redo branch,
    // even if the editor's de-duplication ref still contains "a".
    useEditorStore.getState().pushHistory('a', 'ac');
    useEditorStore.getState().setEditingTarget('ac');
    expect(useEditorStore.getState().redoStack).toHaveLength(0);
    expect(useEditorStore.getState().canRedo()).toBe(false);
    useEditorStore.getState().undo();
    useEditorStore.getState().redo();
    expect(useEditorStore.getState().editingTarget).toBe('ac');
  });

  it('TargetEditor pushes a real branch edit after undo instead of preserving stale redo', () => {
    const segment = seg('s1', '');
    useEditorStore.setState({
      currentSegment: segment, editingTarget: 'a', isDirty: true,
      undoStack: [], redoStack: [],
    });
    useProjectStore.setState({ currentProject: { id: 'p', source_lang: 'en', target_lang: 'fr', settings: { tm_ids: [], glossary_ids: [] } } as never, currentFile: null });
    const view = render(createElement(TargetEditor, { segment }));
    const textarea = view.container.querySelector('textarea')!;

    fireEvent.change(textarea, { target: { value: 'ab' } });
    useEditorStore.getState().undo();
    fireEvent.change(textarea, { target: { value: 'ac' } });

    const state = useEditorStore.getState();
    expect(state.undoStack.at(-1)?.newValue).toBe('ac');
    expect(state.redoStack).toHaveLength(0);
  });

  it('preserves a dirty draft when a filter retains the exact current segment', () => {
    const segments = [seg('s1', 'saved'), seg('s2', 'other')];
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      currentSegmentIndex: 0,
      editingTarget: 'draft in s1',
      isDirty: true,
    });

    useEditorStore.getState().setSearchQuery('Source s1');

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().editingTarget).toBe('draft in s1');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('does not repopulate segments when a project load resolves after teardown', async () => {
    const project = { id: 'p' } as never;
    useProjectStore.setState({ currentProject: project });
    let resolveList!: (value: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByProject').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const loading = useEditorStore.getState().loadProjectSegments('p');
    useProjectStore.getState().closeProject();
    resolveList([seg('late')]);
    await loading;

    expect(useEditorStore.getState().segments).toEqual([]);
    expect(useEditorStore.getState().currentSegment).toBeNull();
  });

  it('settles a failed context request and leaves TM lookup eligible with null context', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ currentSegment: segment, selectionGeneration: 4 });
    vi.spyOn(segmentApi, 'getWithContext').mockRejectedValue(new Error('context unavailable'));

    await useEditorStore.getState().refreshContext(segment, 4);

    expect(useEditorStore.getState().segmentContext).toBeNull();
    expect(useEditorStore.getState().segmentContextRequest?.status).toBe('failed');
  });

  it('rejects a direct file load without the matching active project and file', async () => {
    const list = vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([seg('late')]);
    useProjectStore.setState({ currentProject: null, currentFile: null });
    useEditorStore.setState({ currentSegment: seg('old'), editingTarget: 'old draft', isDirty: true });

    await useEditorStore.getState().loadSegments('file-a');

    expect(list).not.toHaveBeenCalled();
    expect(useEditorStore.getState().currentSegment).toBeNull();
    expect(useEditorStore.getState().editingTarget).toBe('');
  });

  it('rejects a late file-A load after the active file changes to B', async () => {
    const project = { id: 'p' } as never;
    useProjectStore.setState({ currentProject: project, currentFile: { id: 'file-a', project_id: 'p' } as never });
    let resolveList!: (value: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const loading = useEditorStore.getState().loadSegments('file-a');
    useProjectStore.setState({ currentFile: { id: 'file-b', project_id: 'p' } as never });
    resolveList([{ ...seg('s-a'), file_id: 'file-a' }]);
    await loading;

    expect(useEditorStore.getState().currentSegment).toBeNull();
    expect(useEditorStore.getState().segments).toEqual([]);
  });

  it('rejects file-load rows whose project or file identity is not requested', async () => {
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([{ ...seg('wrong'), project_id: 'other', file_id: 'other-file' }]);

    await useEditorStore.getState().loadSegments('f');

    expect(useEditorStore.getState().segments).toEqual([]);
    expect(useEditorStore.getState().filteredSegments).toEqual([]);
    expect(useEditorStore.getState().isLoading).toBe(false);
  });

  it('reconciles a durable save into canonical segments after leaving the selection', async () => {
    const segments = [seg('s1', 'saved A'), seg('s2', 'saved B')];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments, filteredSegments: segments, currentSegment: segments[0]!, editingTarget: 'saved A draft', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s2');
    resolveSave();
    await saving;

    const afterSave = useEditorStore.getState();
    expect(afterSave.currentSegment?.id).toBe('s2');
    expect(afterSave.isDirty).toBe(false);
    expect(afterSave.segments.find(s => s.id === 's1')?.target).toBe('saved A draft');
    useEditorStore.getState().setSearchQuery('Source s1');
    expect(useEditorStore.getState().editingTarget).toBe('saved A draft');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('serializes overlapping same-segment saves so the newer intent wins', async () => {
    const segment = seg('s1', 'base');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveV1!: () => void;
    let resolveV2!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveV1 = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveV2 = () => resolve(null); }));

    const saveV1 = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('v2');
    const saveV2 = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(1);
    resolveV1();
    await Promise.resolve();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(2);
    resolveV2();
    await Promise.all([saveV1, saveV2]);

    expect(useEditorStore.getState().segments[0]?.target).toBe('v2');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('advances the persisted baseline while retaining a newer dirty draft', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s1');
    useEditorStore.getState().setEditingTarget('v2');
    resolveSave();
    await saving;
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);

    useEditorStore.getState().setEditingTarget('v0');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('does not let a stale save roll back a re-acquired segment baseline', async () => {
    const segment = seg('s1', 'v0');
    const other = seg('s2', 'other');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment, other], filteredSegments: [segment, other], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s2');
    useEditorStore.getState().setSearchQuery('Source s1');
    useEditorStore.setState({
      currentSegment: { ...segment, target: 'v2' },
      editingTarget: 'v2',
      isDirty: false,
    });
    resolveSave();
    await saving;

    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().filteredSegments[0]?.target).toBe('v1');
  });

  it('returns false for a superseded A to B to A selection invocation', async () => {
    const first = seg('s1');
    const second = seg('s2');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, currentSegmentIndex: 0 });
    const resolves: Array<(value: { current: Segment }) => void> = [];
    vi.spyOn(segmentApi, 'getWithContext').mockImplementation(() => new Promise(resolve => { resolves.push(resolve); }));
    const a = useEditorStore.getState().selectSegmentById('s1', { projectId: 'p', fileId: 'f' });
    const b = useEditorStore.getState().selectSegmentById('s2', { projectId: 'p', fileId: 'f' });
    const aAgain = useEditorStore.getState().selectSegmentById('s1', { projectId: 'p', fileId: 'f' });
    resolves[2]!({ current: first });
    resolves[1]!({ current: second });
    resolves[0]!({ current: first });
    await expect(a).resolves.toBe(false);
    await expect(b).resolves.toBe(false);
    await expect(aAgain).resolves.toBe(true);
  });

  it('serializes status after a save without reverting the newer target', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', editingTargetPresent: true, isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }))
      .mockResolvedValueOnce(null);
    const saving = useEditorStore.getState().saveSegment();
    const status = useEditorStore.getState().setSegmentStatus('s1', 'reviewed', { projectId: 'p', fileId: 'f' });
    resolveSave();
    await Promise.all([saving, status]);
    // Re-targeted (L02-10): the status change on a dirty row carries the
    // draft pair over schema 2 against the revision read, not an unchecked V1 write.
    expect(segmentApi.updateTarget).toHaveBeenNthCalledWith(2, 's1', 'v1', 'reviewed', { notification: 'interactive' }, 0, 'present');
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().currentSegment?.status).toBe('reviewed');
  });

  it('reconciles a dirty status target into the canonical and current baseline', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const updating = useEditorStore.getState().setSegmentStatus('s1', 'reviewed', { projectId: 'p', fileId: 'f' });
    useEditorStore.getState().setSearchQuery('Source s1');
    await updating;

    const state = useEditorStore.getState();
    expect(state.segments[0]).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.filteredSegments[0]).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.currentSegment).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.editingTarget).toBe('v1');
    expect(state.isDirty).toBe(false);
  });

  it('does not surface a failed status update after the dirty target changes', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let rejectStatus!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectStatus = reject; }));

    const updating = useEditorStore.getState().setSegmentStatus('s1', 'reviewed', { projectId: 'p', fileId: 'f' });
    useEditorStore.getState().setSearchQuery('Source s1');
    useEditorStore.getState().setEditingTarget('v2');
    await Promise.resolve();
    rejectStatus(new Error('old status failure'));
    await updating;

    expect(useEditorStore.getState().error).toBeNull();
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().segments[0]?.status).toBe('translated');
  });

  it('reconciles propagation into a clean current target baseline', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: '', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')).toMatchObject({ target: 'shared translation', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: 'shared translation', status: 'draft' });
    expect(state.editingTarget).toBe('shared translation');
    expect(state.isDirty).toBe(false);
  });

  it('propagates across files in project-wide scope using composite targets', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'file-a', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'file-b', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    expect(useEditorStore.getState().getIdenticalSegments('s1', { projectId: 'p', fileId: 'file-a' })).toEqual([target]);
    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(result.targetSegmentIds).toEqual(['s2']);
    expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalledWith(expect.objectContaining({
      project_id: 'p',
      intent: expect.objectContaining({ source_segment_id: 's1', scope_file_id: null }),
      changes: [expect.objectContaining({
        segment_id: 's2',
        patch: { target: { set: 'shared translation' }, status: { set: 'draft' } },
      })],
    }), expect.objectContaining({ app_id: 'housecat', project_id: 'p' }));
  });

  it('keeps propagation file-scoped when a file is active', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'file-a', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'file-b', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'file-a', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    expect(useEditorStore.getState().getIdenticalSegments('s1', { projectId: 'p', fileId: 'file-a' })).toEqual([]);
    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(result.targetSegmentIds).toEqual([]);
    expect(segmentApi.updateTarget).not.toHaveBeenCalled();
  });

  it('batch propagates across files in project-wide scope', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'file-a', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'file-b', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const result = await useEditorStore.getState().batchPropagate();

    expect(result).toMatchObject({ propagated: 1, operationId: expect.any(String), outcome: { kind: 'applied' } });
    expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledWith(expect.objectContaining({
      project_id: 'p', scope_file_id: null,
      groups: [expect.objectContaining({
        donor_file_id: 'file-a', donor_segment_id: 's1', donor_expected_source: 'Shared',
        targets: [{ file_id: 'file-b', segment_id: 's2', expected_revision: 0 }],
      })],
    }), expect.objectContaining({ app_id: 'housecat', project_id: 'p' }));
    expect(segmentApi.updateTarget).not.toHaveBeenCalled();
  });

  it('dispatches two donor groups and three targets as one ordered grid request', async () => {
    const donorA = { ...seg('s1', 'ja-A'), file_id: 'fa', source: 'Open file', revision: 4 };
    const targetB = { ...seg('s2'), file_id: 'fa', source: 'Open file', revision: 7 };
    const targetC = { ...seg('s3'), file_id: 'fb', source: 'Open file', revision: 8 };
    const donorX = { ...seg('s4', 'ja-X'), file_id: 'fb', source: 'Save file', revision: 2 };
    const targetY = { ...seg('s5'), file_id: 'fb', source: 'Save file', revision: 3 };
    const rows = [donorA, targetB, targetC, donorX, targetY];
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: donorA, editingTarget: donorA.target, isDirty: false });

    const result = await useEditorStore.getState().batchPropagate();

    expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledTimes(1);
    expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0]).toMatchObject({
      project_id: 'p', scope_file_id: null,
      groups: [
        { donor_file_id: 'fa', donor_segment_id: 's1', donor_expected_revision: 4, donor_expected_source: 'Open file',
          targets: [{ file_id: 'fa', segment_id: 's2', expected_revision: 7 }, { file_id: 'fb', segment_id: 's3', expected_revision: 8 }] },
        { donor_file_id: 'fb', donor_segment_id: 's4', donor_expected_revision: 2, donor_expected_source: 'Save file',
          targets: [{ file_id: 'fb', segment_id: 's5', expected_revision: 3 }] },
      ],
    });
    expect(result).toMatchObject({ propagated: 3, skipped: 0, failed: 0, outcome: { kind: 'applied' } });
    expect(result.donorIdentities).toEqual([toIdentityForTest(donorA), toIdentityForTest(donorX)]);
    expect(result.targetIdentities).toEqual([toIdentityForTest(targetB), toIdentityForTest(targetC), toIdentityForTest(targetY)]);
    expect(useEditorStore.getState().segments.find(row => row.id === 's1')).toEqual(donorA);
    expect(useEditorStore.getState().segments.find(row => row.id === 's4')).toEqual(donorX);
    expect(updateTarget).not.toHaveBeenCalled();
  });

  it('publishes rich across-file receipts and undoes the complete grid with its original operation ID', async () => {
    const donorA = { ...seg('s1', 'ja-A'), file_id: 'fa', source: 'Open', revision: 4 };
    const targetB = { ...seg('s2'), file_id: 'fb', source: 'Open', revision: 7, staged: true,
      notes: [{ id: 'note-b', content: 'Keep B', author: null, created_at: '', note_type: 'instruction' as const }],
      speaker_raw: 'B speaker', speaker_source: 'parser' as const };
    const donorX = { ...seg('s3', 'ja-X'), file_id: 'fc', source: 'Save', revision: 2 };
    const targetY = { ...seg('s4'), file_id: 'fd', source: 'Save', revision: 3,
      notes: [{ id: 'note-y', content: 'Keep Y', author: null, created_at: '', note_type: 'warning' as const }] };
    const rows = [donorA, targetB, donorX, targetY];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: targetB, editingTarget: '', isDirty: false });

    const result = await useEditorStore.getState().batchPropagate();
    const operationId = result.operationId!;
    expect(useEditorStore.getState().segments.find(row => row.id === 's2')).toMatchObject({
      target: 'ja-A', status: 'draft', revision: 8, staged: true, notes: targetB.notes, speaker_raw: 'B speaker',
    });
    expect(useEditorStore.getState().segments.find(row => row.id === 's4')).toMatchObject({
      target: 'ja-X', status: 'draft', revision: 4, notes: targetY.notes,
    });

    await useEditorStore.getState().undoLastPropagation(result);

    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledTimes(1);
    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledWith(
      expect.objectContaining({ original_operation_id: operationId }),
      expect.objectContaining({ app_id: 'housecat', project_id: 'p' }),
    );
    expect(useEditorStore.getState().segments.find(row => row.id === 's2')).toMatchObject({
      target: '', revision: 9, staged: true, notes: targetB.notes, speaker_raw: 'B speaker',
    });
    expect(useEditorStore.getState().segments.find(row => row.id === 's4')).toMatchObject({ target: '', revision: 5, notes: targetY.notes });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('keeps every grid target and the undo record when exact undo conflicts', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const targetB = { ...seg('s2'), source: 'Shared' };
    const targetC = { ...seg('s3'), source: 'Shared' };
    const rows = [donor, targetB, targetC];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: donor, editingTarget: donor.target, isDirty: false });
    const applied = await useEditorStore.getState().batchPropagate();
    const after = useEditorStore.getState().segments;
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementationOnce(async request => ({
      operation_id: request.operation_id, outcome: { conflict: { entity_ids: ['s2'] } },
    }));

    const undoOutcome = await useEditorStore.getState().undoLastPropagation(applied);

    expect(undoOutcome?.outcome).toEqual({ conflict: { entity_ids: ['s2'] } });
    expect(useEditorStore.getState().segments).toEqual(after);
    expect(useEditorStore.getState().lastPropagation).toBe(applied);
    expect(useEditorStore.getState().error).toContain('changed');
  });

  it.each([
    ['conflict', { conflict: { entity_ids: ['s2'] as string[] } }, { kind: 'conflict', entityIds: ['s2'] }],
    ['rejected', { rejected: { code: 'source_mismatch', message: 'source mismatch' } },
      { kind: 'rejected', code: 'source_mismatch', message: 'source mismatch' }],
  ] as const)('reports a deterministic grid %s without speculative state', async (_label, outcome, expected) => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => ({ operation_id: request.operation_id, outcome }));

    const result = await useEditorStore.getState().batchPropagate();

    expect(result).toMatchObject({ operationId: expect.any(String), propagated: 0, failed: 1, outcome: expected });
    expect(useEditorStore.getState().segments[1]).toEqual(target);
    expect(useEditorStore.getState().lastPropagation).toBeNull();
    expect(useEditorStore.getState().pendingGridPropagationOperation).toBeNull();
  });

  it('keeps transport and malformed grid outcomes uncertain with the exact durable request', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockRejectedValueOnce(new Error('lost response'));
    const lost = await useEditorStore.getState().batchPropagate();
    const exactRequest = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    expect(lost).toMatchObject({ operationId: exactRequest.operation_id, failed: 1, outcome: { kind: 'uncertain' } });
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ request: exactRequest, phase: 'uncertain' });

    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => ({
      operation_id: request.operation_id,
      outcome: { applied: { operation_id: request.operation_id, value: { changes: [] } } },
    }));
    const malformed = await useEditorStore.getState().batchPropagate();
    expect(malformed).toMatchObject({ operationId: exactRequest.operation_id, failed: 1, outcome: { kind: 'uncertain' } });
    expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[1]![0]).toEqual(exactRequest);
    expect(useEditorStore.getState().segments[1]).toEqual(target);
  });

  it.each([
    ['missing response', () => undefined],
    ['null response', () => null],
    ['missing outcome', (request: GridPropagationRequestV2) => ({ operation_id: request.operation_id })],
    ['null outcome', (request: GridPropagationRequestV2) => ({ operation_id: request.operation_id, outcome: null })],
    ['empty outcome', (request: GridPropagationRequestV2) => ({ operation_id: request.operation_id, outcome: {} })],
    ['missing applied value', (request: GridPropagationRequestV2) => ({
      operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id } },
    })],
    ['missing changes', (request: GridPropagationRequestV2) => ({
      operation_id: request.operation_id,
      outcome: { applied: { operation_id: request.operation_id, value: {} } },
    })],
    ['null changes', (request: GridPropagationRequestV2) => ({
      operation_id: request.operation_id,
      outcome: { applied: { operation_id: request.operation_id, value: { changes: null } } },
    })],
    ['multiple outcomes', (request: GridPropagationRequestV2) => {
      const response = appliedGridResponse(request);
      return { ...response, outcome: { ...response.outcome, conflict: { entity_ids: ['s2'] } } };
    }],
  ])('retains the exact uncertain request for a %s', async (_label, malformed) => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => malformed(request) as never);

    const result = await useEditorStore.getState().batchPropagate();
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];

    expect(result).toMatchObject({ operationId: request.operation_id, propagated: 0, failed: 1, outcome: { kind: 'uncertain' } });
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ request, phase: 'uncertain' });
    expect(useEditorStore.getState().segments).toEqual([donor, target]);
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('validates every snapshot before publishing any part of an applied receipt', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const targetB = { ...seg('s2'), source: 'Shared' };
    const targetC = { ...seg('s3'), source: 'Shared' };
    const rows = [donor, targetB, targetC];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: donor, editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => {
      const response = appliedGridResponse(request, rows);
      const later = response.outcome.applied.value.changes[1]!;
      response.outcome.applied.value.changes[1] = { ...later, after: { ...later.after, revision: -1 } };
      return response;
    });

    const result = await useEditorStore.getState().batchPropagate();
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];

    expect(result.outcome.kind).toBe('uncertain');
    expect(useEditorStore.getState().segments).toEqual(rows);
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ request, phase: 'uncertain' });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('accepts canonical snapshot objects whose nested keys arrive in a different order', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = {
      ...seg('s2'), source: 'Shared', speaker_raw: 'Narrator', speaker_id: 'speaker-1',
      speaker_source: 'manual' as const, phase_id: 'phase-1', phase_source: 'manual' as const,
      notes: [{ id: 'note-1', content: 'Keep this', author: 'reviewer', created_at: '2026-09-08', note_type: 'context' as const }],
      match_info: {
        match_type: 'fuzzy' as const, match_percentage: 87, tu_id: 'tu-1', tm_id: 'tm-1',
        from_client_tm: true, original_source: 'Shared',
      },
    };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor,
      editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => {
      const response = appliedGridResponse(request, [donor, target]);
      const change = response.outcome.applied.value.changes[0]!;
      change.after = {
        ...change.after,
        notes: change.after.notes.map(note => ({
          note_type: note.note_type, created_at: note.created_at, author: note.author, content: note.content, id: note.id,
        })),
        match_info: change.after.match_info && {
          original_source: change.after.match_info.original_source,
          from_client_tm: change.after.match_info.from_client_tm,
          tm_id: change.after.match_info.tm_id,
          tu_id: change.after.match_info.tu_id,
          match_percentage: change.after.match_info.match_percentage,
          match_type: change.after.match_info.match_type,
        },
        voice: {
          phase_source: change.after.voice.phase_source,
          phase_id: change.after.voice.phase_id,
          speaker_source: change.after.voice.speaker_source,
          speaker_id: change.after.voice.speaker_id,
          speaker_raw: change.after.voice.speaker_raw,
        },
      };
      return response;
    });

    const result = await useEditorStore.getState().batchPropagate();

    expect(result.outcome.kind).toBe('applied');
    expect(useEditorStore.getState().segments[1]).toMatchObject({ id: 's2', target: 'translation', revision: 1 });
    expect(useEditorStore.getState().lastPropagation).toBe(result);
    expect(useEditorStore.getState().pendingGridPropagationOperation).toBeNull();
  });

  it.each([-1, 1.5, 256])('rejects an out-of-range wire match percentage %s', async matchPercentage => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = {
      ...seg('s2'), source: 'Shared',
      match_info: {
        match_type: 'fuzzy' as const, match_percentage: 87, tu_id: 'tu-1', tm_id: 'tm-1',
        from_client_tm: false, original_source: null,
      },
    };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor,
      editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => {
      const response = appliedGridResponse(request, [donor, target]);
      const change = response.outcome.applied.value.changes[0]!;
      change.after = { ...change.after, match_info: { ...change.after.match_info!, match_percentage: matchPercentage } };
      return response;
    });

    const result = await useEditorStore.getState().batchPropagate();

    expect(result.outcome.kind).toBe('uncertain');
    expect(useEditorStore.getState().segments).toEqual([donor, target]);
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ phase: 'uncertain' });
  });

  it('rejects a reordered composite receipt without publishing a prefix', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const targetB = { ...seg('s2'), source: 'Shared' };
    const targetC = { ...seg('s3'), source: 'Shared' };
    const rows = [donor, targetB, targetC];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: donor, editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => {
      const response = appliedGridResponse(request, rows);
      response.outcome.applied.value.changes.reverse();
      return response;
    });

    const result = await useEditorStore.getState().batchPropagate();

    expect(result.outcome.kind).toBe('uncertain');
    expect(useEditorStore.getState().segments).toEqual(rows);
    expect(useEditorStore.getState().lastPropagation).toBeNull();
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ phase: 'uncertain' });
  });

  it('does not publish a late grid success into a replacement project session', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    let finish!: (response: ReturnType<typeof appliedGridResponse>) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));

    const grid = useEditorStore.getState().batchPropagate();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    useProjectStore.setState({ currentProject: { id: 'replacement' } as never, currentFile: null });
    useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, error: 'replacement message' });
    finish(appliedGridResponse(request, [donor, target]));
    await grid;

    expect(useEditorStore.getState()).toMatchObject({ segments: [], currentSegment: null, error: 'replacement message', lastPropagation: null });
  });

  it('retains an exact uncertain grid without replacing the new project error', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    let reject!: (error: Error) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(() => new Promise((_, fail) => { reject = fail; }));

    const grid = useEditorStore.getState().batchPropagate();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    useProjectStore.setState({ currentProject: { id: 'replacement' } as never, currentFile: null });
    useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, error: 'replacement message' });
    reject(new Error('old transport failure'));
    await grid;

    expect(useEditorStore.getState().error).toBe('replacement message');
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ request, phase: 'uncertain' });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('ignores a late grid success after the same project is reopened', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    let session = 1;
    vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    let finish!: (response: ReturnType<typeof appliedGridResponse>) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));

    const grid = useEditorStore.getState().batchPropagate();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    session = 2;
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor,
      editingTarget: donor.target, selectionOwnerToken: 'reopened-owner', lastPropagation: null });
    finish(appliedGridResponse(request, [donor, target]));
    await grid;

    expect(useEditorStore.getState().segments[1]).toEqual(target);
    expect(useEditorStore.getState().lastPropagation).toBeNull();
    expect(useEditorStore.getState().pendingGridPropagationOperation).toBeNull();
  });

  it('returns no_targets with legacy skip counts without allocating or dispatching an operation', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const locked = { ...seg('s2'), source: 'Shared', locked: true };
    const translated = { ...seg('s3', 'other'), source: 'Shared' };
    const noDonorA = { ...seg('s4'), source: 'Blank group' };
    const noDonorB = { ...seg('s5'), source: 'Blank group' };
    const rows = [donor, locked, translated, noDonorA, noDonorB];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: donor, editingTarget: donor.target, isDirty: false });

    const result = await useEditorStore.getState().batchPropagate();

    expect(result).toMatchObject({ operationId: null, skipped: 4, propagated: 0, failed: 0, outcome: { kind: 'no_targets' } });
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingGridPropagationOperation).toBeNull();
  });

  it.each([
    ['source', (donor: Segment, target: Segment) => [{ ...donor, source: 'Changed source' }, target]],
    ['lock', (donor: Segment, target: Segment) => [donor, { ...target, locked: true }]],
    ['empty target', (donor: Segment, target: Segment) => [donor, { ...target, target: 'filled elsewhere' }]],
    ['external revision', (donor: Segment, target: Segment) => [donor, { ...target, revision: 99 }]],
  ] as const)('cancels the whole queued grid when %s membership changes before IPC', async (_label, change) => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });

    const grid = useEditorStore.getState().batchPropagate();
    const changed = change(donor, target);
    useEditorStore.setState({ segments: [...changed], filteredSegments: [...changed] });
    const result = await grid;

    expect(result).toMatchObject({ operationId: null, propagated: 0, failed: 1,
      outcome: { kind: 'not_dispatched', reason: 'context_changed' } });
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingGridPropagationOperation).toBeNull();
  });

  it('requires a live binding at entry and reacquires it after queued predecessors', async () => {
    const donor = { ...seg('s1', 'old'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    releaseNativeBinding();
    const unavailable = await useEditorStore.getState().batchPropagate();
    expect(unavailable.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'authority' });
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();

    let calls = 0;
    releaseNativeBinding = registerEditorNativeBindingProvider(() => ++calls === 1
      ? { app_id: 'housecat', project_id: 'p', session_id: 's', window_id: 'main', generation: 1 }
      : null);
    const deniedLate = await useEditorStore.getState().batchPropagate();
    expect(calls).toBe(2);
    expect(deniedLate.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'authority' });
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
  });

  it('cancels before IPC when editor authority is lost after the grid is queued', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });

    const grid = useEditorStore.getState().batchPropagate();
    const deny = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      const result = await grid;
      expect(result.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'authority' });
      expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
    } finally { deny(); }
  });

  it('cancels a queued grid when its project session changes before dispatch', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    let session = 1;
    vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });

    const grid = useEditorStore.getState().batchPropagate();
    session = 2;
    const result = await grid;

    expect(result.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'context_changed' });
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
  });

  it('cancels a queued project-wide grid when a file scope is selected before dispatch', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });

    const grid = useEditorStore.getState().batchPropagate();
    useProjectStore.setState({ currentFile: { id: 'f', project_id: 'p' } as never });
    const result = await grid;

    expect(result.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'context_changed' });
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
  });

  it('reconciles confirm-all into a target selected mid-flight', async () => {
    const first = { ...seg('s1', 'one'), status: 'translated' as const };
    const second = { ...seg('s2', 'two'), status: 'translated' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'one', isDirty: false });
    let resolveFirst!: () => void;
    let resolveSecond!: () => void;
    vi.spyOn(segmentApi, 'confirm')
      .mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise(resolve => { resolveSecond = resolve; }));

    const confirming = useEditorStore.getState().confirmAllSegments();
    await Promise.resolve();
    resolveFirst();
    await Promise.resolve();
    useEditorStore.setState({ currentSegment: second, editingTarget: 'two', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolveSecond();
    await confirming;

    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's2', status: 'reviewed' });
  });

  it('reconciles clear-all into a target selected mid-flight', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'one', isDirty: false });
    let resolveFirst!: () => void;
    let resolveSecond!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveFirst = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSecond = () => resolve(null); }));

    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    resolveFirst();
    await Promise.resolve();
    useEditorStore.setState({ currentSegment: second, editingTarget: 'two', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolveSecond();
    await clearing;

    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's2', target: '' });
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('preserves a newer current draft while propagation advances its canonical baseline', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: 'new draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')?.target).toBe('shared translation');
    expect(state.currentSegment?.target).toBe('shared translation');
    expect(state.editingTarget).toBe('new draft');
    expect(state.isDirty).toBe(true);
  });

  it('reconciles propagation undo into canonical and current state', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', status: 'draft' as const, revision: 1 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: target,
      editingTarget: 'shared translation', isDirty: false,
      lastPropagation: { projectId: 'p', fileId: 'f', sourceSegmentId: 's1', targetSegmentIds: ['s2'], translatedText: 'shared translation', count: 1, operationToken: 'propagation-undo-test', operationId: 'propagation-op', requestSchema: 2 },
    });
    const before = toSnapshotV2({ ...target, target: '', target_present: false }, 0);
    const after = toSnapshotV2(target, 1);
    batchReceipts.set('propagation-op', { changes: [{ segment_id: 's2', changed: true, before, after }] });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().undoLastPropagation();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')).toMatchObject({ target: '', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: '', status: 'draft' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
    expect(state.lastPropagation).toBeNull();
  });

  it('restores each propagated target exact target and status after undo and reload [L02 regression]', async () => {
    const donorA = { ...seg('s1', 'shared translation'), source: 'Repeated source', status: 'reviewed' as const, revision: 4 };
    const targetB = { ...seg('s2', 'B before propagation'), source: 'Repeated source', status: 'translated' as const, revision: 7, staged: true,
      notes: [{ id: 'nb', content: 'B note', author: null, created_at: '', note_type: 'instruction' as const }],
      speaker_raw: 'B speaker', speaker_source: 'parser' as const };
    const targetC = { ...seg('s3', 'C before propagation'), source: 'Repeated source', status: 'approved' as const, revision: 11,
      notes: [{ id: 'nc', content: 'C note', author: null, created_at: '', note_type: 'warning' as const }] };
    const before = new Map([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    const durable = new Map<string, Segment>([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    const editableSnapshot = (segment: Segment | undefined) => segment && ({
      id: segment.id,
      project_id: segment.project_id,
      file_id: segment.file_id,
      target: segment.target,
      status: segment.status,
      notes: segment.notes,
      staged: segment.staged,
      match_info: segment.match_info,
      speaker_raw: segment.speaker_raw,
      speaker_source: segment.speaker_source,
    });
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [donorA, targetB, targetC], filteredSegments: [donorA, targetB, targetC],
      currentSegment: donorA, editingTarget: donorA.target, isDirty: false, lastPropagation: null,
    });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(async request => {
      const response = appliedBatchResponse(request, Array.from(durable.values()));
      for (const change of response.outcome.applied.value.changes) {
        durable.set(change.segment_id, mergeSnapshotForTest(durable.get(change.segment_id)!, change.after));
      }
      return response;
    });
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementation(async request => {
      const response = appliedUndoResponse(request);
      for (const change of response.outcome.applied.value.changes) {
        durable.set(change.segment_id, mergeSnapshotForTest(durable.get(change.segment_id)!, change.after));
      }
      return response;
    });
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(async () =>
      [donorA.id, targetB.id, targetC.id].map(id => ({ ...durable.get(id)! })));

    await useEditorStore.getState().propagateTranslation(donorA.id, [targetB.id, targetC.id]);
    await useEditorStore.getState().undoLastPropagation();
    await useEditorStore.getState().loadSegments('f');

    expect(editableSnapshot(durable.get(donorA.id))).toEqual(editableSnapshot(before.get(donorA.id)));
    expect(editableSnapshot(durable.get(targetB.id))).toEqual(editableSnapshot(before.get(targetB.id)));
    expect(editableSnapshot(durable.get(targetC.id))).toEqual(editableSnapshot(before.get(targetC.id)));
    expect(useEditorStore.getState().segments.map(editableSnapshot)).toEqual(
      [donorA.id, targetB.id, targetC.id].map(id => editableSnapshot(before.get(id))),
    );
  });

  it('conflicts atomically when a target is edited after propagation [L02 regression]', async () => {
    const donorA = { ...seg('s1', 'shared translation'), source: 'Repeated source', status: 'reviewed' as const, revision: 4 };
    const targetB = { ...seg('s2', 'B before propagation'), source: 'Repeated source', status: 'translated' as const, revision: 7 };
    const targetC = { ...seg('s3', 'C before propagation'), source: 'Repeated source', status: 'approved' as const, revision: 11 };
    const durable = new Map<string, Segment>([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [donorA, targetB, targetC], filteredSegments: [donorA, targetB, targetC],
      currentSegment: donorA, editingTarget: donorA.target, isDirty: false, lastPropagation: null,
    });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(async request => {
      const response = appliedBatchResponse(request, Array.from(durable.values()));
      for (const change of response.outcome.applied.value.changes) {
        durable.set(change.segment_id, mergeSnapshotForTest(durable.get(change.segment_id)!, change.after));
      }
      return response;
    });
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(async () =>
      [donorA.id, targetB.id, targetC.id].map(id => ({ ...durable.get(id)! })));

    await useEditorStore.getState().propagateTranslation(donorA.id, [targetB.id, targetC.id]);
    const propagatedC = { ...durable.get(targetC.id)! };
    const externallyEditedB = {
      ...durable.get(targetB.id)!, target: 'B second edit', status: 'reviewed' as const,
      revision: durable.get(targetB.id)!.revision + 1,
    };
    durable.set(targetB.id, externallyEditedB);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementation(async request => ({
      operation_id: request.operation_id,
      outcome: { conflict: { entity_ids: [targetB.id] } },
    }));

    await useEditorStore.getState().undoLastPropagation();
    const conflictError = useEditorStore.getState().error;
    await useEditorStore.getState().loadSegments('f');

    expect(durable.get(targetB.id)).toMatchObject(externallyEditedB);
    expect(durable.get(targetC.id)).toMatchObject(propagatedC);
    expect(useEditorStore.getState().lastPropagation).not.toBeNull();
    expect(conflictError).toContain('changed');
  });

  it('rolls back every propagation target when one database write fails [L02 regression]', async () => {
    const donorA = { ...seg('s1', 'shared translation'), source: 'Repeated source', status: 'reviewed' as const, revision: 4 };
    const targetB = { ...seg('s2', 'B before propagation'), source: 'Repeated source', status: 'translated' as const, revision: 7 };
    const targetC = { ...seg('s3', 'C before propagation'), source: 'Repeated source', status: 'approved' as const, revision: 11 };
    const before = new Map([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    const durable = new Map<string, Segment>([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [donorA, targetB, targetC], filteredSegments: [donorA, targetB, targetC],
      currentSegment: donorA, editingTarget: donorA.target, isDirty: false, lastPropagation: null,
    });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(async request => ({
      operation_id: request.operation_id,
      outcome: { rejected: { code: 'database_write_failed', message: 'Atomic propagation rolled back after target C failed' } },
    }));
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(async () =>
      [donorA.id, targetB.id, targetC.id].map(id => ({ ...durable.get(id)! })));

    const result = await useEditorStore.getState().propagateTranslation(donorA.id, [targetB.id, targetC.id]);
    await useEditorStore.getState().loadSegments('f');

    expect(result).toMatchObject({ count: 0, failed: 2 });
    expect(durable.get(targetB.id)).toMatchObject(before.get(targetB.id)!);
    expect(durable.get(targetC.id)).toMatchObject(before.get(targetC.id)!);
    expect(useEditorStore.getState().segments.find(segment => segment.id === targetB.id)).toMatchObject(before.get(targetB.id)!);
    expect(useEditorStore.getState().segments.find(segment => segment.id === targetC.id)).toMatchObject(before.get(targetC.id)!);
  });

  it('reconciles project-wide propagation undo to a cross-file target identity', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'fa', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'fb', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: 'shared translation', isDirty: false,
    });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(useEditorStore.getState().lastPropagation?.targetIdentities).toEqual([
      { projectId: 'p', fileId: 'fb', segmentId: 's2' },
    ]);
    useEditorStore.setState({ currentSegment: { ...target, target: 'shared translation', status: 'draft' }, editingTarget: 'shared translation', isDirty: false });
    await useEditorStore.getState().undoLastPropagation();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.file_id === 'fb' && s.id === 's2')).toMatchObject({ target: '', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ file_id: 'fb', id: 's2', target: '' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
    expect(state.lastPropagation).toBeNull();
  });

  it('keeps project-wide Undo valid after selecting the target file', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'fa', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'fb', source: 'Shared' };
    const fileB = { id: 'fb', project_id: 'p', filename: 'b.po' } as never;
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [fileB] });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    useProjectStore.getState().selectFile(fileB);
    useEditorStore.setState({ segments: [target], filteredSegments: [target], currentSegment: { ...target, target: 'shared translation', status: 'draft' }, editingTarget: 'shared translation', isDirty: false });
    await useEditorStore.getState().undoLastPropagation();

    expect(useEditorStore.getState().segments[0]).toMatchObject({ file_id: 'fb', target: '' });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('suppresses late propagation errors after a selection replacement', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let rejectPropagation!: (error: Error) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(() => new Promise((_, reject) => { rejectPropagation = reject; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    useEditorStore.getState().setSearchQuery('Source s2');
    rejectPropagation(new Error('late propagation failure'));
    await propagation;

    expect(useEditorStore.getState().error).toBeNull();
  });

  it('reconciles batch propagation into a clean current target', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: '', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().batchPropagate();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')).toMatchObject({ target: 'shared translation', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: 'shared translation', status: 'draft' });
    expect(state.editingTarget).toBe('shared translation');
    expect(state.isDirty).toBe(false);
  });

  it('preserves a newer current draft during batch propagation', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: 'new draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().batchPropagate();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')?.target).toBe('shared translation');
    expect(state.currentSegment?.target).toBe('shared translation');
    expect(state.editingTarget).toBe('new draft');
    expect(state.isDirty).toBe(true);
  });

  it('suppresses batch propagation errors after a selection replacement', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let rejectBatch!: (error: Error) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementation(() => new Promise((_, reject) => { rejectBatch = reject; }));

    const batch = useEditorStore.getState().batchPropagate();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    useEditorStore.getState().setSearchQuery('Source s2');
    rejectBatch(new Error('late batch failure'));
    await batch;

    expect(useEditorStore.getState().error).toBeNull();
  });

  it('suppresses confirm-all errors after the project closes', async () => {
    const segment = seg('s1', 'translated');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'translated', isDirty: false });
    let rejectConfirm!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise((_, reject) => { rejectConfirm = reject; }));

    const confirming = useEditorStore.getState().confirmAllSegments();
    useProjectStore.getState().closeProject();
    await Promise.resolve();
    rejectConfirm(new Error('late confirm-all failure'));
    await confirming;

    expect(useEditorStore.getState().error).toBeNull();
    expect(useProjectStore.getState().currentProject).toBeNull();
  });

  it('does not overwrite a changed selection when propagation completes', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: '', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    const state = useEditorStore.getState();
    expect(state.segments.find(segment => segment.id === 's2')).toMatchObject({ target: 'shared translation' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: '' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
  });

  it('preserves a newer draft when propagation completes after target selection', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: 'new draft', isDirty: true, selectionOwnerToken: 'selection-new' });
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    const state = useEditorStore.getState();
    expect(state.segments.find(segment => segment.id === 's2')?.target).toBe('shared translation');
    expect(state.currentSegment?.target).toBe('');
    expect(state.editingTarget).toBe('new draft');
    expect(state.isDirty).toBe(true);
  });

  it('updates a target selected during propagation undo to an empty clean baseline', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', status: 'draft' as const, revision: 1 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: 'shared translation', isDirty: false,
      lastPropagation: { projectId: 'p', fileId: 'f', sourceSegmentId: 's1', targetSegmentIds: ['s2'], translatedText: 'shared translation', count: 1, operationToken: 'undo-selected-test', operationId: 'undo-selected-original', requestSchema: 2 },
    });
    batchReceipts.set('undo-selected-original', { changes: [{
      segment_id: 's2', changed: true, before: toSnapshotV2({ ...target, target: '', target_present: false }, 0), after: toSnapshotV2(target, 1),
    }] });
    let resolveUndo!: (response: ReturnType<typeof appliedUndoResponse>) => void;
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolveUndo = resolve; }));

    const undo = useEditorStore.getState().undoLastPropagation();
    await vi.waitFor(() => expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: 'shared translation', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolveUndo(appliedUndoResponse(request));
    await undo;

    const state = useEditorStore.getState();
    expect(state.segments.find(segment => segment.id === 's2')).toMatchObject({ target: '' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: 'shared translation' });
    expect(state.editingTarget).toBe('shared translation');
    expect(state.isDirty).toBe(false);
  });

  it('queues a later save behind the atomic grid publisher and lets that save win', async () => {
    const source = { ...seg('s1', 'batch-old'), source: 'Shared' };
    const second = { ...seg('s2'), source: 'Shared' };
    const third = { ...seg('s3'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, second, third], filteredSegments: [source, second, third], currentSegment: source, editingTarget: 'batch-old', isDirty: false });
    let resolveNewer!: () => void;
    const update = vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementation(() => new Promise<Segment | null>(resolve => { resolveNewer = () => resolve({ ...second, target: 'newer-save', revision: 2 }); }));
    let resolveGrid!: (response: ReturnType<typeof appliedGridResponse>) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementation(() => new Promise(resolve => { resolveGrid = resolve; }));

    const batch = useEditorStore.getState().batchPropagate();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: second, editingTarget: 'newer-save', isDirty: true, selectionOwnerToken: 'selection-new' });
    const newerSave = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(update).not.toHaveBeenCalled();
    resolveGrid(appliedGridResponse(request));
    await vi.waitFor(() => expect(update).toHaveBeenCalledOnce());
    resolveNewer();
    await Promise.all([batch, newerSave]);

    expect(useEditorStore.getState().segments.find(s => s.id === 's2')?.target).toBe('newer-save');
    expect(useEditorStore.getState().currentSegment?.target).toBe('newer-save');
    expect(useEditorStore.getState().editingTarget).toBe('newer-save');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('orders an acknowledged donor save, one grid request, and a later target save', async () => {
    const donor = { ...seg('s1', 'old donor'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared', revision: 0 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: 'saved donor', isDirty: true });
    let finishDonor!: () => void;
    const update = vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise(resolve => { finishDonor = () => resolve({ ...donor, target: 'saved donor', revision: 5 }); }))
      .mockResolvedValueOnce({ ...target, target: 'later draft', revision: 2 });
    let finishGrid!: (response: ReturnType<typeof appliedGridResponse>) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(() => new Promise(resolve => { finishGrid = resolve; }));

    const donorSave = useEditorStore.getState().saveSegment();
    const grid = useEditorStore.getState().batchPropagate();
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
    finishDonor();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    expect(request.groups[0]).toMatchObject({ donor_expected_revision: 5, donor_expected_source: 'Shared',
      targets: [{ segment_id: 's2', expected_revision: 0 }] });
    useEditorStore.setState({ currentSegment: target, editingTarget: 'later draft', isDirty: true, selectionOwnerToken: 'target-owner' });
    const targetSave = useEditorStore.getState().saveSegment();
    expect(update).toHaveBeenCalledTimes(1);
    finishGrid(appliedGridResponse(request));
    await Promise.all([donorSave, grid, targetSave]);

    expect(update.mock.calls[1]?.[4]).toBe(1);
    expect(useEditorStore.getState()).toMatchObject({ currentSegment: { id: 's2', target: 'later draft', revision: 2 }, editingTarget: 'later draft', isDirty: false });
  });

  it('cancels the complete grid when an earlier queued save fills a planned target', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: target, editingTarget: 'manual target', isDirty: true });
    let finishSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementationOnce(() => new Promise(resolve => {
      finishSave = () => resolve({ ...target, target: 'manual target', revision: 1 });
    }));

    const save = useEditorStore.getState().saveSegment();
    useEditorStore.setState({ currentSegment: donor, editingTarget: donor.target, isDirty: false, selectionOwnerToken: 'donor-owner' });
    const grid = useEditorStore.getState().batchPropagate();
    finishSave();
    await save;
    const result = await grid;

    expect(result.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'context_changed' });
    expect(batchEditApi.applyGridPropagationV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().segments.find(row => row.id === 's2')).toMatchObject({ target: 'manual target', revision: 1 });
  });

  it('keeps an uncertain grid and blocks a later same-key save without speculative publication', async () => {
    const source = { ...seg('s1', 'batch-old'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'batch-old', isDirty: false });
    let rejectBatch!: (error: Error) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementation(() => new Promise((_, reject) => { rejectBatch = reject; }));
    const update = vi.spyOn(segmentApi, 'updateTarget');

    const batch = useEditorStore.getState().batchPropagate();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    useEditorStore.setState({ currentSegment: target, editingTarget: 'newer-save', isDirty: true });
    const saving = useEditorStore.getState().saveSegment();
    rejectBatch(new Error('superseded batch failure'));
    await batch;
    await expect(saving).rejects.toThrow('still uncertain');

    expect(update).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ phase: 'uncertain' });
    expect(useEditorStore.getState().segments.find(s => s.id === 's2')?.target).toBe('');
    await expect(settleEditorWrites()).resolves.toBe(false);
  });

  it('reserves all propagation targets before a newer later-target save intent', async () => {
    const source = { ...seg('s1', 'aggregate-old'), source: 'Shared' };
    const firstTarget = { ...seg('s2'), source: 'Shared' };
    const laterTarget = { ...seg('s3'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, firstTarget, laterTarget], filteredSegments: [source, firstTarget, laterTarget], currentSegment: source, editingTarget: 'aggregate-old', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));
    const save = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ ...laterTarget, target: 'newer-save', revision: 2 });

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2', 's3']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: laterTarget, editingTarget: 'newer-save', editingTargetPresent: true, isDirty: true });
    const saving = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(save).not.toHaveBeenCalled();
    resolvePropagation(appliedBatchResponse(request));
    await Promise.all([propagation, saving]);

    // Re-targeted (L02-10): the later save is the schema-2 write, Set("newer-save") against the acknowledged revision.
    expect(save).toHaveBeenCalledWith('s3', 'newer-save', 'draft', { notification: 'interactive' }, 1, 'present');
    expect(useEditorStore.getState().segments.find(s => s.id === 's3')?.target).toBe('newer-save');
  });

  it('orders a pending donor save, one atomic batch, and a later target save', async () => {
    const source = { ...seg('s1', 'old donor'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared', revision: 0 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'saved donor', isDirty: true });
    let resolveDonorSave!: () => void;
    const update = vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise(resolve => { resolveDonorSave = () => resolve({ ...source, target: 'saved donor', revision: 5 }); }))
      .mockResolvedValueOnce({ ...target, target: 'later target draft', revision: 2 });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const donorSave = useEditorStore.getState().saveSegment();
    useEditorStore.setState({ currentSegment: target, editingTarget: '', isDirty: false, selectionOwnerToken: 'target-owner' });
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    useEditorStore.getState().setEditingTarget('later target draft');
    const targetSave = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    expect(update).toHaveBeenCalledTimes(1);

    resolveDonorSave();
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    expect(request).toMatchObject({
      intent: { source_expected_revision: 5 },
      changes: [{ expected_revision: 0, patch: { target: { set: 'saved donor' }, status: { set: 'draft' } } }],
    });
    expect(update).toHaveBeenCalledTimes(1);
    resolvePropagation(appliedBatchResponse(request));
    await Promise.all([donorSave, propagation, targetSave]);
    expect(update.mock.calls[1]?.[4]).toBe(1);
    expect(useEditorStore.getState()).toMatchObject({
      editingTarget: 'later target draft',
      isDirty: false,
      currentSegment: { id: 's2', target: 'later target draft', revision: 2 },
    });
  });

  it('cancels before dispatch when the donor draft changes behind a predecessor', async () => {
    const source = { ...seg('s1', 'old donor'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'saved donor', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise(resolve => {
      resolveSave = () => resolve({ ...source, target: 'saved donor', revision: 5 });
    }));

    const saving = useEditorStore.getState().saveSegment();
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    useEditorStore.getState().setEditingTarget('changed after propagation click');
    resolveSave();
    const result = await propagation;
    await saving;

    expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    expect(result).toMatchObject({ count: 0, failed: 1 });
    expect(useEditorStore.getState().editingTarget).toBe('changed after propagation click');
  });

  it('merges the acknowledged batch baseline without replacing a draft edited while awaiting it', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: '', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    useEditorStore.getState().setEditingTarget('new draft while pending');
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    expect(useEditorStore.getState().segments[1]).toMatchObject({ target: 'shared translation', revision: 1 });
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'shared translation', revision: 1 });
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'new draft while pending', isDirty: true });
  });

  it('retries an uncertain propagation with the exact durable operation ID', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2)
      .mockRejectedValueOnce(new Error('transport timeout'))
      .mockImplementationOnce(async request => appliedBatchResponse(request));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const firstId = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0].operation_id;
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ uncertain: true });
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const secondId = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[1]![0].operation_id;

    expect(secondId).toBe(firstId);
    expect(useEditorStore.getState().lastPropagation?.operationId).toBe(firstId);
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
  });

  it('does not dispatch propagation without editor write authority', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const releaseDenied = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      await useEditorStore.getState().propagateTranslation('s1', ['s2']);
      expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    } finally {
      releaseDenied();
    }
  });

  it('rechecks write authority after queued predecessors before dispatch', async () => {
    const source = { ...seg('s1', 'old donor'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'saved donor', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise(resolve => {
      resolveSave = () => resolve({ ...source, target: 'saved donor', revision: 5 });
    }));

    const saving = useEditorStore.getState().saveSegment();
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const releaseDenied = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      resolveSave();
      await Promise.all([saving, propagation]);
      expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    } finally {
      releaseDenied();
    }
  });

  it('retries an uncertain undo with the exact durable operation ID', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2)
      .mockRejectedValueOnce(new Error('transport timeout'))
      .mockImplementationOnce(async request => appliedUndoResponse(request));

    await useEditorStore.getState().undoLastPropagation(propagation);
    const firstId = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0].operation_id;
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ uncertain: true });
    await useEditorStore.getState().undoLastPropagation();
    const secondId = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[1]![0].operation_id;

    expect(secondId).toBe(firstId);
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('does not replay a queued duplicate undo after a deterministic rejection', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    let rejectUndo!: () => void;
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementation(request => new Promise(resolve => {
      rejectUndo = () => resolve({
        operation_id: request.operation_id,
        outcome: { rejected: { code: 'test', message: 'undo rejected' } },
      });
    }));

    const first = useEditorStore.getState().undoLastPropagation(propagation);
    const duplicate = useEditorStore.getState().undoLastPropagation(propagation);
    await vi.waitFor(() => expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledTimes(1));
    rejectUndo();
    await Promise.all([first, duplicate]);

    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().lastPropagation?.operationId).toBe(propagation.operationId);
  });

  it('blocks an overlapping undo while propagation outcome is unresolved', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    const olderPropagation = {
      projectId: 'p', fileId: 'f', sourceSegmentId: 'older-source', targetSegmentIds: ['s2'],
      targetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 's2' }],
      translatedText: 'older', count: 1, operationId: 'older-operation',
    };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false, lastPropagation: olderPropagation,
    });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockRejectedValueOnce(new Error('transport timeout'));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await useEditorStore.getState().undoLastPropagation(olderPropagation);

    expect(batchEditApi.undoSegmentBatchV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().error).toContain('already pending');
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ uncertain: true });
  });

  it('blocks overlapping propagation while an undo outcome is unresolved', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.applySegmentBatchV2).mockClear();
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockRejectedValueOnce(new Error('transport timeout'));

    await useEditorStore.getState().undoLastPropagation(propagation);
    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    expect(result).toMatchObject({ count: 0, failed: 1 });
    expect(useEditorStore.getState().error).toContain('already pending');
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ uncertain: true });
  });

  it('blocks native handoff after an uncertain durable propagation settles', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockRejectedValueOnce(new Error('transport timeout'));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ uncertain: true });
    await expect(settleEditorWrites()).resolves.toBe(false);
  });

  it('keeps an accepted grid as the latest undoable operation when an overlapping direct call is rejected', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    let finishGrid!: (response: ReturnType<typeof appliedGridResponse>) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(() => new Promise(resolve => { finishGrid = resolve; }));

    const grid = useEditorStore.getState().batchPropagate();
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    const blocked = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(blocked).toMatchObject({ count: 0, failed: 1 });
    expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    finishGrid(appliedGridResponse(request));
    const applied = await grid;

    expect(useEditorStore.getState().lastPropagation).toBe(applied);
    await useEditorStore.getState().undoLastPropagation(applied);
    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledWith(
      expect.objectContaining({ original_operation_id: request.operation_id }),
      expect.objectContaining({ app_id: 'housecat', project_id: 'p' }),
    );
  });

  it('deduplicates a grid click while its first request is in flight', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    let finish!: (response: ReturnType<typeof appliedGridResponse>) => void;
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));

    const first = useEditorStore.getState().batchPropagate();
    const duplicate = await useEditorStore.getState().batchPropagate();
    expect(duplicate.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'pending_operation' });
    await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce());
    const request = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    finish(appliedGridResponse(request));
    await first;
    expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledOnce();
  });

  it('blocks an overlapping undo while a grid result is uncertain', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    const older = {
      projectId: 'p', fileId: 'f', sourceSegmentId: 'old', targetSegmentIds: ['s2'],
      targetIdentities: [toIdentityForTest(target)], translatedText: 'old', count: 1, operationId: 'old-operation',
    };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor,
      editingTarget: donor.target, isDirty: false, lastPropagation: older });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockRejectedValueOnce(new Error('lost response'));

    await useEditorStore.getState().batchPropagate();
    await useEditorStore.getState().undoLastPropagation(older);

    expect(batchEditApi.undoSegmentBatchV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().lastPropagation).toBe(older);
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ phase: 'uncertain' });
  });

  it('deduplicates queued uncertain-grid retries and reacquires a fresh binding for the exact request', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    let generation = 0;
    const stopBinding = registerEditorNativeBindingProvider(() => ({
      app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: ++generation,
    }));
    try {
      vi.mocked(batchEditApi.applyGridPropagationV2).mockRejectedValueOnce(new Error('lost response'));
      await useEditorStore.getState().batchPropagate();
      const exactRequest = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
      const firstBinding = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![1];
      useEditorStore.setState({ segments: [], filteredSegments: [] });
      let finishRetry!: (response: ReturnType<typeof appliedGridResponse>) => void;
      vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(() => new Promise(resolve => { finishRetry = resolve; }));

      const firstRetry = useEditorStore.getState().batchPropagate();
      const duplicate = await useEditorStore.getState().batchPropagate();
      expect(duplicate.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'pending_operation' });
      await vi.waitFor(() => expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledTimes(2));
      expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[1]![0]).toEqual(exactRequest);
      expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[1]![1].generation).toBeGreaterThan(firstBinding.generation);
      finishRetry(appliedGridResponse(exactRequest, [donor, target]));
      const retried = await firstRetry;
      expect(retried).toMatchObject({ operationId: exactRequest.operation_id, outcome: { kind: 'applied' } });
      expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledTimes(2);
    } finally { stopBinding(); }
  });

  it('does not rewind refreshed authoritative rows when retry returns a historic applied receipt', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared', revision: 0 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: target, editingTarget: '', isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().batchPropagate();
    const exactRequest = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];
    const refreshed = { ...target, target: 'external edit', status: 'reviewed' as const, revision: 2, modified_by: 'cli:reviewer' };
    useEditorStore.setState({ segments: [donor, refreshed], filteredSegments: [donor, refreshed], currentSegment: refreshed,
      editingTarget: 'live draft', isDirty: true });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => appliedGridResponse(request, [donor, target]));

    const recovered = await useEditorStore.getState().batchPropagate();

    expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[1]![0]).toEqual(exactRequest);
    expect(recovered.outcome.kind).toBe('applied');
    expect(useEditorStore.getState().segments[1]).toEqual(refreshed);
    expect(useEditorStore.getState().currentSegment).toEqual(refreshed);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'live draft', isDirty: true, pendingGridPropagationOperation: null });

    useEditorStore.getState().setEditingTarget('next write');
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ ...refreshed, target: 'next write', status: 'draft', revision: 3 });
    await useEditorStore.getState().saveSegment();
    // Re-targeted (L02-10): the next save is the schema-2 write against the refreshed revision.
    expect(update).toHaveBeenCalledWith('s2', 'next write', 'draft', { notification: 'interactive' }, 2, 'present');
  });

  it('does not let recovery of an older uncertain grid replace a newer disjoint propagation record', async () => {
    const donorA = { ...seg('s1', 'A translation'), source: 'Source A' };
    const targetA = { ...seg('s2'), source: 'Source A' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donorA, targetA], filteredSegments: [donorA, targetA], currentSegment: donorA,
      editingTarget: donorA.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().batchPropagate();
    const gridRequest = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];

    const donorB = { ...seg('s3', 'B translation'), source: 'Source B' };
    const targetB = { ...seg('s4'), source: 'Source B' };
    const rows = [donorA, targetA, donorB, targetB];
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: donorB,
      editingTarget: donorB.target, isDirty: false, selectionOwnerToken: 'source-b-owner' });
    const direct = await useEditorStore.getState().propagateTranslation('s3', ['s4']);
    expect(useEditorStore.getState().lastPropagation).toBe(direct);
    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => appliedGridResponse(request, [donorA, targetA]));

    const recovered = await useEditorStore.getState().batchPropagate();

    expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[1]![0]).toEqual(gridRequest);
    expect(recovered.outcome.kind).toBe('applied');
    expect(useEditorStore.getState().lastPropagation).toBe(direct);
  });

  it('cancels a queued retry after same-project reopening, then explicitly retries the same request in the new session', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    let session = 1;
    vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().batchPropagate();
    const exactRequest = vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![0];

    const staleRetry = useEditorStore.getState().batchPropagate();
    session = 2;
    const stale = await staleRetry;
    expect(stale.outcome).toMatchObject({ kind: 'not_dispatched', reason: 'context_changed' });
    expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().pendingGridPropagationOperation).toMatchObject({ phase: 'uncertain', request: exactRequest });

    vi.mocked(batchEditApi.applyGridPropagationV2).mockImplementationOnce(async request => appliedGridResponse(request, [donor, target]));
    const recovered = await useEditorStore.getState().batchPropagate();
    expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[1]![0]).toEqual(exactRequest);
    expect(recovered).toMatchObject({ operationId: exactRequest.operation_id, outcome: { kind: 'applied' } });
    expect(useEditorStore.getState().lastPropagation).toBe(recovered);
  });

  it('keeps the newer native binding when stale provider cleanup runs', async () => {
    const donor = { ...seg('s1', 'translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [donor, target], filteredSegments: [donor, target], currentSegment: donor, editingTarget: donor.target, isDirty: false });
    const staleCleanup = registerEditorNativeBindingProvider(() => ({ app_id: 'housecat', project_id: 'p', session_id: 'old', window_id: 'old', generation: 1 }));
    const currentCleanup = registerEditorNativeBindingProvider(() => ({ app_id: 'housecat', project_id: 'p', session_id: 'new', window_id: 'new', generation: 2 }));
    staleCleanup();
    try {
      await useEditorStore.getState().batchPropagate();
      expect(vi.mocked(batchEditApi.applyGridPropagationV2).mock.calls[0]![1]).toMatchObject({ session_id: 'new', window_id: 'new', generation: 2 });
    } finally { currentCleanup(); }
  });

  it('acquires the direct propagation binding after a deferred predecessor settles', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    let binding = { app_id: 'housecat', project_id: 'p', session_id: 'old', window_id: 'main', generation: 1 };
    const stopBinding = registerEditorNativeBindingProvider(() => ({ ...binding }));
    let finishLock!: () => void;
    vi.spyOn(segmentApi, 'lock').mockImplementationOnce(() => new Promise(resolve => { finishLock = resolve; }));
    try {
      const locking = useEditorStore.getState().lockSegment(true);
      const propagating = useEditorStore.getState().propagateTranslation('s1', ['s2']);
      await Promise.resolve();
      expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
      binding = { ...binding, session_id: 'fresh', generation: 2 };
      finishLock();
      await Promise.all([locking, propagating]);

      expect(vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![1])
        .toEqual(expect.objectContaining({ session_id: 'fresh', generation: 2 }));
    } finally { stopBinding(); }
  });

  it('acquires the undo binding after a deferred predecessor settles', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    let binding = { app_id: 'housecat', project_id: 'p', session_id: 'old', window_id: 'main', generation: 1 };
    const stopBinding = registerEditorNativeBindingProvider(() => ({ ...binding }));
    try {
      const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
      const propagatedTarget = useEditorStore.getState().segments.find(segment => segment.id === 's2')!;
      useEditorStore.setState({ currentSegment: propagatedTarget, editingTarget: propagatedTarget.target, isDirty: false });
      let finishLock!: () => void;
      vi.spyOn(segmentApi, 'lock').mockImplementationOnce(() => new Promise(resolve => { finishLock = resolve; }));
      const locking = useEditorStore.getState().lockSegment(true);
      const undoing = useEditorStore.getState().undoLastPropagation(propagation);
      await Promise.resolve();
      expect(batchEditApi.undoSegmentBatchV2).not.toHaveBeenCalled();
      binding = { ...binding, session_id: 'fresh', generation: 2 };
      finishLock();
      await Promise.all([locking, undoing]);

      expect(vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![1])
        .toEqual(expect.objectContaining({ session_id: 'fresh', generation: 2 }));
    } finally { stopBinding(); }
  });

  it('does not start direct propagation or undo without a live native binding', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    releaseNativeBinding();

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();

    useEditorStore.setState({ lastPropagation: {
      projectId: 'p', fileId: 'f', sourceSegmentId: 's1', targetSegmentIds: ['s2'], targetIdentities: [toIdentityForTest(target)],
      changedTargetIdentities: [toIdentityForTest(target)], translatedText: source.target, count: 1,
      operationId: 'durable-propagation', operationToken: 'durable-token',
    } });
    await useEditorStore.getState().undoLastPropagation();
    expect(batchEditApi.undoSegmentBatchV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
  });

  it('retains exact uncertain direct and undo requests when a retry has no binding', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const directRequest = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    releaseNativeBinding();
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ request: directRequest, uncertain: true });

    registerEditorNativeBindingProvider(() => ({
      app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: 2,
    }));
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(async request => appliedBatchResponse(request, [source, target]));
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockRejectedValueOnce(new Error('lost undo response'));
    await useEditorStore.getState().undoLastPropagation(propagation);
    const undoRequest = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];
    registerEditorNativeBindingProvider(() => null);
    await useEditorStore.getState().undoLastPropagation();
    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ request: undoRequest, uncertain: true });
  });

  it('retains uncertain retries when native ownership disappears after the entry check', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const directRequest = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    let directBindingReads = 0;
    registerEditorNativeBindingProvider(() => ++directBindingReads === 1
      ? { app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: 2 }
      : null);
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ request: directRequest, uncertain: true });

    registerEditorNativeBindingProvider(() => ({
      app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: 3,
    }));
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(async request => appliedBatchResponse(request, [source, target]));
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockRejectedValueOnce(new Error('lost undo response'));
    await useEditorStore.getState().undoLastPropagation(propagation);
    const undoRequest = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];
    let undoBindingReads = 0;
    registerEditorNativeBindingProvider(() => ++undoBindingReads === 1
      ? { app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: 4 }
      : null);
    await useEditorStore.getState().undoLastPropagation();
    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ request: undoRequest, uncertain: true });
  });

  it('keeps a malformed direct receipt uncertain without publishing any prefix', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const targetB = { ...seg('s2'), source: 'Shared' };
    const targetC = { ...seg('s3'), source: 'Shared' };
    const rows = [source, targetB, targetC];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: source, editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(async request => {
      const response = appliedBatchResponse(request, rows);
      const later = response.outcome.applied.value.changes[1]!;
      response.outcome.applied.value.changes[1] = { ...later, after: null as never };
      return response;
    });

    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2', 's3']);
    const request = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];

    expect(result).toMatchObject({ count: 0, failed: 2 });
    expect(useEditorStore.getState().segments).toEqual(rows);
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ request, uncertain: true });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('rejects a truncated two-target undo receipt without clearing pending state or history', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const targetB = { ...seg('s2'), source: 'Shared' };
    const targetC = { ...seg('s3'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, targetB, targetC], filteredSegments: [source, targetB, targetC], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2', 's3']);
    const propagatedRows = useEditorStore.getState().segments;
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementationOnce(async request => {
      const response = appliedUndoResponse(request);
      response.outcome.applied.value.changes.pop();
      return response;
    });

    await useEditorStore.getState().undoLastPropagation(propagation);
    const request = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];

    expect(useEditorStore.getState().segments).toEqual(propagatedRows);
    expect(useEditorStore.getState().lastPropagation).toMatchObject({
      ...propagation,
      undoOperationId: request.operation_id,
    });
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ request, uncertain: true });
  });

  it.each([
    ['a changed-false no-op', (change: SegmentChangeReceiptV2) => ({ ...change, changed: false, after: change.before })],
    ['the wrong restored target and status', (change: SegmentChangeReceiptV2) => ({
      ...change,
      after: { ...change.after, target: 'wrong restoration', status: 'approved' as const },
    })],
  ])('rejects undo receipt entry with %s', async (_label, corrupt) => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const propagatedRows = useEditorStore.getState().segments;
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementationOnce(async request => {
      const response = appliedUndoResponse(request);
      response.outcome.applied.value.changes[0] = corrupt(response.outcome.applied.value.changes[0]!) as never;
      return response;
    });

    await useEditorStore.getState().undoLastPropagation(propagation);
    const request = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];

    expect(useEditorStore.getState().segments).toEqual(propagatedRows);
    expect(useEditorStore.getState().lastPropagation).toMatchObject({
      operationId: propagation.operationId,
      undoOperationId: request.operation_id,
    });
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ request, uncertain: true });
  });

  it('undoes exactly the changed subset of a mixed changed and no-op propagation receipt', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const changedTarget = { ...seg('s2'), source: 'Shared' };
    const noOpTarget = { ...seg('s3', 'shared translation'), source: 'Shared', status: 'draft' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, changedTarget, noOpTarget], filteredSegments: [source, changedTarget, noOpTarget],
      currentSegment: source, editingTarget: source.target, isDirty: false });

    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2', 's3']);
    expect(propagation).toMatchObject({ count: 1, targetSegmentIds: ['s2', 's3'], changedTargetIdentities: [toIdentityForTest(changedTarget)] });
    await useEditorStore.getState().undoLastPropagation(propagation);

    expect(useEditorStore.getState().segments.find(segment => segment.id === 's2')).toMatchObject({ target: '', revision: 2 });
    expect(useEditorStore.getState().segments.find(segment => segment.id === 's3')).toMatchObject({ target: 'shared translation', revision: 0 });
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('deduplicates queued and in-flight retries of one uncertain direct request', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const exactRequest = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    let finishRetry!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(() => new Promise(resolve => { finishRetry = resolve; }));

    const retry = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const queuedDuplicate = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(queuedDuplicate).toMatchObject({ count: 0, failed: 1 });
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalledTimes(2));
    const inFlightDuplicate = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(inFlightDuplicate).toMatchObject({ count: 0, failed: 1 });
    expect(vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[1]![0]).toEqual(exactRequest);
    finishRetry(appliedBatchResponse(exactRequest, [source, target]));
    await retry;
    expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalledTimes(2);
  });

  it('deduplicates queued and in-flight retries of one uncertain undo request', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockRejectedValueOnce(new Error('lost undo response'));
    await useEditorStore.getState().undoLastPropagation(propagation);
    const exactRequest = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];
    let finishRetry!: (response: ReturnType<typeof appliedUndoResponse>) => void;
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementationOnce(() => new Promise(resolve => { finishRetry = resolve; }));

    const retry = useEditorStore.getState().undoLastPropagation(propagation);
    await useEditorStore.getState().undoLastPropagation(propagation);
    await vi.waitFor(() => expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledTimes(2));
    await useEditorStore.getState().undoLastPropagation(propagation);
    expect(vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[1]![0]).toEqual(exactRequest);
    finishRetry(appliedUndoResponse(exactRequest));
    await retry;
    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledTimes(2);
  });

  it('restores direct and undo uncertainty when an explicit retry also loses transport', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2)
      .mockRejectedValueOnce(new Error('lost initial response'))
      .mockRejectedValueOnce(new Error('lost retry response'));
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const directRequest = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[1]![0]).toEqual(directRequest);
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ request: directRequest, uncertain: true });

    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(async request => appliedBatchResponse(request, [source, target]));
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2)
      .mockRejectedValueOnce(new Error('lost initial undo response'))
      .mockRejectedValueOnce(new Error('lost undo retry response'));
    await useEditorStore.getState().undoLastPropagation(propagation);
    const undoRequest = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];
    await useEditorStore.getState().undoLastPropagation(propagation);
    expect(vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[1]![0]).toEqual(undoRequest);
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ request: undoRequest, uncertain: true });
  });

  it('does not rewind a refreshed row when direct retry returns a historic receipt', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target,
      editingTarget: '', isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const exactRequest = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    const refreshed = { ...target, target: 'external edit', status: 'reviewed' as const, revision: 2, modified_by: 'cli:reviewer' };
    useEditorStore.setState({ segments: [source, refreshed], filteredSegments: [source, refreshed], currentSegment: refreshed,
      editingTarget: 'live draft', isDirty: true });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(async request => appliedBatchResponse(request, [source, target]));

    const recovered = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[1]![0]).toEqual(exactRequest);
    expect(useEditorStore.getState().segments[1]).toEqual(refreshed);
    expect(useEditorStore.getState().currentSegment).toEqual(refreshed);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'live draft', isDirty: true, pendingPropagationOperation: null });
    expect(recovered.operationId).toBe(exactRequest.operation_id);

    useEditorStore.getState().setEditingTarget('next write');
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ ...refreshed, target: 'next write', status: 'draft', revision: 3 });
    await useEditorStore.getState().saveSegment();
    // Re-targeted (L02-10): the next save is the schema-2 write against the refreshed revision.
    expect(update).toHaveBeenCalledWith('s2', 'next write', 'draft', { notification: 'interactive' }, 2, 'present');
  });

  it('does not let recovery of an older direct propagation replace a newer disjoint grid record', async () => {
    const sourceA = { ...seg('s1', 'A translation'), source: 'Source A' };
    const targetA = { ...seg('s2'), source: 'Source A' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [sourceA, targetA], filteredSegments: [sourceA, targetA], currentSegment: sourceA,
      editingTarget: sourceA.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockRejectedValueOnce(new Error('lost response'));
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const directRequest = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];

    const donorB = { ...seg('s3', 'B translation'), source: 'Source B' };
    const targetB = { ...seg('s4'), source: 'Source B' };
    useEditorStore.setState({ segments: [donorB, targetB], filteredSegments: [donorB, targetB], currentSegment: donorB,
      editingTarget: donorB.target, isDirty: false, selectionOwnerToken: 'source-b-owner' });
    const grid = await useEditorStore.getState().batchPropagate();
    expect(useEditorStore.getState().lastPropagation).toBe(grid);
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(async request => appliedBatchResponse(request, [sourceA, targetA]));

    const recovered = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[1]![0]).toEqual(directRequest);
    expect(recovered.operationId).toBe(directRequest.operation_id);
    expect(useEditorStore.getState().lastPropagation).toBe(grid);
  });

  it('does not rewind a refreshed row when undo retry returns a historic receipt', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockRejectedValueOnce(new Error('lost undo response'));
    await useEditorStore.getState().undoLastPropagation(propagation);
    const exactRequest = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];
    const propagatedTarget = useEditorStore.getState().segments.find(segment => segment.id === 's2')!;
    const refreshed = { ...propagatedTarget, target: 'external edit', status: 'reviewed' as const, revision: 3, modified_by: 'cli:reviewer' };
    useEditorStore.setState({ segments: [source, refreshed], filteredSegments: [source, refreshed], currentSegment: refreshed,
      editingTarget: 'live draft', isDirty: true });
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementationOnce(async request => appliedUndoResponse(request));

    await useEditorStore.getState().undoLastPropagation();

    expect(vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[1]![0]).toEqual(exactRequest);
    expect(useEditorStore.getState().segments[1]).toEqual(refreshed);
    expect(useEditorStore.getState().currentSegment).toEqual(refreshed);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'live draft', isDirty: true, pendingUndoOperation: null });

    useEditorStore.getState().setEditingTarget('next write');
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ ...refreshed, target: 'next write', status: 'draft', revision: 4 });
    await useEditorStore.getState().saveSegment();
    // Re-targeted (L02-10): the next save is the schema-2 write against the refreshed revision.
    expect(update).toHaveBeenCalledWith('s2', 'next write', 'draft', { notification: 'interactive' }, 3, 'present');
  });

  it('does not clear a newer disjoint grid record when an older undo is recovered', async () => {
    const sourceA = { ...seg('s1', 'A translation'), source: 'Source A' };
    const targetA = { ...seg('s2'), source: 'Source A' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [sourceA, targetA], filteredSegments: [sourceA, targetA], currentSegment: sourceA,
      editingTarget: sourceA.target, isDirty: false });
    const propagationA = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockRejectedValueOnce(new Error('lost undo response'));
    expect(await useEditorStore.getState().undoLastPropagation(propagationA)).toBeUndefined();
    const undoRequest = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];

    const donorB = { ...seg('s3', 'B translation'), source: 'Source B' };
    const targetB = { ...seg('s4'), source: 'Source B' };
    useEditorStore.setState({ segments: [donorB, targetB], filteredSegments: [donorB, targetB], currentSegment: donorB,
      editingTarget: donorB.target, isDirty: false, selectionOwnerToken: 'source-b-owner' });
    const gridB = await useEditorStore.getState().batchPropagate();
    expect(useEditorStore.getState().lastPropagation).toBe(gridB);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementationOnce(async request => appliedUndoResponse(request));

    const recoveredUndo = await useEditorStore.getState().undoLastPropagation(propagationA);

    expect(recoveredUndo).toMatchObject({ operation_id: undoRequest.operation_id,
      outcome: { applied: { operation_id: undoRequest.operation_id } } });
    expect(vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[1]![0]).toEqual(undoRequest);
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
    expect(useEditorStore.getState().lastPropagation).toBe(gridB);
  });

  it('does not dispatch a never-started duplicate after its project session detaches', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    let session = useProjectStore.getState().getProjectSessionToken();
    vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });

    const first = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const duplicate = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    session += 1;
    await Promise.all([first, duplicate]);

    expect(batchEditApi.applySegmentBatchV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
  });

  it('does not dispatch undo after its project session detaches', async () => {
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', revision: 1 };
    const session = useProjectStore.getState().getProjectSessionToken();
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({
      segments: [target], filteredSegments: [target], currentSegment: target, editingTarget: target.target,
      lastPropagation: {
        projectId: 'p', fileId: 'f', sourceSegmentId: 's1', targetSegmentIds: ['s2'],
        targetIdentities: [toIdentityForTest(target)], translatedText: target.target, count: 1,
        operationId: 'original-propagation', operationToken: 'toast', projectSessionToken: session,
        scopeFileId: null,
      },
    });

    const undo = useEditorStore.getState().undoLastPropagation();
    useProjectStore.setState({ currentProject: null });
    await undo;

    expect(batchEditApi.undoSegmentBatchV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
  });

  it('does not publish a late rejection into a replacement project session', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    let finish!: () => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(request => new Promise(resolve => {
      finish = () => resolve({
        operation_id: request.operation_id,
        outcome: { rejected: { code: 'test', message: 'old operation rejected' } },
      });
    }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    useProjectStore.setState({ currentProject: { id: 'other' } as never });
    useEditorStore.setState({ error: 'new project message' });
    finish();
    await propagation;

    expect(useEditorStore.getState().error).toBe('new project message');
  });

  it('replays the same uncertain ID after a project session reopens without publishing into it', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatchV2)
      .mockRejectedValueOnce(new Error('transport timeout'))
      .mockImplementationOnce(async request => appliedBatchResponse(request));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const originalId = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0].operation_id;
    useProjectStore.getState().closeProject();
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false, selectionOwnerToken: 'reopened-owner' });
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[1]![0].operation_id).toBe(originalId);
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
    expect(useEditorStore.getState().lastPropagation).toBeNull();
    expect(useEditorStore.getState().segments[1]?.target).toBe('');
  });

  it('keeps no-op receipt targets as durable undo guards', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', status: 'draft' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });

    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(result).toMatchObject({ count: 0, targetSegmentIds: ['s2'] });
    await useEditorStore.getState().undoLastPropagation(result);
    expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalledWith(expect.objectContaining({
      original_operation_id: result.operationId,
    }), expect.objectContaining({ app_id: 'housecat', project_id: 'p' }));
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('ignores an Undo action bound to an older propagation toast', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const first = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const second = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockClear();

    await useEditorStore.getState().undoLastPropagation(first);

    expect(batchEditApi.undoSegmentBatchV2).not.toHaveBeenCalled();
    expect(useEditorStore.getState().lastPropagation?.operationId).toBe(second.operationId);
  });

  it('does not publish an A to B to A propagation response into the reacquired selection', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatchV2).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: '', selectionOwnerToken: 'selection-b' });
    useEditorStore.setState({ currentSegment: source, editingTarget: source.target, selectionOwnerToken: 'selection-a-reacquired' });
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    expect(useEditorStore.getState().segments[1]?.target).toBe('shared translation');
    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's1', target: 'shared translation' });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('publishes save and lock independently when save starts first', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'lock').mockResolvedValue();

    const saving = useEditorStore.getState().saveSegment();
    const locking = useEditorStore.getState().lockSegment(true);
    await Promise.resolve();
    resolveSave();
    await Promise.all([saving, locking]);

    expect(useEditorStore.getState().segments[0]).toMatchObject({ target: 'v1', locked: true });
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'v1', locked: true });
  });

  it('publishes lock and save independently when lock starts first', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    vi.spyOn(segmentApi, 'lock').mockResolvedValue();
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const locking = useEditorStore.getState().lockSegment(true);
    const saving = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    await Promise.all([locking, saving]);

    expect(useEditorStore.getState().segments[0]).toMatchObject({ target: 'v1', locked: true });
  });

  it('keeps a durable v1 baseline when a queued v2 save fails', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveV1!: () => void;
    let rejectV2!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveV1 = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise((_, reject) => { rejectV2 = reject; }));

    const savingV1 = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('v2');
    const savingV2 = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    resolveV1();
    await Promise.resolve();
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
    await new Promise(resolve => setTimeout(resolve, 0));
    rejectV2(new Error('v2 failed'));
    await Promise.all([savingV1, savingV2]);

    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('preserves an undo baseline when a newer queued save fails', async () => {
    const segment = { ...seg('s1', 'v1'), revision: 1 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false,
      lastPropagation: { projectId: 'p', fileId: 'f', sourceSegmentId: 'source', targetSegmentIds: ['s1'], targetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 's1' }], translatedText: 'v1', count: 1, operationId: 'undo-baseline-original', requestSchema: 2 } });
    batchReceipts.set('undo-baseline-original', { changes: [{
      segment_id: 's1', changed: true, before: toSnapshotV2({ ...segment, target: '', target_present: false }, 0), after: toSnapshotV2(segment, 1),
    }] });
    let resolveUndo!: (response: ReturnType<typeof appliedUndoResponse>) => void;
    let rejectSave!: (error: Error) => void;
    vi.mocked(batchEditApi.undoSegmentBatchV2).mockImplementation(() => new Promise(resolve => { resolveUndo = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));
    const undo = useEditorStore.getState().undoLastPropagation();
    await vi.waitFor(() => expect(batchEditApi.undoSegmentBatchV2).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.undoSegmentBatchV2).mock.calls[0]![0];
    useEditorStore.getState().setEditingTarget('v2');
    const save = useEditorStore.getState().saveSegment();
    resolveUndo(appliedUndoResponse(request));
    await Promise.resolve();
    await new Promise(resolve => setTimeout(resolve, 0));
    rejectSave(new Error('new save failed'));
    await Promise.all([undo, save]);
    expect(useEditorStore.getState().segments[0]?.target).toBe('');
    expect(useEditorStore.getState().currentSegment?.target).toBe('');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('preserves reviewed baseline when a newer queued draft save fails', async () => {
    const segment = seg('s1', 'v1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveConfirm!: () => void;
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));
    const confirming = useEditorStore.getState().confirmSegment();
    useEditorStore.getState().setEditingTarget('v2');
    const saving = useEditorStore.getState().saveSegment();
    resolveConfirm();
    await Promise.resolve();
    rejectSave(new Error('new save failed'));
    await Promise.all([confirming, saving]);
    expect(useEditorStore.getState().segments[0]?.status).toBe('reviewed');
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('preserves the confirm-all baseline when a newer queued draft save fails', async () => {
    const segment = { ...seg('s1', 'v1'), status: 'translated' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveConfirm!: () => void;
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));

    const confirming = useEditorStore.getState().confirmAllSegments();
    useEditorStore.getState().setEditingTarget('v2');
    const saving = useEditorStore.getState().saveSegment();
    resolveConfirm();
    await Promise.resolve();
    rejectSave(new Error('new save failed'));
    await Promise.all([confirming, saving]);

    const state = useEditorStore.getState();
    expect(state.segments[0]).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.currentSegment).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.editingTarget).toBe('v2');
    expect(state.isDirty).toBe(true);
  });

  it('saves a dirty current row before confirming all', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'new draft', editingTargetPresent: true, isDirty: true });
    desktop(); answerEditV2();
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue();

    const result = await useEditorStore.getState().confirmAllSegments();

    expect(result.confirmed).toBe(1);
    // Re-targeted under root authority (L02-10): the editor's own save is the
    // schema-2 request, Set("new draft") against the revision it read, and
    // the bulk confirmation presents the revision that save acknowledged.
    expect(editRequestsV2()).toEqual([{ operation_id: expect.any(String), segment_id: 's1', expected_revision: 0,
      patch: { target: { set: 'new draft' }, status: { set: 'draft' } } }]);
    expect(segmentApi.confirm).toHaveBeenCalledWith('s1', expect.anything(), 1);
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'new draft', status: 'reviewed' });
    expect(useEditorStore.getState().editingTarget).toBe('new draft');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('serializes clear before a later save intent', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveClear!: () => void;
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const clearing = useEditorStore.getState().clearAllTargets();
    const saving = useEditorStore.getState().saveSegment();
    resolveClear();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(2);
    resolveSave();
    await Promise.all([clearing, saving]);
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
  });

  it('serializes save before clear and leaves the current editor empty and clean', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    let resolveClear!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    resolveSave();
    await Promise.resolve();
    await Promise.resolve();
    // Re-targeted (L02-10): the clear is Unset over schema 2 against the revision the row was read at.
    expect(segmentApi.updateTarget).toHaveBeenNthCalledWith(2, 's1', '', expect.anything(), expect.anything(), 0, 'absent');
    resolveClear();
    await Promise.all([saving, clearing]);

    const state = useEditorStore.getState();
    expect(state.segments[0]?.target).toBe('');
    expect(state.currentSegment?.target).toBe('');
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
  });

  it('reconciles clear into a retained filtered current selection', async () => {
    const segment = seg('s1', 'v1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveClear!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }));

    const clearing = useEditorStore.getState().clearAllTargets();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveClear();
    await clearing;

    const state = useEditorStore.getState();
    expect(state.currentSegment).toMatchObject({ id: 's1', target: '' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
  });

  it('preserves the clear-all baseline when a newer queued draft save fails', async () => {
    const segment = seg('s1', 'v1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveClear!: () => void;
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise((_, reject) => { rejectSave = reject; }));

    const clearing = useEditorStore.getState().clearAllTargets();
    useEditorStore.getState().setEditingTarget('v2');
    const saving = useEditorStore.getState().saveSegment();
    resolveClear();
    await Promise.resolve();
    rejectSave(new Error('new save failed'));
    await Promise.all([clearing, saving]);

    const state = useEditorStore.getState();
    expect(state.segments[0]).toMatchObject({ target: '', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ target: '', status: 'draft' });
    expect(state.editingTarget).toBe('v2');
    expect(state.isDirty).toBe(true);
  });

  it('clears the canonical target when the live draft is already empty', async () => {
    const segment = seg('s1', 'persisted');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: '', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const result = await useEditorStore.getState().clearAllTargets();

    expect(result.cleared).toBe(1);
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(1);
    // Re-targeted (L02-10): the clear is Unset over schema 2 against the revision the row was read at.
    expect(segmentApi.updateTarget).toHaveBeenCalledWith('s1', '', expect.anything(), expect.anything(), 0, 'absent');
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: '', status: 'draft' });
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('resets a nonempty draft even when its canonical target is already empty', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'draft only', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const result = await useEditorStore.getState().clearAllTargets();

    expect(result.cleared).toBe(1);
    expect(segmentApi.updateTarget).not.toHaveBeenCalled();
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: '', status: 'draft' });
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('queues clear behind an already pending save for a canonical-empty dirty draft', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'draft', isDirty: true });
    let resolveSave!: () => void;
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget').mockImplementation((_id, target) => {
      if (target === 'draft') return new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); });
      return Promise.resolve(null);
    });

    const saving = useEditorStore.getState().saveSegment();
    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    expect(updateTarget).toHaveBeenCalledTimes(1);
    resolveSave();
    await Promise.all([saving, clearing]);

    expect(updateTarget.mock.calls.map(call => call[1])).toEqual(['draft', '']);
    expect(useEditorStore.getState().currentSegment?.target).toBe('');
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('clears a noncurrent row whose durable save is queued behind an empty canonical baseline', async () => {
    const first = seg('s1');
    const second = seg('s2');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: second, editingTarget: 'queued draft', isDirty: true });
    let resolveSave!: () => void;
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget').mockImplementation((_id, target) => {
      if (target === 'queued draft') return new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); });
      return Promise.resolve(null);
    });

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.setState({ currentSegment: first, editingTarget: '', isDirty: false, selectionOwnerToken: 'selection-other' });
    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    expect(updateTarget).toHaveBeenCalledTimes(1);
    resolveSave();
    await Promise.all([saving, clearing]);

    expect(updateTarget.mock.calls.map(call => call[1])).toEqual(['queued draft', '']);
  });

  it('waits for project mutation tails before a durable replacement can proceed', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'pending save', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockReturnValue(new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    let released = false;
    const barrier = useEditorStore.getState().awaitProjectMutations('p').then(() => { released = true; });
    await Promise.resolve();
    expect(released).toBe(false);
    resolveSave();
    await Promise.all([saving, barrier]);
    expect(released).toBe(true);
  });

  it('reconciles replacement rows without clobbering a newer live draft', async () => {
    const segment = seg('s1', 'old canonical');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'old canonical', isDirty: false });
    let resolveList!: (value: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByProject').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const reconciling = useEditorStore.getState().reconcileProjectSegments('p');
    useEditorStore.getState().setEditingTarget('newer user draft');
    resolveList([{ ...segment, target: 'replacement canonical' }]);
    await reconciling;

    const state = useEditorStore.getState();
    expect(state.currentSegment?.target).toBe('replacement canonical');
    expect(state.editingTarget).toBe('newer user draft');
    expect(state.isDirty).toBe(true);
  });

  it('does not mark a newer draft reviewed after confirm completes', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v0', isDirty: false });
    let resolveConfirm!: () => void;
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const confirming = useEditorStore.getState().confirmSegment();
    useEditorStore.getState().setEditingTarget('v1');
    const saving = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    resolveConfirm();
    await Promise.resolve();
    resolveSave();
    await Promise.all([confirming, saving]);
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().segments[0]?.status).toBe('draft');
  });

  it('does not surface a failed old save after a newer edit', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));
    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('v2');
    await Promise.resolve();
    rejectSave(new Error('old failure'));
    await saving;
    expect(useEditorStore.getState().error).toBeNull();
    expect(useEditorStore.getState().editingTarget).toBe('v2');
  });

  it('cannot undo propagation owned by another project', async () => {
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    useEditorStore.setState({
      lastPropagation: { projectId: 'project-p', fileId: 'file-p', sourceSegmentId: 's1', targetSegmentIds: ['s2'], translatedText: 'P', count: 1 },
      currentSegment: { ...seg('s1'), project_id: 'project-q', file_id: 'file-q' },
    });
    useProjectStore.setState({ currentProject: { id: 'project-q' } as never });

    await useEditorStore.getState().undoLastPropagation();

    expect(update).not.toHaveBeenCalled();
    expect(useEditorStore.getState().lastPropagation?.projectId).toBe('project-p');
  });

  it('does not apply history from the same segment id in another file', () => {
    const first = { ...seg('same'), file_id: 'file-a' };
    const second = { ...seg('same'), file_id: 'file-b', target: 'B' };
    useEditorStore.setState({ currentSegment: first, editingTarget: 'A', undoStack: [], redoStack: [] });
    useEditorStore.getState().pushHistory('A', 'A draft');
    useEditorStore.setState({ currentSegment: second, editingTarget: 'B' });

    useEditorStore.getState().undo();

    expect(useEditorStore.getState().editingTarget).toBe('B');
  });

  it('mutates only the active composite row when segment ids collide', async () => {
    const first = { ...seg('same'), file_id: 'file-a' };
    const second = { ...seg('same'), file_id: 'file-b' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'file-b', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: second });
    // Re-targeted (L02-10): a status change on a clean row keeps its target and goes through the status binding.
    vi.spyOn(segmentApi, 'updateStatus').mockResolvedValue(null);

    await useEditorStore.getState().setSegmentStatus('same', 'reviewed', { projectId: 'p', fileId: 'file-b' });

    expect(useEditorStore.getState().segments.find(s => s.file_id === 'file-a')?.status).toBe('draft');
    expect(useEditorStore.getState().segments.find(s => s.file_id === 'file-b')?.status).toBe('reviewed');
  });

  it('records a conflict when the committed segment moved under the draft', async () => {
    const segment = seg('s1', 'committed');
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new SegmentRevisionConflict());

    expect(await useEditorStore.getState().saveSegment()).toBe(false);

    const state = useEditorStore.getState();
    expect(state.committedConflict).toContain('Your draft is preserved');
    // The draft is the only copy of what the translator typed.
    expect(state.editingTarget).toBe('my draft');
    expect(state.isDirty).toBe(true);
  });

  it('refuses to save again while a conflict stands', async () => {
    const segment = seg('s1', 'committed');
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: 'Translation conflict: earlier' });
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    expect(await useEditorStore.getState().saveSegment()).toBe(false);

    // Writing now would overwrite whatever landed in the meantime.
    expect(updateTarget).not.toHaveBeenCalled();
    expect(useEditorStore.getState().error).toBe('Translation conflict: earlier');
  });

  it('refreshes committed segments without disturbing an open draft', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'someone else', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true });
    vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([moved]);

    await useEditorStore.getState().refreshCommittedSegments();

    const state = useEditorStore.getState();
    // The list takes the committed text; the editing buffer does not.
    expect(state.segments[0]?.target).toBe('someone else');
    expect(state.editingTarget).toBe('my draft');
    expect(state.committedConflict).toContain('Your draft is preserved');
  });

  it('leaves a clean editor to follow the committed text', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'updated elsewhere', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'committed', isDirty: false });
    vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([moved]);

    await useEditorStore.getState().refreshCommittedSegments();

    const state = useEditorStore.getState();
    expect(state.editingTarget).toBe('updated elsewhere');
    expect(state.committedConflict).toBeNull();
  });

  it('discards a conflicted draft and takes the committed text', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'someone else', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: 'Translation conflict: earlier' });
    vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([moved]);

    expect(await useEditorStore.getState().discardConflictedDraft()).toBe(true);

    const state = useEditorStore.getState();
    expect(state.editingTarget).toBe('someone else');
    expect(state.currentSegment?.revision).toBe(5);
    expect(state.isDirty).toBe(false);
    expect(state.committedConflict).toBeNull();
    expect(state.error).toBeNull();
  });

  it('does not discard a draft when there is no conflict to resolve', async () => {
    const segment = seg('s1', 'committed');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: null });
    const listByProject = vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([segment]);

    expect(await useEditorStore.getState().discardConflictedDraft()).toBe(false);

    expect(listByProject).not.toHaveBeenCalled();
    expect(useEditorStore.getState().editingTarget).toBe('my draft');
  });

  it('abandons a discard when the draft moves while the read is in flight', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'someone else', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: 'Translation conflict: earlier' });
    let resolveList!: (segments: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByProject').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const discarding = useEditorStore.getState().discardConflictedDraft();
    // The translator rescues the text while the read is still out.
    useEditorStore.getState().setEditingTarget('rescued');
    resolveList([moved]);

    expect(await discarding).toBe(false);
    expect(useEditorStore.getState().editingTarget).toBe('rescued');
  });

  it('does not reconcile into a project that is being replaced', async () => {
    const segment = seg('s1', 'committed');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [], isTransitioning: true });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment });
    const listByProject = vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([]);

    await useEditorStore.getState().refreshCommittedSegments();

    expect(listByProject).not.toHaveBeenCalled();
    expect(useEditorStore.getState().segments).toHaveLength(1);
  });

  it.each([
    ['a row without the presence flag', (row: Segment) => {
      const { target_present: _dropped, ...legacy } = row;
      return legacy as unknown as Segment;
    }],
    ['a row claiming absence with nonempty text', (row: Segment) =>
      ({ ...row, target: 'Recovered', target_present: false })],
  ])('refuses committed recovery rows that break the presence contract: %s', async (_name, corrupt) => {
    // Schema 10 always emits target_present, and an absent target is exactly
    // the empty string. A row violating either is not a current committed row
    // and must not be trusted to drive recovery.
    const rows = [corrupt(recoverySegment(RECOVERY_DONOR, 'Recovered')), recoverySegment(RECOVERY_TARGET, 'Recovered', 1)];
    installRecoverySelection(rows);

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('malformed');

    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'malformed' });
    expect(batchEditApi.resumeBatchOperation).not.toHaveBeenCalled();
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  });

  it('opens recovery only after an empty ledger and authoritative row refresh converge', async () => {
    const rows = [recoverySegment(RECOVERY_DONOR, 'Recovered'), recoverySegment(RECOVERY_TARGET, 'Recovered', 1)];
    installRecoverySelection(rows);

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

    expect(segmentApi.listByFile).toHaveBeenCalledTimes(1);
    expect(batchEditApi.discoverBatchRecovery).toHaveBeenCalledTimes(3);
    expect(useEditorStore.getState().batchRecovery).toEqual({
      phase: 'ready', projectId: RECOVERY_PROJECT,
      projectSessionToken: useProjectStore.getState().getProjectSessionToken(), notices: [], latestUndo: null,
    });
  });

  it('resumes a discovered pending operation by ID, refreshes rows, then acknowledges it', async () => {
    const request = canonicalDirectRecoveryRequest();
    const outcome = recoveryAppliedOutcome();
    const pending = { state: 'pending', operation_id: RECOVERY_OPERATION, request } as const;
    const completed = { state: 'completed', operation_id: RECOVERY_OPERATION, request, outcome } as const;
    const rows = [recoverySegment(RECOVERY_DONOR, 'Recovered'), recoverySegment(RECOVERY_TARGET, 'Recovered', 1)];
    installRecoverySelection(rows);
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [pending], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [completed], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null });
    vi.mocked(batchEditApi.resumeBatchOperation).mockResolvedValue({ operation_id: RECOVERY_OPERATION, outcome });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

    expect(batchEditApi.resumeBatchOperation).toHaveBeenCalledWith(
      { operation_id: RECOVERY_OPERATION, project_id: RECOVERY_PROJECT }, RECOVERY_BINDING);
    expect(batchEditApi.acknowledgeBatchOperation).toHaveBeenCalledWith(
      { operation_id: RECOVERY_OPERATION, project_id: RECOVERY_PROJECT }, RECOVERY_BINDING);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({
      phase: 'ready', notices: [{ operationId: RECOVERY_OPERATION, kind: 'direct', outcome,
        acknowledgedAt: '2026-09-08T00:00:00Z' }],
    });
  });

  it('publishes the core-selected latest receipt as the persistent exact undo candidate', async () => {
    const latest = recoveredLatest();
    const state: BatchRecoveryState = { unacknowledged: [], latest_propagation: latest };
    installRecoverySelection([recoverySegment(RECOVERY_DONOR, 'Recovered'), recoverySegment(RECOVERY_TARGET, 'Recovered', 1)]);
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue(state);

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

    expect(useEditorStore.getState().lastPropagation).toMatchObject({
      recovered: true,
      operationId: RECOVERY_OPERATION,
      receipt: latest.receipt,
      count: 1,
      changedTargetIdentities: [{ projectId: RECOVERY_PROJECT, fileId: RECOVERY_FILE, segmentId: RECOVERY_TARGET }],
    });
    expect(useEditorStore.getState().batchRecovery).toMatchObject({
      phase: 'ready', latestUndo: { operationId: RECOVERY_OPERATION, undoState: { state: 'ready' } },
    });
    expect(getPropagationUndoCandidate()).toMatchObject({ operationId: RECOVERY_OPERATION, kind: 'undo' });
  });

  it.each([
    ['unknown top-level key', (state: unknown) => ({ ...(state as object), extra: true })],
    ['unsafe request revision', (state: unknown) => {
      const copy = structuredClone(state) as BatchRecoveryState;
      const request = copy.unacknowledged[0] as Extract<typeof copy.unacknowledged[number], { state: 'pending' }>;
      if (request.request.kind === 'direct') request.request.request.intent.source_expected_revision = Number.MAX_SAFE_INTEGER + 1;
      return copy;
    }],
    ['foreign actor', (state: unknown) => {
      const copy = structuredClone(state) as BatchRecoveryState;
      const request = copy.unacknowledged[0] as Extract<typeof copy.unacknowledged[number], { state: 'pending' }>;
      if (request.request.kind === 'direct') request.request.request.actor_id = 'desktop:other';
      return copy;
    }],
    ['mismatched outer ID', (state: unknown) => {
      const copy = structuredClone(state) as BatchRecoveryState;
      copy.unacknowledged[0]!.operation_id = RECOVERY_UNDO;
      return copy;
    }],
    ['invalid nested note UUID', (state: unknown) => {
      const copy = structuredClone(state) as BatchRecoveryState;
      const operation = copy.unacknowledged[0] as Extract<typeof copy.unacknowledged[number], { state: 'pending' }>;
      if (operation.request.kind === 'direct') operation.request.request.changes[0]!.patch.notes = { set: [{
        id: 'not-a-uuid', content: 'recovered note', author: null, created_at: '2026-09-08T00:00:00Z', note_type: 'comment',
      }] };
      return copy;
    }],
  ])('fails closed for malformed recovery data: %s', async (_name, mutate) => {
    installRecoverySelection();
    const pending = { state: 'pending', operation_id: RECOVERY_OPERATION, request: canonicalDirectRecoveryRequest() } as const;
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue(mutate({ unacknowledged: [pending], latest_propagation: null }) as BatchRecoveryState);

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow();

    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'malformed' });
    expect(batchEditApi.resumeBatchOperation).not.toHaveBeenCalled();
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
    expect(segmentApi.listByFile).not.toHaveBeenCalled();
  });

  it('rejects a latest propagation whose donor and target repeat one globally unique segment ID', async () => {
    installRecoverySelection();
    const latest = recoveredLatest();
    latest.donors[0]!.segment_id = latest.targets[0]!.segment_id;
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue({
      unacknowledged: [], latest_propagation: latest,
    });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('malformed');

    expect(segmentApi.listByFile).not.toHaveBeenCalled();
    expect(batchEditApi.resumeBatchOperation).not.toHaveBeenCalled();
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  });

  it.each([
    ['negative revision', (row: Segment) => ({ ...row, revision: -1 })],
    ['unsafe revision', (row: Segment) => ({ ...row, revision: Number.MAX_SAFE_INTEGER + 1 })],
    ['non-string target', (row: Segment) => ({ ...row, target: 7 })],
    ['malformed segment UUID', (row: Segment) => ({ ...row, id: 'not-a-uuid' })],
    ['malformed file UUID', (row: Segment) => ({ ...row, file_id: 'not-a-uuid' })],
  ])('publishes and clears nothing when an extra committed recovery row has a %s', async (_name, mutate) => {
    const rows = [recoverySegment(RECOVERY_DONOR, 'Recovered'), recoverySegment(RECOVERY_TARGET, 'Recovered', 1)];
    installRecoverySelection(rows);
    const retained = retainedDirectRecoveryOperation();
    useEditorStore.setState({ pendingPropagationOperation: retained as never });
    // Re-targeted (L02-10): the retained request is the store's own schema-2 dispatch, listed as such.
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue(completedRetainedDiscovery());
    vi.mocked(segmentApi.listByFile).mockResolvedValue([
      ...rows,
      mutate(recoverySegment('30000000-0000-4000-8000-000000000099')),
    ] as Segment[]);

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('malformed');

    expect(useEditorStore.getState().segments).toEqual(rows);
    expect(useEditorStore.getState().pendingPropagationOperation).toBe(retained);
    expect(useEditorStore.getState().lastPropagation).toBeNull();
    expect(batchEditApi.resumeBatchOperation).not.toHaveBeenCalled();
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  });

  it('blocks an unsupported operation without advancing known records', async () => {
    installRecoverySelection();
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue({ unacknowledged: [{
      state: 'unsupported', operation_id: RECOVERY_OPERATION, kind: 'future_batch', request_schema: 2,
    }], latest_propagation: null });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow();

    expect(useEditorStore.getState().batchRecovery).toMatchObject({
      phase: 'blocked', reason: 'unsupported',
      operation: { operationId: RECOVERY_OPERATION, kind: 'future_batch', requestSchema: 2 },
    });
    expect(batchEditApi.resumeBatchOperation).not.toHaveBeenCalled();
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  });

  it('accepts actual core-emitted pending business rejections without re-adjudicating their requests', async () => {
    expect(emittedRecoveryFixtures.artifact).toBe('housecat-core-recovery-fixtures');
    for (const fixture of emittedRecoveryFixtures.cases) {
      installRecoverySelection();
      useEditorStore.setState({ batchRecovery: { phase: 'idle' }, lastPropagation: null });
      vi.mocked(batchEditApi.discoverBatchRecovery).mockReset()
        .mockResolvedValueOnce(fixture.pending_recovery)
        .mockResolvedValueOnce(fixture.completed_recovery)
        .mockResolvedValueOnce(fixture.after_ack_recovery);
      vi.mocked(batchEditApi.resumeBatchOperation).mockReset().mockResolvedValue({
        operation_id: fixture.operation_id, outcome: fixture.resumed_outcome,
      });
      vi.mocked(batchEditApi.acknowledgeBatchOperation).mockReset().mockResolvedValue(fixture.acknowledgement);

      await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

      expect(batchEditApi.resumeBatchOperation).toHaveBeenCalledWith(
        { operation_id: fixture.operation_id, project_id: RECOVERY_PROJECT }, RECOVERY_BINDING);
      expect(useEditorStore.getState().batchRecovery).toMatchObject({
        phase: 'ready', notices: [{ operationId: fixture.operation_id, outcome: fixture.resumed_outcome,
          acknowledgedAt: fixture.acknowledgement.acknowledged_at }],
      });
    }
  });

  it('accepts actual core-emitted completed business rejections without resuming them', async () => {
    for (const fixture of emittedRecoveryFixtures.cases) {
      installRecoverySelection();
      useEditorStore.setState({ batchRecovery: { phase: 'idle' }, lastPropagation: null });
      vi.mocked(batchEditApi.discoverBatchRecovery).mockReset()
        .mockResolvedValueOnce(fixture.completed_recovery)
        .mockResolvedValueOnce(fixture.completed_recovery)
        .mockResolvedValueOnce(fixture.after_ack_recovery);
      vi.mocked(batchEditApi.resumeBatchOperation).mockReset();
      vi.mocked(batchEditApi.acknowledgeBatchOperation).mockReset().mockResolvedValue(fixture.acknowledgement);

      await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

      expect(batchEditApi.resumeBatchOperation).not.toHaveBeenCalled();
      expect(batchEditApi.acknowledgeBatchOperation).toHaveBeenCalledWith(
        { operation_id: fixture.operation_id, project_id: RECOVERY_PROJECT }, RECOVERY_BINDING);
    }
  });

  it('accepts actual core lifecycle evidence for deleted legacy direct donors and non-ready targets', async () => {
    for (const fixture of emittedRecoveryFixtures.latest_propagation_lifecycle_cases) {
      installRecoverySelection();
      useEditorStore.setState({ batchRecovery: { phase: 'idle' }, lastPropagation: null });
      vi.mocked(batchEditApi.discoverBatchRecovery).mockReset().mockResolvedValue(fixture.recovery);

      await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

      const latest = fixture.recovery.latest_propagation!;
      expect(useEditorStore.getState().batchRecovery).toMatchObject({
        phase: 'ready', latestUndo: { operationId: latest.operation_id, undoState: latest.undo_state },
      });
      if (latest.undo_state.state === 'ready') {
        expect(latest.donors[0]?.file_id).toBeNull();
        expect(useEditorStore.getState().lastPropagation).toMatchObject({
          recovered: true, operationId: latest.operation_id, donorIdentities: latest.donors,
        });
      } else {
        expect(latest.targets[0]?.file_id).toBeNull();
        expect(useEditorStore.getState().lastPropagation).toBeNull();
      }
    }
  });

  it('replays an absent retained request through its governed endpoint and clears it only after row refresh', async () => {
    const donor = recoverySegment(RECOVERY_DONOR, 'Recovered');
    const target = recoverySegment(RECOVERY_TARGET);
    installRecoverySelection([donor, target]);
    const localRequest: BatchSegmentEditRequestV2 = {
      operation_id: RECOVERY_OPERATION,
      project_id: RECOVERY_PROJECT,
      intent: { kind: 'propagation', source_segment_id: RECOVERY_DONOR, source_expected_revision: 0, scope_file_id: RECOVERY_FILE },
      changes: [{ segment_id: RECOVERY_TARGET, expected_revision: 0,
        patch: { target: { set: 'Recovered' }, status: { set: 'draft' } } }],
    };
    const pending = {
      signature: 'retained', request: localRequest, sourceSnapshot: donor, targetSnapshots: [target], affectedKeys: [],
      selectionToken: 0, ownerToken: 'old-owner', projectSessionToken: 0,
      sourceIdentity: toIdentityForTest(donor), targetIdentities: [toIdentityForTest(target)],
      operationToken: 'retained-operation', uncertain: true,
    };
    useEditorStore.setState({ pendingPropagationOperation: pending as never });
    // Re-targeted (L02-10): the retained request replays through the schema-2 command with a schema-2 receipt.
    const outcome = recoveryAppliedOutcomeV2();
    vi.mocked(batchEditApi.applySegmentBatchV2).mockResolvedValue({ operation_id: RECOVERY_OPERATION, outcome });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

    expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalledWith(localRequest, RECOVERY_BINDING);
    expect(batchEditApi.resumeBatchOperation).not.toHaveBeenCalled();
    expect(segmentApi.listByFile).toHaveBeenCalledBefore(vi.mocked(batchEditApi.acknowledgeBatchOperation));
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
  });

  it('treats operation_id_reused from an absent retained replay as uncertain identity mismatch', async () => {
    const donor = recoverySegment(RECOVERY_DONOR, 'Recovered');
    const target = recoverySegment(RECOVERY_TARGET);
    installRecoverySelection([donor, target]);
    const pending = {
      signature: 'retained', request: {
        operation_id: RECOVERY_OPERATION, project_id: RECOVERY_PROJECT,
        intent: { kind: 'propagation', source_segment_id: RECOVERY_DONOR, source_expected_revision: 0, scope_file_id: RECOVERY_FILE },
        changes: [{ segment_id: RECOVERY_TARGET, expected_revision: 0,
          patch: { target: { set: 'different durable payload' }, status: { set: 'draft' } } }],
      }, sourceSnapshot: donor, targetSnapshots: [target], affectedKeys: [], selectionToken: 0,
      ownerToken: 'old-owner', projectSessionToken: 0, sourceIdentity: toIdentityForTest(donor),
      targetIdentities: [toIdentityForTest(target)], operationToken: 'retained-operation', uncertain: true,
    };
    useEditorStore.setState({ pendingPropagationOperation: pending as never });
    vi.mocked(batchEditApi.applySegmentBatchV2).mockResolvedValue({ operation_id: RECOVERY_OPERATION,
      outcome: { rejected: { code: 'operation_id_reused', message: 'operation ID belongs to another request' } } });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('does not match');

    expect(useEditorStore.getState().pendingPropagationOperation).toBe(pending);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'reconciliation' });
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
    expect(segmentApi.listByFile).not.toHaveBeenCalled();
  });

  it('clears exact retained grid and undo records only after governed replay and row refresh', async () => {
    const donor = recoverySegment(RECOVERY_DONOR, 'Recovered');
    const target = recoverySegment(RECOVERY_TARGET);
    installRecoverySelection([donor, target]);
    const rejected = { rejected: { code: 'already_terminal', message: 'stored terminal result' } } as const;
    const gridRequest: GridPropagationRequestV2 = {
      operation_id: RECOVERY_OPERATION, project_id: RECOVERY_PROJECT, scope_file_id: RECOVERY_FILE,
      groups: [{ donor_file_id: RECOVERY_FILE, donor_segment_id: RECOVERY_DONOR, donor_expected_revision: 0,
        donor_expected_source: donor.source,
        targets: [{ file_id: RECOVERY_FILE, segment_id: RECOVERY_TARGET, expected_revision: 0 }] }],
    };
    useEditorStore.setState({ pendingGridPropagationOperation: {
      signature: 'grid', operationId: RECOVERY_OPERATION, request: gridRequest,
      groups: [{ donorSnapshot: donor, donorIdentity: toIdentityForTest(donor), donorTarget: donor.target,
        targets: [{ snapshot: target, identity: toIdentityForTest(target), targetBaseline: '' }] }],
      donorIdentities: [toIdentityForTest(donor)], targetIdentities: [toIdentityForTest(target)], affectedKeys: [],
      skipped: 0, selectionToken: 0, ownerToken: 'old-owner', projectSessionToken: 0,
      scopeFileId: RECOVERY_FILE, operationToken: 'grid-retained', phase: 'uncertain',
    } as never });
    vi.mocked(batchEditApi.applyGridPropagationV2).mockResolvedValue({ operation_id: RECOVERY_OPERATION, outcome: rejected });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);
    expect(batchEditApi.applyGridPropagationV2).toHaveBeenCalledWith(gridRequest, RECOVERY_BINDING);
    expect(useEditorStore.getState().pendingGridPropagationOperation).toBeNull();

    useEditorStore.setState({ batchRecovery: { phase: 'idle' }, pendingUndoOperation: {
      request: { operation_id: RECOVERY_UNDO, project_id: RECOVERY_PROJECT, original_operation_id: RECOVERY_OPERATION },
      propagation: { recovered: true, kind: 'direct', projectId: RECOVERY_PROJECT, scopeFileId: RECOVERY_FILE,
        operationId: RECOVERY_OPERATION, donorIdentities: recoveredLatest().donors,
        targetIdentities: [toIdentityForTest(target)], changedTargetIdentities: [toIdentityForTest(target)],
        receipt: recoveredDirectReceipt(), count: 1, operationToken: 'recovered', projectSessionToken: 0 },
      affectedKeys: [], originalOperationId: RECOVERY_OPERATION, uncertain: true,
      selectionToken: 0, ownerToken: 'old-owner', projectSessionToken: 0,
    } as never });
    vi.mocked(batchEditApi.undoSegmentBatch).mockResolvedValue({ operation_id: RECOVERY_UNDO, outcome: rejected });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);
    expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledWith(
      { operation_id: RECOVERY_UNDO, project_id: RECOVERY_PROJECT, original_operation_id: RECOVERY_OPERATION }, RECOVERY_BINDING);
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
    expect(segmentApi.listByFile).toHaveBeenCalledTimes(2);
  });

  it('preserves a replacement retained operation installed while replay is awaiting its response', async () => {
    const donor = recoverySegment(RECOVERY_DONOR, 'Recovered');
    const target = recoverySegment(RECOVERY_TARGET);
    installRecoverySelection([donor, target]);
    const original = {
      signature: 'retained', request: {
        operation_id: RECOVERY_OPERATION, project_id: RECOVERY_PROJECT,
        intent: { kind: 'propagation', source_segment_id: RECOVERY_DONOR, source_expected_revision: 0, scope_file_id: RECOVERY_FILE },
        changes: [{ segment_id: RECOVERY_TARGET, expected_revision: 0,
          patch: { target: { set: 'Recovered' }, status: { set: 'draft' } } }],
      }, sourceSnapshot: donor, targetSnapshots: [target], affectedKeys: [], selectionToken: 0,
      ownerToken: 'old-owner', projectSessionToken: 0, sourceIdentity: toIdentityForTest(donor),
      targetIdentities: [toIdentityForTest(target)], operationToken: 'retained-operation', uncertain: true,
    };
    const replacement = { ...original, operationToken: 'replacement', request: {
      ...original.request, operation_id: '40000000-0000-4000-8000-000000000099',
    } };
    useEditorStore.setState({ pendingPropagationOperation: original as never });
    let resolve!: (response: { operation_id: string; outcome: { rejected: { code: string; message: string } } }) => void;
    vi.mocked(batchEditApi.applySegmentBatchV2).mockImplementationOnce(() => new Promise(done => { resolve = done; }));
    const recovering = useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatchV2).toHaveBeenCalled());
    useEditorStore.setState({ pendingPropagationOperation: replacement as never });
    resolve({ operation_id: RECOVERY_OPERATION, outcome: { rejected: { code: 'stored', message: 'stored' } } });

    await expect(recovering).rejects.toThrow('replaced');
    expect(useEditorStore.getState().pendingPropagationOperation).toBe(replacement);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'reconciliation' });
    expect(segmentApi.listByFile).not.toHaveBeenCalled();
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  });

  it('blocks when a new pending slot owner arrives after the captured operation clears during acknowledgement', async () => {
    installRecoverySelection();
    const retained = retainedDirectRecoveryOperation();
    const replacement = {
      ...retained,
      operationToken: 'replacement-after-clear',
      request: { ...retained.request, operation_id: '40000000-0000-4000-8000-000000000099' },
    };
    useEditorStore.setState({ pendingPropagationOperation: retained as never });
    // Re-targeted (L02-10): the retained request is the store's own schema-2 dispatch, listed as such.
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue(completedRetainedDiscovery());
    vi.mocked(batchEditApi.acknowledgeBatchOperation).mockImplementationOnce(async operation => {
      useEditorStore.setState({ pendingPropagationOperation: replacement as never });
      return { operation_id: operation.operation_id, acknowledged_at: '2026-09-08T00:00:00Z' };
    });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('replaced');

    expect(useEditorStore.getState().pendingPropagationOperation).toBe(replacement);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'reconciliation' });
    expect(batchEditApi.acknowledgeBatchOperation).toHaveBeenCalledTimes(1);
  });

  it('blocks when a new pending slot owner arrives after acknowledgement during final discovery', async () => {
    installRecoverySelection();
    const retained = retainedDirectRecoveryOperation();
    const replacement = {
      ...retained,
      operationToken: 'replacement-before-final',
      request: { ...retained.request, operation_id: '40000000-0000-4000-8000-000000000099' },
    };
    useEditorStore.setState({ pendingPropagationOperation: retained as never });
    // Re-targeted (L02-10): the retained request is the store's own schema-2 dispatch, listed as such.
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce(completedRetainedDiscovery())
      .mockResolvedValueOnce(completedRetainedDiscovery())
      .mockImplementationOnce(async () => {
        useEditorStore.setState({ pendingPropagationOperation: replacement as never });
        return { unacknowledged: [], latest_propagation: null };
      });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('replaced');

    expect(useEditorStore.getState().pendingPropagationOperation).toBe(replacement);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'reconciliation' });
    expect(batchEditApi.acknowledgeBatchOperation).toHaveBeenCalledTimes(1);
  });

  it('blocks when an initially empty pending slot gains an operation during row refresh', async () => {
    const rows = [recoverySegment(RECOVERY_DONOR, 'Recovered'), recoverySegment(RECOVERY_TARGET, 'Recovered', 1)];
    installRecoverySelection(rows);
    const replacement = retainedDirectRecoveryOperation();
    const request = canonicalDirectRecoveryRequest([]);
    const outcome = { rejected: { code: 'empty_batch', message: 'batch is empty' } } as const;
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue({
      unacknowledged: [{ state: 'completed', operation_id: RECOVERY_OPERATION, request, outcome }],
      latest_propagation: null,
    });
    vi.mocked(segmentApi.listByFile).mockImplementationOnce(async () => {
      useEditorStore.setState({ pendingPropagationOperation: replacement as never });
      return rows;
    });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('replaced');

    expect(useEditorStore.getState().pendingPropagationOperation).toBe(replacement);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'reconciliation' });
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  });

  it.each([
    ['wrong restoration', (receipt: BatchEditReceipt) => {
      receipt.changes[0]!.after.target = 'not the original target';
    }],
    ['wrong target', (receipt: BatchEditReceipt) => {
      receipt.changes[0]!.segment_id = '30000000-0000-4000-8000-000000000099';
      receipt.changes[0]!.before.segment_id = '30000000-0000-4000-8000-000000000099';
      receipt.changes[0]!.after.segment_id = '30000000-0000-4000-8000-000000000099';
    }],
    ['empty changed subset', (receipt: BatchEditReceipt) => {
      receipt.changes = [];
    }],
  ])('keeps a retained undo pending when resumed applied receipt has %s', async (_name, corrupt) => {
    const target = recoverySegment(RECOVERY_TARGET, 'Recovered', 1);
    installRecoverySelection([recoverySegment(RECOVERY_DONOR, 'Recovered'), target]);
    const originalReceipt = recoveredDirectReceipt();
    const propagation = { recovered: true, kind: 'direct', projectId: RECOVERY_PROJECT, scopeFileId: RECOVERY_FILE,
      operationId: RECOVERY_OPERATION, donorIdentities: recoveredLatest().donors,
      targetIdentities: [toIdentityForTest(target)], changedTargetIdentities: [toIdentityForTest(target)],
      receipt: originalReceipt, count: 1, operationToken: 'recovered', projectSessionToken: 0 } as const;
    const retained = {
      request: { operation_id: RECOVERY_UNDO, project_id: RECOVERY_PROJECT, original_operation_id: RECOVERY_OPERATION },
      propagation, affectedKeys: [], originalOperationId: RECOVERY_OPERATION, uncertain: true,
      selectionToken: 0, ownerToken: 'old-owner', projectSessionToken: 0,
    };
    useEditorStore.setState({ pendingUndoOperation: retained as never });
    const request: RecoverableBatchRequest = { kind: 'undo', request: {
      operation_id: RECOVERY_UNDO, actor_id: 'desktop:local', project_id: RECOVERY_PROJECT,
      original_operation_id: RECOVERY_OPERATION,
    } };
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValueOnce({
      unacknowledged: [{ state: 'pending', operation_id: RECOVERY_UNDO, request }], latest_propagation: null,
    });
    const undoReceipt: BatchEditReceipt = { changes: [{
      segment_id: RECOVERY_TARGET, changed: true, before: originalReceipt.changes[0]!.after,
      after: { ...originalReceipt.changes[0]!.before, revision: 2, modified_by: 'desktop:local' },
    }] };
    corrupt(undoReceipt);
    vi.mocked(batchEditApi.resumeBatchOperation).mockResolvedValue({ operation_id: RECOVERY_UNDO,
      outcome: { applied: { operation_id: RECOVERY_UNDO, value: undoReceipt } } });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('exact expected receipt');

    expect(useEditorStore.getState().pendingUndoOperation).toBe(retained);
    expect(segmentApi.listByFile).not.toHaveBeenCalled();
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalled();
  });

  it('reprocesses an operation that arrives before final discovery', async () => {
    const request = canonicalDirectRecoveryRequest([]);
    const rejected = { rejected: { code: 'empty_batch', message: 'batch is empty' } } as const;
    const completed = { state: 'completed', operation_id: RECOVERY_OPERATION, request, outcome: rejected } as const;
    installRecoverySelection();
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [completed], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [completed], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

    expect(batchEditApi.acknowledgeBatchOperation).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({
      phase: 'ready', notices: [{ operationId: RECOVERY_OPERATION, outcome: rejected }],
    });
  });

  it('blocks after three convergence passes and leaves the newest arrival unacknowledged', async () => {
    installRecoverySelection();
    const completed = (operationId: string) => {
      const request = structuredClone(canonicalDirectRecoveryRequest([]));
      request.request.operation_id = operationId;
      return { state: 'completed', operation_id: operationId, request,
        outcome: { rejected: { code: 'empty_batch', message: 'batch is empty' } } } as const;
    };
    const first = completed('40000000-0000-4000-8000-000000000011');
    const second = completed('40000000-0000-4000-8000-000000000012');
    const third = completed('40000000-0000-4000-8000-000000000013');
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [first], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [first], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [second], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [second], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [third], latest_propagation: null });

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('three passes');

    expect(batchEditApi.acknowledgeBatchOperation).toHaveBeenCalledTimes(2);
    expect(batchEditApi.acknowledgeBatchOperation).not.toHaveBeenCalledWith(
      { operation_id: third.operation_id, project_id: RECOVERY_PROJECT }, expect.anything());
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'reconciliation' });
  });

  it.each([
    ['applied', canonicalDirectRecoveryRequest(), recoveryAppliedOutcome() as BatchEditOutcome],
    ['conflict', canonicalDirectRecoveryRequest(), { conflict: { entity_ids: [RECOVERY_TARGET] } } as BatchEditOutcome],
    ['rejected', canonicalDirectRecoveryRequest([]), {
      rejected: { code: 'empty_batch', message: 'batch is empty' },
    } as BatchEditOutcome],
  ] as const)('retains a reconciled %s notice when acknowledgement commits but its response is lost', async (
    _name, request, outcome,
  ) => {
    installRecoverySelection();
    const completed = { state: 'completed', operation_id: RECOVERY_OPERATION, request, outcome } as const;
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [completed], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [completed], latest_propagation: null });
    vi.mocked(batchEditApi.acknowledgeBatchOperation).mockRejectedValueOnce(new Error('ack response lost'));

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('ack response lost');
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'blocked', reason: 'unavailable' });

    vi.mocked(batchEditApi.discoverBatchRecovery).mockReset().mockResolvedValue({
      unacknowledged: [], latest_propagation: null,
    });
    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({
      phase: 'ready', notices: [{ operationId: RECOVERY_OPERATION, kind: 'direct', outcome, acknowledgedAt: null }],
    });
  });

  it('does not carry a retained recovery notice into a reopened project session', async () => {
    const request = canonicalDirectRecoveryRequest([]);
    const outcome = { rejected: { code: 'empty_batch', message: 'batch is empty' } } as const;
    const completed = { state: 'completed', operation_id: RECOVERY_OPERATION, request, outcome } as const;
    installRecoverySelection();
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [completed], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [completed], latest_propagation: null });
    vi.mocked(batchEditApi.acknowledgeBatchOperation).mockRejectedValueOnce(new Error('ack response lost'));
    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('ack response lost');

    useProjectStore.getState().closeProject();
    installRecoverySelection();
    vi.mocked(batchEditApi.discoverBatchRecovery).mockReset().mockResolvedValue({
      unacknowledged: [], latest_propagation: null,
    });
    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'ready', notices: [] });
  });

  it('rejects Ready latest propagation when a target composite identity is missing its file', async () => {
    installRecoverySelection();
    const state = structuredClone(emittedRecoveryFixtures.latest_propagation_lifecycle_cases
      .find(fixture => fixture.id === 'scoped_direct_deleted_donor_ready')!.recovery);
    state.latest_propagation!.targets[0]!.file_id = null;
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue(state);

    await expect(useEditorStore.getState().recoverBatchOperations(
      RECOVERY_PROJECT, RECOVERY_BINDING, () => true)).rejects.toThrow('malformed');
    expect(useEditorStore.getState().lastPropagation).toBeNull();
    expect(segmentApi.listByFile).not.toHaveBeenCalled();
  });

  it('refreshes rows again when latest propagation changes after the first refresh', async () => {
    const first = recoveredLatest();
    const second = { ...recoveredLatest(), operation_id: RECOVERY_UNDO };
    installRecoverySelection();
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: first })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: second })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: second })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: second });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);

    expect(segmentApi.listByFile).toHaveBeenCalledTimes(2);
    expect(useEditorStore.getState().lastPropagation?.operationId).toBe(RECOVERY_UNDO);
  });

  it('does not publish a late discovery into a replaced project session', async () => {
    installRecoverySelection();
    let resolve!: (state: BatchRecoveryState) => void;
    vi.mocked(batchEditApi.discoverBatchRecovery).mockImplementationOnce(() => new Promise(done => { resolve = done; }));
    const recovering = useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, RECOVERY_BINDING, () => true);
    const rejected = expect(recovering).rejects.toThrow('context changed');
    await vi.waitFor(() => expect(batchEditApi.discoverBatchRecovery).toHaveBeenCalled());
    useEditorStore.getState().clearSelectionOwnership();
    useProjectStore.setState({ currentProject: { id: '10000000-0000-4000-8000-000000000099' } as never, currentFile: null });
    resolve({ unacknowledged: [], latest_propagation: null });

    await rejected;
    expect(useEditorStore.getState().batchRecovery).toEqual({ phase: 'idle' });
    expect(segmentApi.listByFile).not.toHaveBeenCalled();
  });

  it('keeps handoff closed while recovery is active or blocked', async () => {
    useEditorStore.setState({ batchRecovery: { phase: 'recovering', projectId: RECOVERY_PROJECT, projectSessionToken: 1 } });
    await expect(settleEditorWrites()).resolves.toBe(false);
    useEditorStore.setState({ batchRecovery: { phase: 'blocked', projectId: RECOVERY_PROJECT,
      projectSessionToken: 1, reason: 'unavailable', message: 'offline' } });
    await expect(settleEditorWrites()).resolves.toBe(false);
  });

  it('allows close settlement over durable recovery blockers without weakening handoff settlement', async () => {
    useEditorStore.setState({ batchRecovery: {
      phase: 'blocked', projectId: RECOVERY_PROJECT, projectSessionToken: 1,
      reason: 'unsupported', message: 'A compatible version is required.',
      operation: { operationId: RECOVERY_OPERATION, kind: 'future_batch', requestSchema: 2 },
    } });

    await expect(settleEditorWrites()).resolves.toBe(false);
    await expect(settleEditorCloseWrites()).resolves.toBe(true);

    useEditorStore.setState({ batchRecovery: {
      phase: 'recovering', projectId: RECOVERY_PROJECT, projectSessionToken: 1,
    } });
    await expect(settleEditorWrites()).resolves.toBe(false);
    await expect(settleEditorCloseWrites()).resolves.toBe(true);
  });

  it.each([
    ['direct', { pendingPropagationOperation: { uncertain: true } }],
    ['grid', { pendingGridPropagationOperation: { phase: 'uncertain' } }],
    ['undo', { pendingUndoOperation: { uncertain: true } }],
  ])('refuses close settlement when a local uncertain %s request would be lost', async (_name, pending) => {
    useEditorStore.setState({
      batchRecovery: {
        phase: 'blocked', projectId: RECOVERY_PROJECT, projectSessionToken: 1,
        reason: 'reconciliation', message: 'The result could not be reconciled.',
      },
      ...pending,
    } as never);

    await expect(settleEditorCloseWrites()).resolves.toBe(false);
  });

  it('refuses close settlement when a committed conflict would be discarded', async () => {
    useEditorStore.setState({
      batchRecovery: {
        phase: 'blocked', projectId: RECOVERY_PROJECT, projectSessionToken: 1,
        reason: 'malformed', message: 'Stored recovery data is malformed.',
      },
      committedConflict: 'The committed segment changed under this draft.',
    });

    await expect(settleEditorCloseWrites()).resolves.toBe(false);
  });

  it('waits for an accepted write and refuses close when that write reports an error', async () => {
    const segment = seg('s1');
    useProjectStore.setState({
      currentProject: { id: 'p' } as never,
      currentFile: { id: 'f', project_id: 'p' } as never,
    });
    useEditorStore.setState({
      segments: [segment], filteredSegments: [segment], currentSegment: segment,
      editingTarget: 'unsaved', isDirty: true, error: null,
    });
    let failWrite!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementationOnce(() => new Promise((_, reject) => { failWrite = reject; }));

    const saving = useEditorStore.getState().saveSegment();
    const closing = settleEditorCloseWrites();
    await vi.waitFor(() => expect(segmentApi.updateTarget).toHaveBeenCalledOnce());
    failWrite(new Error('disk unavailable'));

    await expect(saving).resolves.toBe(false);
    await expect(closing).resolves.toBe(false);
  });
});
