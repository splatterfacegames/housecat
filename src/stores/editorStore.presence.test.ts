import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { segmentApi } from '../lib/api';
import { batchEditApi } from '../lib/batchEditApi';
import { registerEditorAuthority } from '../lib/editorAuthority';
import { createStoreNativeWorkspaceDomain } from '../lib/nativeWorkspace';
import type { Segment } from '../types';
import type { BatchEditOutcome, BatchRecoveryState, RecoverableBatchOperation, RecoverableBatchRequest } from '../types/batchOperation';
import type { BatchEditOutcomeV2, RecoverableBatchOperationV2, RecoverableBatchRequestV2, RecoveredPropagationV2, SegmentChangeReceiptV2, SegmentSnapshotV2, UndoSegmentBatchRequestV2 } from '../types/operation';
import { registerEditorNativeBindingProvider, useEditorStore, type RecoveredPropagationResult } from './editorStore';
import { useProjectStore } from './projectStore';
import { useSettingsStore } from './settingsStore';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

type Presence = 'present' | 'absent';

/** Rows state their presence explicitly; nothing here derives it from text. */
const row = (id: string, target: string, presence: Presence, revision = 0, overrides: Partial<Segment> = {}): Segment => ({
  id, file_id: 'f', project_id: 'p', segment_number: Number(id.replace(/\D/g, '')) || 0, source: `Source ${id}`, target,
  target_present: presence === 'present', status: 'draft', locked: false, staged: false, match_info: null,
  metadata: { original_id: null, context_group: null, resname: null, max_length: null, size_unit: null, state_qualifier: null, properties: {} },
  notes: [], created_at: '', modified_at: '', modified_by: null, revision,
  speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null, ...overrides,
});

const snapshotV2 = (segment: Segment, revision = segment.revision): SegmentSnapshotV2 => ({
  segment_id: segment.id, revision, target: segment.target, target_present: segment.target_present, status: segment.status,
  locked: segment.locked, staged: segment.staged, notes: segment.notes, match_info: segment.match_info,
  voice: { speaker_raw: segment.speaker_raw, speaker_id: segment.speaker_id, speaker_source: segment.speaker_source, phase_id: segment.phase_id, phase_source: segment.phase_source },
  modified_by: segment.modified_by,
});

const desktop = () => { (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}; };

/** The desktop V2 edit command answers with the snapshot the request asked for. */
function answerEditV2(revisionAfter = 1) {
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    if (command !== 'apply_segment_edit_v2') return Promise.resolve();
    const request = (args as { request: { operation_id: string; segment_id: string; patch: { target: 'keep' | 'unset' | { set: string }; status: { set: Segment['status'] } } } }).request;
    const current = useEditorStore.getState().segments.find(segment => segment.id === request.segment_id)!;
    const target = request.patch.target === 'unset' ? '' : request.patch.target === 'keep' ? current.target : request.patch.target.set;
    const target_present = request.patch.target === 'unset' ? false : request.patch.target === 'keep' ? current.target_present : true;
    const segment = snapshotV2({ ...current, target, target_present, status: request.patch.status.set }, revisionAfter);
    return Promise.resolve({ operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: { changed: true, segment } } } });
  });
}

function editRequests() {
  return invoke.mock.calls.filter(([command]) => command === 'apply_segment_edit_v2').map(([, args]) => (args as { request: unknown }).request);
}

function install(rows: Segment[], current = rows[0] ?? null, file: { id: string; project_id: string } | null = { id: 'f', project_id: 'p' }) {
  useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: file as never, files: [], isTransitioning: false });
  useEditorStore.setState({
    segments: rows, filteredSegments: rows, currentSegment: current, currentSegmentIndex: current ? rows.indexOf(current) : -1,
    editingTarget: current?.target ?? '', editingTargetPresent: current?.target_present ?? false, isDirty: false, committedConflict: null, error: null,
  });
}

const RECOVERY_PROJECT = '10000000-0000-4000-8000-000000000001';
const RECOVERY_FILE = '20000000-0000-4000-8000-000000000001';
const DONOR = '30000000-0000-4000-8000-000000000001';
const TARGET = '30000000-0000-4000-8000-000000000002';
const OPERATION_V1 = '40000000-0000-4000-8000-000000000001';
const OPERATION_V2 = '40000000-0000-4000-8000-000000000002';
const UNDO_V2 = '40000000-0000-4000-8000-000000000003';
const BINDING = { app_id: 'housecat', project_id: RECOVERY_PROJECT, session_id: 'recovery-session', window_id: 'main', generation: 7 } as const;

const recoveryRow = (id: string, target: string, presence: Presence, revision = 0): Segment =>
  row('s1', target, presence, revision, { id, file_id: RECOVERY_FILE, project_id: RECOVERY_PROJECT, source: 'Shared source' });

const directV1 = (): RecoverableBatchRequest => ({
  kind: 'direct',
  request: {
    operation_id: OPERATION_V1, actor_id: 'desktop:local', project_id: RECOVERY_PROJECT,
    intent: { kind: 'propagation', source_segment_id: DONOR, source_expected_revision: 0, scope_file_id: RECOVERY_FILE },
    changes: [{ segment_id: TARGET, expected_revision: 0, patch: { target: { set: 'Recovered' }, status: { set: 'draft' }, notes: 'keep', locked: 'keep', match_info: 'keep', voice: 'keep' } }],
  },
});

const directV1Outcome = (): BatchEditOutcome => {
  const before = snapshotV2(recoveryRow(TARGET, '', 'absent'), 0);
  const { target_present: _b, ...legacyBefore } = before;
  const legacyAfter = { ...legacyBefore, target: 'Recovered', status: 'draft' as const, revision: 1, modified_by: 'desktop:local' };
  return { applied: { operation_id: OPERATION_V1, value: { changes: [{ segment_id: TARGET, changed: true, before: legacyBefore, after: legacyAfter }] } } };
};

const undoV2 = (): RecoverableBatchRequestV2 => ({
  kind: 'undo',
  request: { operation_id: UNDO_V2, actor_id: 'desktop:local', project_id: RECOVERY_PROJECT, original_operation_id: OPERATION_V2 },
});

const receiptV2 = (): { changes: SegmentChangeReceiptV2[] } => {
  const before = snapshotV2(recoveryRow(TARGET, '', 'absent'), 0);
  return { changes: [{ segment_id: TARGET, changed: true, before, after: { ...before, target: 'Recovered', target_present: true, revision: 1, modified_by: 'desktop:local' } }] };
};

const undoV2Outcome = (): BatchEditOutcomeV2 => {
  const change = receiptV2().changes[0]!;
  return { applied: { operation_id: UNDO_V2, value: { changes: [{ segment_id: TARGET, changed: true, before: change.after, after: { ...change.before, revision: 2, modified_by: 'desktop:local' } }] } } };
};

const latestV2 = (): RecoveredPropagationV2 => ({
  operation_id: OPERATION_V2, kind: 'direct', project_id: RECOVERY_PROJECT, scope_file_id: RECOVERY_FILE,
  donors: [{ project_id: RECOVERY_PROJECT, file_id: RECOVERY_FILE, segment_id: DONOR }],
  targets: [{ project_id: RECOVERY_PROJECT, file_id: RECOVERY_FILE, segment_id: TARGET }],
  receipt: receiptV2(), undo_state: { state: 'ready' },
});

function installRecovery(rows = [recoveryRow(DONOR, 'Recovered', 'present'), recoveryRow(TARGET, 'Recovered', 'present', 1)]) {
  useProjectStore.setState({ currentProject: { id: RECOVERY_PROJECT } as never, currentFile: { id: RECOVERY_FILE, project_id: RECOVERY_PROJECT } as never, files: [], isTransitioning: false });
  const current = rows[0] ?? null;
  useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: current, currentSegmentIndex: current ? 0 : -1,
    editingTarget: current?.target ?? '', editingTargetPresent: current?.target_present ?? false, isDirty: false, committedConflict: null });
  vi.spyOn(segmentApi, 'listByFile').mockResolvedValue(rows);
}

describe('editor store target presence', () => {
  let releaseAuthority: () => void;
  let releaseNativeBinding: () => void;
  beforeEach(() => {
    releaseAuthority = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
    releaseNativeBinding = registerEditorNativeBindingProvider(() => ({ app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: 1 }));
    useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, currentSegmentIndex: 0, editingTarget: '', editingTargetPresent: false, isDirty: false, error: null, committedConflict: null, segmentContext: null, segmentContextRequest: null, selectionGeneration: 0, selectionToken: 'selection-0', selectionOwnerToken: 'selection-0', navigationHistory: [], navigationHistoryIndex: -1, undoStack: [], redoStack: [],
      pendingPropagationOperation: null, pendingGridPropagationOperation: null, pendingUndoOperation: null, lastPropagation: null, batchRecovery: { phase: 'idle' } });
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [], isTransitioning: false });
    useSettingsStore.setState({ settings: { ...useSettingsStore.getState().settings, go_to_next_untranslated_after_confirm: false } });
    vi.restoreAllMocks();
    vi.spyOn(batchEditApi, 'discoverBatchRecovery').mockResolvedValue({ unacknowledged: [], latest_propagation: null });
    vi.spyOn(batchEditApi, 'resumeBatchOperation').mockRejectedValue(new Error('unexpected V1 resume'));
    vi.spyOn(batchEditApi, 'resumeBatchOperationV2').mockRejectedValue(new Error('unexpected V2 resume'));
    vi.spyOn(batchEditApi, 'acknowledgeBatchOperation').mockImplementation(async request => ({ operation_id: request.operation_id, acknowledged_at: '2026-09-09T00:00:00Z' }));
    invoke.mockReset();
    invoke.mockResolvedValue(undefined);
  });

  // Mutation bookkeeping is module state cleaned up in a deferred callback when
  // each settled mutation's tail resolves. Flush those callbacks between tests,
  // or a revision acknowledged for a segment id in one test refuses the next
  // test's plan for the same id.
  afterEach(async () => {
    await new Promise(resolve => setTimeout(resolve, 0));
  });

  afterEach(() => {
    releaseNativeBinding(); releaseAuthority();
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it('typing then deleting leaves the draft present and empty and saves Set("")', async () => {
    desktop(); answerEditV2();
    install([row('s1', '', 'absent')]);
    useEditorStore.getState().setEditingTarget('draft');
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'draft', editingTargetPresent: true, isDirty: true });
    useEditorStore.getState().setEditingTarget('');
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: true });

    await expect(useEditorStore.getState().saveSegment()).resolves.toBe(true);

    expect(editRequests()).toEqual([{ operation_id: expect.any(String), segment_id: 's1', expected_revision: 0, patch: { target: { set: '' }, status: { set: 'draft' } } }]);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: false,
      currentSegment: { target: '', target_present: true, revision: 1 }, segments: [{ target: '', target_present: true, revision: 1 }] });
  });

  it('"Clear to untranslated" makes the draft absent and saves Unset', async () => {
    desktop(); answerEditV2();
    install([row('s1', 'kept', 'present')]);
    useEditorStore.getState().clearTargetToUntranslated();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: false, isDirty: true });

    await expect(useEditorStore.getState().saveSegment()).resolves.toBe(true);

    expect(editRequests()).toEqual([{ operation_id: expect.any(String), segment_id: 's1', expected_revision: 0, patch: { target: 'unset', status: { set: 'draft' } } }]);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: false, isDirty: false,
      currentSegment: { target: '', target_present: false, revision: 1 } });
  });

  it('"Mark as intentionally empty" is dirty against an absent row and clean against a present-empty row', () => {
    install([row('s1', '', 'absent')]);
    useEditorStore.getState().markTargetIntentionallyEmpty();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: true });
    install([row('s1', '', 'present')]);
    useEditorStore.getState().markTargetIntentionallyEmpty();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: false });
    useEditorStore.getState().clearTargetToUntranslated();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: false, isDirty: true });
  });

  it('every text-producing action makes the draft present', () => {
    install([row('s1', '', 'absent')]);
    useEditorStore.getState().copySourceToTarget();
    expect(useEditorStore.getState().editingTargetPresent).toBe(true);
    install([row('s1', '', 'absent')]);
    useEditorStore.getState().insertMatch('match');
    expect(useEditorStore.getState().editingTargetPresent).toBe(true);
  });

  it('reload after Set("") shows a present-empty, clean editor', async () => {
    const committed = row('s1', '', 'present', 1);
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([committed]);
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: committed });

    await useEditorStore.getState().loadSegments('f');

    expect(useEditorStore.getState()).toMatchObject({ currentSegment: { target: '', target_present: true, revision: 1 },
      editingTarget: '', editingTargetPresent: true, isDirty: false });
  });

  it('selection and navigation carry the row presence into the draft', async () => {
    const rows = [row('s1', 'one', 'present'), row('s2', '', 'present'), row('s3', '', 'absent')];
    install(rows);
    vi.spyOn(segmentApi, 'getWithContext').mockImplementation(async id => ({ current: rows.find(r => r.id === id)! }));
    await useEditorStore.getState().selectSegment(1);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: false });
    await useEditorStore.getState().selectSegment(2);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: false, isDirty: false });
    await useEditorStore.getState().historyBack();
    expect(useEditorStore.getState()).toMatchObject({ currentSegment: { id: 's2' }, editingTargetPresent: true });
    useEditorStore.getState().setFilterStatus('all');
    expect(useEditorStore.getState()).toMatchObject({ currentSegment: { id: 's2' }, editingTargetPresent: true });
  });

  it('native hydration carries the row presence into the draft', async () => {
    const rows = [row('s1', '', 'present', 2)];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never,
      files: [{ id: 'f', project_id: 'p' }] as never, isTransitioning: false, isLoading: false,
      refreshFiles: async () => {}, selectFile: () => {} } as never);
    vi.spyOn(segmentApi, 'listByFile').mockResolvedValue(rows);
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: rows[0]! });
    useEditorStore.setState({ currentSegment: null, isDirty: false, isLoading: false });

    await createStoreNativeWorkspaceDomain().hydrateSelection('p', { fileId: 'f', segmentId: 's1' }, () => true);

    expect(useEditorStore.getState()).toMatchObject({ currentSegment: { id: 's1', target_present: true },
      editingTarget: '', editingTargetPresent: true, isDirty: false });
  });

  it('records a conflict when the committed row moves to present-empty under a draft, and discard restores the pair', async () => {
    const baseline = row('s1', 'x', 'present', 1);
    install([baseline]);
    useEditorStore.getState().setEditingTarget('y');
    vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('s1', '', 'present', 1)]);

    await useEditorStore.getState().refreshCommittedSegments();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'y', editingTargetPresent: true, isDirty: true });
    expect(useEditorStore.getState().committedConflict).toContain('Your draft is preserved');

    await expect(useEditorStore.getState().discardConflictedDraft()).resolves.toBe(true);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: false, committedConflict: null,
      currentSegment: { target: '', target_present: true, revision: 1 } });
  });

  it('a committed presence change with identical text and revision is still a conflict', async () => {
    install([row('s1', '', 'absent', 1)]);
    useEditorStore.getState().setEditingTarget('y');
    vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([row('s1', '', 'present', 1)]);
    await useEditorStore.getState().refreshCommittedSegments();
    expect(useEditorStore.getState().committedConflict).toContain('Your draft is preserved');
  });

  it('durable project reconciliation preserves a draft that differs only in presence', async () => {
    install([row('s1', '', 'absent', 1)], undefined, null);
    useEditorStore.getState().markTargetIntentionallyEmpty();
    vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([row('s1', '', 'absent', 2)]);
    await expect(useEditorStore.getState().reconcileProjectSegments('p')).resolves.toBe(true);
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: true, currentSegment: { revision: 2, target_present: false } });
  });

  it('undo and redo restore the complete target state', () => {
    install([row('s1', 'text', 'present')]);
    useEditorStore.getState().clearTargetToUntranslated();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: false, isDirty: true });
    useEditorStore.getState().undo();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'text', editingTargetPresent: true, isDirty: false });
    useEditorStore.getState().redo();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: false, isDirty: true });
    useEditorStore.getState().markTargetIntentionallyEmpty();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: true });
    useEditorStore.getState().undo();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: false, isDirty: true });
  });

  it('a frozen native owner may flush an existing present-empty draft over V2 but accepts no new edit', async () => {
    desktop(); answerEditV2();
    install([row('s1', 'saved', 'present')]);
    useEditorStore.getState().markTargetIntentionallyEmpty();
    const release = registerEditorAuthority({ canEdit: () => false, canSave: () => true });
    try {
      useEditorStore.getState().setEditingTarget('late keystroke');
      useEditorStore.getState().clearTargetToUntranslated();
      expect(useEditorStore.getState()).toMatchObject({ editingTarget: '', editingTargetPresent: true, isDirty: true });
      await expect(useEditorStore.getState().saveSegment()).resolves.toBe(true);
      expect(editRequests()).toEqual([{ operation_id: expect.any(String), segment_id: 's1', expected_revision: 0, patch: { target: { set: '' }, status: { set: 'draft' } } }]);
      useEditorStore.getState().markTargetIntentionallyEmpty();
      expect(useEditorStore.getState().isDirty).toBe(false);
    } finally { release(); }
    const frozen = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      useEditorStore.getState().clearTargetToUntranslated();
      expect(useEditorStore.getState()).toMatchObject({ editingTargetPresent: true, isDirty: false });
      await expect(useEditorStore.getState().saveSegment()).resolves.toBe(false);
    } finally { frozen(); }
  });

  it('excludes a present-empty recipient from the propagation target list', () => {
    const donor = row('s1', 'Shared', 'present', 0, { source: 'Same source' });
    const absent = row('s2', '', 'absent', 0, { source: 'Same source' });
    const protectedEmpty = row('s3', '', 'present', 0, { source: 'Same source' });
    const translated = row('s4', 'Other', 'present', 0, { source: 'Same source' });
    install([donor, absent, protectedEmpty, translated]);
    const targets = useEditorStore.getState().getIdenticalSegments('s1', { projectId: 'p', fileId: 'f' }).map(segment => segment.id);
    expect(targets).toEqual(['s2', 's4']);
  });

  it('skips present-empty recipients in grid propagation and reports kept separately from failed', async () => {
    // Ids unique to this test: mutation bookkeeping is module state keyed by
    // segment identity, and a settled mutation from an earlier test can still
    // hold a revision for a reused id. Production ids are UUIDs.
    const donor = row('g1', 'Shared', 'present', 0, { source: 'Same source' });
    const absent = row('g2', '', 'absent', 0, { source: 'Same source' });
    const protectedEmpty = row('g3', '', 'present', 0, { source: 'Same source' });
    install([donor, absent, protectedEmpty]);
    // Re-targeted to the schema-2 binding by the V2-only cutover: the store no
    // longer dispatches grid propagation through schema 1. The scenario is
    // unchanged — a present-empty recipient is never offered as a target.
    const grid = vi.spyOn(batchEditApi, 'applyGridPropagationV2').mockImplementation(async request => {
      const before = snapshotV2(absent, 0);
      const changes: SegmentChangeReceiptV2[] = [{ segment_id: 'g2', changed: true, before,
        after: { ...before, target: 'Shared', target_present: true, status: 'draft', revision: 1, modified_by: 'desktop:local' } }];
      return { operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: { changes } } } };
    });

    const result = await useEditorStore.getState().batchPropagate();

    expect(grid.mock.calls[0]![0].groups.flatMap(group => group.targets.map(target => target.segment_id))).toEqual(['g2']);
    expect(result).toMatchObject({ outcome: { kind: 'applied' }, propagated: 1, kept: 0, skipped: 1, failed: 0, requestSchema: 2 });
    expect(useEditorStore.getState().segments.find(segment => segment.id === 'g2')).toMatchObject({ target: 'Shared', target_present: true, revision: 1 });
    expect(useEditorStore.getState().segments.find(segment => segment.id === 'g3')).toMatchObject({ target: '', target_present: true });
  });

  it('clear-all unsets a present-empty row', async () => {
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    install([row('s1', '', 'present'), row('s2', '', 'absent')]);
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    const result = await useEditorStore.getState().clearAllTargets();
    expect(result).toMatchObject({ cleared: 1, failed: 0 });
    expect(update.mock.calls.map(call => [call[0], call[1]])).toEqual([['s1', '']]);
    expect(useEditorStore.getState()).toMatchObject({ editingTargetPresent: false, isDirty: false,
      segments: [{ id: 's1', target: '', target_present: false }, { id: 's2', target_present: false }] });
  });

  it('replays a mixed V1 and V2 pending set after a restart, each under its own schema', async () => {
    installRecovery();
    const pendingV1: RecoverableBatchOperation = { state: 'pending', operation_id: OPERATION_V1, request: directV1() };
    const pendingV2: RecoverableBatchOperationV2 = { state: 'pending', operation_id: UNDO_V2, request: undoV2() };
    const completedV1: RecoverableBatchOperation = { state: 'completed', operation_id: OPERATION_V1, request: directV1(), outcome: directV1Outcome() };
    const completedV2: RecoverableBatchOperationV2 = { state: 'completed', operation_id: UNDO_V2, request: undoV2(), outcome: undoV2Outcome() };
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [pendingV1], latest_propagation: null, unacknowledged_v2: [pendingV2] } as BatchRecoveryState)
      .mockResolvedValueOnce({ unacknowledged: [completedV1], latest_propagation: null, unacknowledged_v2: [completedV2] } as BatchRecoveryState)
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null });
    vi.mocked(batchEditApi.resumeBatchOperation).mockResolvedValue({ operation_id: OPERATION_V1, outcome: directV1Outcome() });
    vi.mocked(batchEditApi.resumeBatchOperationV2).mockResolvedValue({ operation_id: UNDO_V2, schema: 'v2', outcome: undoV2Outcome() });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, BINDING, () => true);

    expect(batchEditApi.resumeBatchOperation).toHaveBeenCalledWith({ operation_id: OPERATION_V1, project_id: RECOVERY_PROJECT }, BINDING);
    expect(batchEditApi.resumeBatchOperationV2).toHaveBeenCalledWith({ operation_id: UNDO_V2, project_id: RECOVERY_PROJECT }, BINDING);
    expect(vi.mocked(batchEditApi.acknowledgeBatchOperation).mock.calls.map(call => call[0].operation_id)).toEqual([OPERATION_V1, UNDO_V2]);
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'ready', notices: [
      { operationId: OPERATION_V1, kind: 'direct', outcome: directV1Outcome(), acknowledgedAt: '2026-09-09T00:00:00Z' },
      { operationId: UNDO_V2, kind: 'undo', outcome: undoV2Outcome(), acknowledgedAt: '2026-09-09T00:00:00Z' },
    ] });
  });

  it('replays a retained uncertain V2 undo with its exact bytes through the V2 command', async () => {
    installRecovery([recoveryRow(DONOR, 'Recovered', 'present'), recoveryRow(TARGET, '', 'absent', 2)]);
    const { actor_id: _actor, ...request } = undoV2().request;
    const propagation: RecoveredPropagationResult = { recovered: true, kind: 'direct', projectId: RECOVERY_PROJECT, scopeFileId: RECOVERY_FILE, operationId: OPERATION_V2,
      donorIdentities: latestV2().donors, targetIdentities: [{ projectId: RECOVERY_PROJECT, fileId: RECOVERY_FILE, segmentId: TARGET }],
      changedTargetIdentities: [{ projectId: RECOVERY_PROJECT, fileId: RECOVERY_FILE, segmentId: TARGET }], receipt: receiptV2(), count: 1,
      operationToken: 'recovery-0', projectSessionToken: 0, requestSchema: 2 };
    useEditorStore.setState({ pendingUndoOperation: { request: request as UndoSegmentBatchRequestV2, requestSchema: 2, propagation, affectedKeys: [],
      originalOperationId: OPERATION_V2, uncertain: true, selectionToken: 0, ownerToken: 'old', projectSessionToken: 0 } });
    const undo = vi.spyOn(batchEditApi, 'undoSegmentBatchV2').mockResolvedValue({ operation_id: UNDO_V2, outcome: undoV2Outcome() });
    const undoV1 = vi.spyOn(batchEditApi, 'undoSegmentBatch').mockRejectedValue(new Error('V1 undo must not be used'));
    vi.mocked(batchEditApi.discoverBatchRecovery)
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null })
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null, unacknowledged_v2: [{ state: 'completed', operation_id: UNDO_V2, request: undoV2(), outcome: undoV2Outcome() }] } as BatchRecoveryState)
      .mockResolvedValueOnce({ unacknowledged: [], latest_propagation: null });

    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, BINDING, () => true);

    expect(undoV1).not.toHaveBeenCalled();
    expect(undo).toHaveBeenCalledWith(request, BINDING);
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
    expect(useEditorStore.getState().batchRecovery).toMatchObject({ phase: 'ready', notices: [{ operationId: UNDO_V2, kind: 'undo' }] });
  });

  it('undoes a recovered V2 propagation through the V2 command and merges presence from the receipt', async () => {
    // The committed target row is exactly the receipt's `after`: the undo
    // publishes only over a row that matches what it reverses.
    installRecovery([recoveryRow(DONOR, 'Recovered', 'present'), { ...recoveryRow(TARGET, 'Recovered', 'present', 1), modified_by: 'desktop:local' }]);
    releaseNativeBinding();
    releaseNativeBinding = registerEditorNativeBindingProvider(() => ({ ...BINDING }));
    vi.mocked(batchEditApi.discoverBatchRecovery).mockResolvedValue({ unacknowledged: [], latest_propagation: null, latest_propagation_v2: latestV2() } as BatchRecoveryState);
    await useEditorStore.getState().recoverBatchOperations(RECOVERY_PROJECT, BINDING, () => true);
    expect(useEditorStore.getState().lastPropagation).toMatchObject({ recovered: true, operationId: OPERATION_V2, requestSchema: 2, count: 1 });
    const undoValue = undoV2Outcome();
    if (!('applied' in undoValue)) throw new Error('fixture must be applied');
    const undo = vi.spyOn(batchEditApi, 'undoSegmentBatchV2').mockImplementation(async request => ({ operation_id: request.operation_id,
      outcome: { applied: { operation_id: request.operation_id, value: undoValue.applied.value } } }));
    const undoV1 = vi.spyOn(batchEditApi, 'undoSegmentBatch').mockRejectedValue(new Error('V1 undo must not be used'));

    const response = await useEditorStore.getState().undoLastPropagation();

    expect(undoV1).not.toHaveBeenCalled();
    expect(undo).toHaveBeenCalledWith({ operation_id: expect.any(String), project_id: RECOVERY_PROJECT, original_operation_id: OPERATION_V2 }, BINDING);
    expect(response && 'applied' in response.outcome).toBe(true);
    expect(useEditorStore.getState().segments.find(segment => segment.id === TARGET)).toMatchObject({ target: '', target_present: false, revision: 2 });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });
});
