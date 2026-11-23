/**
 * B6a invariants: the editor store has no legacy (schema-1) writer reachable
 * from a user action, and presence is never derived from text anywhere but
 * the one V1-receipt lift kept for recovery.
 */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { batchEditApi } from '../lib/batchEditApi';
import { registerEditorAuthority } from '../lib/editorAuthority';
import type { Segment } from '../types';
import type { BatchEditReceiptV2, SegmentChangeReceiptV2, SegmentSnapshotV2, TargetChangeV2 } from '../types/operation';
import type { SegmentChangeReceipt } from '../types/batchOperation';
import { registerEditorNativeBindingProvider, useEditorStore } from './editorStore';
import { useProjectStore } from './projectStore';
import { useSettingsStore } from './settingsStore';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const STORE_SOURCE = readFileSync(resolve(__dirname, 'editorStore.ts'), 'utf8');

/** Every schema-1 segment writer the desktop exposes. None may be reached by a user action. */
const V1_WRITE_COMMANDS = [
  'update_segment_target',
  'apply_segment_edit',
  'apply_segment_batch',
  'apply_grid_propagation_batch',
  'undo_segment_batch',
] as const;

const V2_WRITE_COMMANDS = [
  'apply_segment_edit_v2',
  'apply_segment_batch_v2',
  'apply_grid_propagation_batch_v2',
  'undo_segment_batch_v2',
  // L04-06 item 6: `confirm_segment` was banned here as a schema-1 writer,
  // and routing confirm around it to `apply_segment_edit_v2` is exactly why
  // the editor could mark a segment reviewed without the project memory ever
  // learning what it said. The command is a schema-2 writer now — it applies
  // the status change *through* the edit service and files the unit as that
  // edit's transaction participant — so a confirm keeps its journal row and
  // learns, which neither route could do before.
  'confirm_segment',
] as const;

/**
 * The store's public actions, classified. A new action must be added to one
 * of these lists, so the enumeration below cannot silently miss a writer.
 */
const TARGET_WRITERS = [
  'saveSegment', 'confirmSegment', 'setSegmentStatus', 'propagateTranslation', 'undoLastPropagation',
  'batchPropagate', 'confirmAllSegments', 'clearAllTargets',
] as const;
/** Writers of something other than a target; their commands are listed. */
const OTHER_WRITERS: Record<string, string[]> = { lockSegment: ['lock_segment'] };
/** Recovery replays retained requests and resumes ledger operations under their own schema. */
const RECOVERY_ACTIONS = ['recoverBatchOperations'] as const;
/** Navigation autosaves a dirty draft through `saveSegment`; nothing else here writes. */
const NON_WRITERS = [
  'loadSegments', 'loadProjectSegments', 'awaitProjectMutations', 'reconcileProjectSegments', 'selectSegment',
  'selectSegmentById', 'refreshContext', 'clearSelectionOwnership', 'nextSegment', 'previousSegment',
  'nextUntranslated', 'nextTranslated', 'previousUntranslated', 'nextWithNote', 'previousWithNote',
  'nextUniqueSegment', 'setEditingTarget', 'markTargetIntentionallyEmpty', 'clearTargetToUntranslated',
  'refreshCommittedSegments', 'discardConflictedDraft', 'copySourceToTarget', 'insertMatch', 'cycleCase',
  'requestTargetInsert', 'consumeTargetInsert',
  'insertAllMissingTags', 'getIdenticalSegments', 'setFilterStatus', 'setFilterMatchType', 'setFilterQaIssues',
  'setSearchQuery', 'loadQaResults', 'undo', 'redo', 'canUndo', 'canRedo', 'pushHistory', 'historyBack',
  'historyForward', 'canHistoryBack', 'canHistoryForward', 'toggleBookmark', 'isBookmarked', 'nextBookmark',
  'previousBookmark', 'clearAllBookmarks', 'clearError',
] as const;

type Presence = 'present' | 'absent';

const row = (id: string, target: string, presence: Presence, source: string, overrides: Partial<Segment> = {}): Segment => ({
  id, file_id: 'f', project_id: 'p', segment_number: Number(id.replace(/\D/g, '')) || 0, source, target,
  target_present: presence === 'present', status: 'draft', locked: false, staged: false, match_info: null,
  metadata: { original_id: null, context_group: null, resname: null, max_length: null, state_qualifier: null, size_unit: null, properties: {} },
  notes: [], created_at: '', modified_at: '', modified_by: null, revision: 0,
  speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null, ...overrides,
});

const snapshotV2 = (segment: Segment, revision = segment.revision): SegmentSnapshotV2 => ({
  segment_id: segment.id, revision, target: segment.target, target_present: segment.target_present, status: segment.status,
  locked: segment.locked, staged: segment.staged, notes: segment.notes, match_info: segment.match_info,
  voice: { speaker_raw: segment.speaker_raw, speaker_id: segment.speaker_id, speaker_source: segment.speaker_source, phase_id: segment.phase_id, phase_source: segment.phase_source },
  modified_by: segment.modified_by,
});

const desktop = () => { (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}; };

const rows = () => useEditorStore.getState().segments;
const applied = <T,>(operationId: string, value: T) => ({ operation_id: operationId, outcome: { applied: { operation_id: operationId, value } } });

function applyChange(before: SegmentSnapshotV2, change: TargetChangeV2, status: Segment['status'] | undefined): SegmentSnapshotV2 {
  const target = change === 'keep' ? before.target : change === 'unset' ? '' : change.set;
  const target_present = change === 'keep' ? before.target_present : change !== 'unset';
  return { ...before, target, target_present, status: status ?? before.status, revision: before.revision + 1, modified_by: 'desktop:local' };
}

/**
 * A desktop that answers every schema-2 command from the store's own rows and
 * refuses every schema-1 writer. `kept` rows are the present-empty ones the
 * grid planner protects.
 */
function installDesktop(commands: string[], receipts: Map<string, BatchEditReceiptV2>) {
  desktop();
  invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
    commands.push(command);
    if ((V1_WRITE_COMMANDS as readonly string[]).includes(command)) {
      return Promise.reject(new Error(`legacy writer ${command} reached the wire`));
    }
    switch (command) {
      case 'apply_segment_edit_v2': {
        const { request } = args as { request: { operation_id: string; segment_id: string; expected_revision: number; patch: { target?: TargetChangeV2; status?: { set: Segment['status'] } } } };
        const current = rows().find(segment => segment.id === request.segment_id)!;
        const segment = applyChange(snapshotV2(current, request.expected_revision), request.patch.target ?? 'keep', request.patch.status?.set);
        return Promise.resolve(applied(request.operation_id, { changed: true, segment }));
      }
      case 'apply_segment_batch_v2': {
        const { request } = args as { request: { operation_id: string; changes: Array<{ segment_id: string; expected_revision: number; patch: { target?: TargetChangeV2; status?: { set: Segment['status'] } } }> } };
        const changes: SegmentChangeReceiptV2[] = request.changes.map(change => {
          const before = snapshotV2(rows().find(segment => segment.id === change.segment_id)!, change.expected_revision);
          return { segment_id: change.segment_id, changed: true, before, after: applyChange(before, change.patch.target ?? 'keep', change.patch.status?.set) };
        });
        receipts.set(request.operation_id, { changes });
        return Promise.resolve(applied(request.operation_id, { changes }));
      }
      case 'apply_grid_propagation_batch_v2': {
        const { request } = args as { request: { operation_id: string; groups: Array<{ donor_segment_id: string; targets: Array<{ segment_id: string; expected_revision: number }> }> } };
        const changes: SegmentChangeReceiptV2[] = request.groups.flatMap(group => {
          const donor = rows().find(segment => segment.id === group.donor_segment_id)!;
          return group.targets.map(target => {
            const before = snapshotV2(rows().find(segment => segment.id === target.segment_id)!, target.expected_revision);
            if (before.target_present) return { segment_id: target.segment_id, changed: false, before, after: before };
            return { segment_id: target.segment_id, changed: true, before, after: applyChange(before, { set: donor.target }, 'draft') };
          });
        });
        receipts.set(request.operation_id, { changes });
        return Promise.resolve(applied(request.operation_id, { changes }));
      }
      case 'undo_segment_batch_v2': {
        const { request } = args as { request: { operation_id: string; original_operation_id: string } };
        const original = receipts.get(request.original_operation_id)!;
        const changes = original.changes.filter(change => change.changed).map(change => ({
          segment_id: change.segment_id, changed: true, before: change.after,
          after: { ...change.before, revision: change.after.revision + 1, modified_by: 'desktop:local' },
        }));
        return Promise.resolve(applied(request.operation_id, { changes }));
      }
      case 'confirm_segment': {
        const { id, expectedRevision } = args as { id: string; expectedRevision: number | null };
        const current = rows().find(segment => segment.id === id)!;
        const before = snapshotV2(current, expectedRevision ?? current.revision);
        const after = applyChange(before, 'keep', 'reviewed');
        return Promise.resolve({
          confirmed: {
            operation_id: 'op', segment_id: id, revision: after.revision, status: 'reviewed',
            status_changed: true, tm: null, learned: false, not_learned: 'no_eligible_project_tm',
          },
        });
      }
      case 'get_segment_with_context':
        return Promise.resolve({ current: rows().find(segment => segment.id === (args as { id: string }).id) });
      case 'list_segments_by_file':
        return Promise.resolve(rows());
      default:
        return Promise.resolve(undefined);
    }
  });
}

function install(segments: Segment[], current = segments[0] ?? null) {
  useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never, files: [], isTransitioning: false });
  useEditorStore.setState({
    segments, filteredSegments: segments, currentSegment: current, currentSegmentIndex: current ? segments.indexOf(current) : -1,
    editingTarget: current?.target ?? '', editingTargetPresent: current?.target_present ?? false, isDirty: false, committedConflict: null, error: null,
  });
}

const writeCommands = (commands: string[]) => commands.filter(command => /^(apply_|undo_|update_|confirm_|lock_)/.test(command));

describe('editor store is V2-only for user actions', () => {
  let releaseAuthority: () => void;
  let releaseNativeBinding: () => void;
  beforeEach(() => {
    releaseAuthority = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
    releaseNativeBinding = registerEditorNativeBindingProvider(() => ({ app_id: 'housecat', project_id: 'p', session_id: 'session', window_id: 'main', generation: 1 }));
    useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, currentSegmentIndex: 0, editingTarget: '', editingTargetPresent: false, isDirty: false, error: null, committedConflict: null, segmentContext: null, segmentContextRequest: null, selectionGeneration: 0, selectionToken: 'selection-0', selectionOwnerToken: 'selection-0', navigationHistory: [], navigationHistoryIndex: -1, undoStack: [], redoStack: [],
      pendingPropagationOperation: null, pendingGridPropagationOperation: null, pendingUndoOperation: null, lastPropagation: null, batchRecovery: { phase: 'idle' } });
    useSettingsStore.setState({ settings: { ...useSettingsStore.getState().settings, go_to_next_untranslated_after_confirm: false } });
    vi.restoreAllMocks();
    invoke.mockReset();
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

  it('classifies every public action so a new writer cannot escape enumeration', () => {
    const actions = Object.entries(useEditorStore.getState()).filter(([, value]) => typeof value === 'function').map(([name]) => name).sort();
    const classified = [...TARGET_WRITERS, ...Object.keys(OTHER_WRITERS), ...RECOVERY_ACTIONS, ...NON_WRITERS].sort();
    expect(actions).toEqual(classified);
  });

  it('drives every target writer and reaches only schema-2 commands', async () => {
    const commands: string[] = [];
    const receipts = new Map<string, BatchEditReceiptV2>();
    installDesktop(commands, receipts);
    const v1Bindings = [
      vi.spyOn(batchEditApi, 'applySegmentBatch'),
      vi.spyOn(batchEditApi, 'applyGridPropagation'),
      vi.spyOn(batchEditApi, 'undoSegmentBatch'),
    ];
    const donor = row('s1', 'Shared', 'present', 'Same source');
    const absent = row('s2', '', 'absent', 'Same source');
    const protectedEmpty = row('s3', '', 'present', 'Same source');
    const other = row('s4', 'Other', 'present', 'Other source');
    install([donor, absent, protectedEmpty, other]);
    const store = useEditorStore.getState();

    // saveSegment: Set(text).
    store.setEditingTarget('Shared translation');
    await expect(store.saveSegment()).resolves.toBe(true);
    expect(useEditorStore.getState()).toMatchObject({ isDirty: false, currentSegment: { target: 'Shared translation', target_present: true, revision: 1 } });

    // confirmSegment: status change, target kept, revision presented.
    await store.confirmSegment();
    expect(rows().find(segment => segment.id === 's1')).toMatchObject({ status: 'reviewed', target: 'Shared translation', target_present: true, revision: 2 });

    // setSegmentStatus on a row that is not the editor's: target kept.
    await store.setSegmentStatus('s4', 'reviewed', { projectId: 'p', fileId: 'f' });
    expect(rows().find(segment => segment.id === 's4')).toMatchObject({ status: 'reviewed', target: 'Other', target_present: true });
    // ...and on the editor's own clean row.
    await store.selectSegmentById('s1', { projectId: 'p', fileId: 'f' });
    await store.setSegmentStatus('s1', 'translated', { projectId: 'p', fileId: 'f' });
    expect(useEditorStore.getState()).toMatchObject({ isDirty: false, currentSegment: { id: 's1', status: 'translated', target: 'Shared translation', target_present: true } });

    // Direct propagation and its undo.
    const direct = await store.propagateTranslation('s1', ['s2']);
    expect(direct).toMatchObject({ count: 1, failed: 0, requestSchema: 2 });
    expect(rows().find(segment => segment.id === 's2')).toMatchObject({ target: 'Shared translation', target_present: true });
    await store.undoLastPropagation(direct);
    expect(rows().find(segment => segment.id === 's2')).toMatchObject({ target: '', target_present: false });

    // Grid propagation and its undo; the present-empty row is never offered.
    const grid = await store.batchPropagate();
    expect(grid).toMatchObject({ outcome: { kind: 'applied' }, propagated: 1, kept: 0, skipped: 1, failed: 0, requestSchema: 2 });
    expect(rows().find(segment => segment.id === 's3')).toMatchObject({ target: '', target_present: true });
    await store.undoLastPropagation(grid);
    expect(rows().find(segment => segment.id === 's2')).toMatchObject({ target: '', target_present: false });

    // confirmAllSegments.
    const confirmed = await store.confirmAllSegments();
    expect(confirmed).toMatchObject({ confirmed: 1, failed: 0 });
    expect(rows().find(segment => segment.id === 's1')).toMatchObject({ status: 'reviewed' });

    // saveSegment: Set("") then Unset.
    store.markTargetIntentionallyEmpty();
    await expect(store.saveSegment()).resolves.toBe(true);
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: '', target_present: true });
    store.clearTargetToUntranslated();
    await expect(store.saveSegment()).resolves.toBe(true);
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: '', target_present: false });

    // clearAllTargets unsets text and present-empty rows alike.
    const cleared = await store.clearAllTargets();
    expect(cleared).toMatchObject({ cleared: 2, failed: 0 });
    expect(rows().map(segment => [segment.id, segment.target, segment.target_present])).toEqual([
      ['s1', '', false], ['s2', '', false], ['s3', '', false], ['s4', '', false],
    ]);

    const reached = new Set(writeCommands(commands));
    for (const legacy of V1_WRITE_COMMANDS) expect(reached, `legacy writer ${legacy} reached`).not.toContain(legacy);
    for (const current of V2_WRITE_COMMANDS) expect(reached, `${current} was never reached`).toContain(current);
    for (const binding of v1Bindings) expect(binding).not.toHaveBeenCalled();
    expect(useEditorStore.getState().error).toBeNull();
  });

  it('drives the non-writing actions and none of them touches a write command', async () => {
    const commands: string[] = [];
    installDesktop(commands, new Map());
    const first = row('s1', 'one', 'present', 'Alpha', { notes: [{ id: 'n1', content: 'note', author: null, created_at: '', note_type: 'comment' }] });
    const second = row('s2', '', 'absent', 'Beta');
    const third = row('s3', 'three', 'present', 'Alpha');
    install([first, second, third]);
    const store = useEditorStore.getState();

    await store.loadSegments('f');
    await store.awaitProjectMutations('p');
    await store.selectSegment(1);
    await store.selectSegmentById('s1', { projectId: 'p', fileId: 'f' });
    await store.refreshContext(first, useEditorStore.getState().selectionGeneration);
    await store.nextSegment(); await store.previousSegment();
    await store.nextUntranslated(); await store.previousUntranslated(); await store.nextTranslated();
    await store.nextWithNote(); await store.previousWithNote(); await store.nextUniqueSegment();
    await store.historyBack(); await store.historyForward();
    store.canHistoryBack(); store.canHistoryForward();
    store.toggleBookmark('s3', { projectId: 'p', fileId: 'f' }); store.isBookmarked('s3', { projectId: 'p', fileId: 'f' });
    await store.nextBookmark(); await store.previousBookmark(); store.clearAllBookmarks();
    store.getIdenticalSegments('s1', { projectId: 'p', fileId: 'f' });
    store.setFilterStatus('all'); store.setFilterMatchType('all'); store.setFilterQaIssues(false); store.setSearchQuery('');
    await store.refreshCommittedSegments();
    await store.reconcileProjectSegments('p');
    await store.discardConflictedDraft();
    // Draft edits stay in the editor until a save is asked for.
    store.setEditingTarget('draft'); store.copySourceToTarget(); store.insertMatch('match'); store.cycleCase();
    store.requestTargetInsert('term'); store.consumeTargetInsert();
    store.insertAllMissingTags(); store.markTargetIntentionallyEmpty(); store.clearTargetToUntranslated();
    store.pushHistory('a', 'b'); store.undo(); store.redo(); store.canUndo(); store.canRedo();
    store.clearError();
    useEditorStore.setState({ isDirty: false });
    store.clearSelectionOwnership();

    expect(writeCommands(commands)).toEqual([]);
  });

  it('reports a schema-2 grid recipient the backend kept as kept, not failed', async () => {
    const commands: string[] = [];
    installDesktop(commands, new Map());
    // Ids unique to this test: mutation bookkeeping is module state keyed by
    // segment identity, and a settled mutation from an earlier test can still
    // hold a revision for a reused id. Production ids are UUIDs.
    const donor = row('k1', 'Shared', 'present', 'Same source');
    const absent = row('k2', '', 'absent', 'Same source');
    const keptRow = row('k3', '', 'absent', 'Same source');
    install([donor, absent, keptRow]);
    // The backend protected s3 after the store planned it: the receipt says so.
    vi.spyOn(batchEditApi, 'applyGridPropagationV2').mockImplementation(async request => {
      const changes: SegmentChangeReceiptV2[] = request.groups.flatMap(group => group.targets.map(target => {
        const before = snapshotV2(rows().find(segment => segment.id === target.segment_id)!, target.expected_revision);
        return target.segment_id === 'k3'
          ? { segment_id: 'k3', changed: false, before, after: before }
          : { segment_id: target.segment_id, changed: true, before, after: applyChange(before, { set: donor.target }, 'draft') };
      }));
      return applied(request.operation_id, { changes });
    });

    const result = await useEditorStore.getState().batchPropagate();

    expect(result).toMatchObject({ outcome: { kind: 'applied' }, propagated: 1, kept: 1, skipped: 0, failed: 0, requestSchema: 2 });
    expect(rows().find(segment => segment.id === 'k2')).toMatchObject({ target: 'Shared', target_present: true, revision: 1 });
    expect(rows().find(segment => segment.id === 'k3')).toEqual(keptRow);
    expect(useEditorStore.getState().lastPropagation).toMatchObject({ operationId: result.operationId, changedTargetIdentities: [{ segmentId: 'k2' }] });
  });

  it('undoes a recovered schema-1 propagation through V1 and lifts presence from the receipt exactly once', async () => {
    const donor = row('s1', 'Recovered', 'present', 'Same source');
    const target = row('s2', 'Recovered', 'present', 'Same source', { revision: 1, modified_by: 'desktop:local' });
    install([donor, target]);
    const legacy = (segment: Segment, revision: number): SegmentChangeReceipt['before'] => {
      const { target_present: _presence, ...rest } = snapshotV2(segment, revision);
      return rest;
    };
    const receipt = { changes: [{ segment_id: 's2', changed: true, before: legacy(row('s2', '', 'absent', 'Same source'), 0), after: legacy(target, 1) }] };
    useEditorStore.setState({ lastPropagation: {
      recovered: true, kind: 'direct', projectId: 'p', scopeFileId: 'f', operationId: '40000000-0000-4000-8000-000000000001',
      donorIdentities: [{ project_id: 'p', file_id: 'f', segment_id: 's1' }],
      targetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 's2' }], changedTargetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 's2' }],
      receipt, count: 1, operationToken: 'recovery-1', projectSessionToken: useProjectStore.getState().getProjectSessionToken(), requestSchema: 1,
    } });
    const undoV2 = vi.spyOn(batchEditApi, 'undoSegmentBatchV2').mockRejectedValue(new Error('a V1 original is undone through V1'));
    const undoV1 = vi.spyOn(batchEditApi, 'undoSegmentBatch').mockImplementation(async request => applied(request.operation_id, {
      changes: [{ segment_id: 's2', changed: true, before: receipt.changes[0]!.after, after: { ...receipt.changes[0]!.before, revision: 2, modified_by: 'desktop:local' } }],
    }));

    await useEditorStore.getState().undoLastPropagation();

    expect(undoV2).not.toHaveBeenCalled();
    expect(undoV1).toHaveBeenCalledOnce();
    // The V1 receipt carries no presence; the lift reads the wire's contract (empty is absent).
    expect(rows().find(segment => segment.id === 's2')).toMatchObject({ target: '', target_present: false, revision: 2 });
  });

  describe('source invariants', () => {
    const TEXT_TEST = /target\s*[!=]==\s*''|!\s*[\w.?]*\btarget\b|Boolean\([\w.?]*\btarget\)|\btarget\.length|\btarget\.trim\(\)/;

    it('derives presence from text only inside liftLegacySnapshotPresence', () => {
      // 1. No presence-valued field takes its value from a text test.
      const assignments = [...STORE_SOURCE.matchAll(/\b(target_present|editingTargetPresent|present)\s*:\s*([^,\n}]+)/g)];
      expect(assignments.length).toBeGreaterThan(10);
      const derived = assignments.filter(([, , value]) => TEXT_TEST.test(value ?? '')).map(([match]) => match);
      expect(derived).toEqual([]);

      // 2. No function returns a text test as a presence value, except the lift.
      const returns = [...STORE_SOURCE.matchAll(/^[ \t]*return\s+([^;\n]+)/gm)]
        .filter(([, expression]) => TEXT_TEST.test(expression ?? '') && !/target_present/.test(expression ?? ''));
      const lift = STORE_SOURCE.match(/function liftLegacySnapshotPresence[\s\S]*?\n}/)?.[0];
      expect(lift).toBeDefined();
      expect(returns.map(([match]) => match.trim())).toEqual([
        lift!.match(/return[^;]+/)![0].trim(),
      ]);

      // 3. The lift is consulted once, by the receipt-merge helper, and nowhere else.
      const uses = [...STORE_SOURCE.matchAll(/liftLegacySnapshotPresence\(/g)].length;
      expect(uses).toBe(2);
      expect(STORE_SOURCE).toMatch(/function snapshotPresence[\s\S]*?liftLegacySnapshotPresence\(snapshot\)/);
    });

    it('has no schema-1 dispatch site outside recovery of a schema-1 original', () => {
      const named = (needle: string) => (STORE_SOURCE.includes(needle) ? needle : null);
      const legacySites = ['applySegmentBatch(', 'applyGridPropagation(', 'updateTarget(', 'update_segment_target', 'apply_segment_batch\'', 'apply_grid_propagation_batch\'', 'undo_segment_batch\'', 'confirm_segment']
        .flatMap(legacy => [named(`batchEditApi.${legacy}`), named(`segmentApi.${legacy}`), named(`'${legacy}`)])
        .filter((site): site is string => site !== null);
      expect(legacySites).toEqual([]);
      // The V1 undo exists for a schema-1 original only: every call site is
      // the else-branch of a schema test.
      const sites = [...STORE_SOURCE.matchAll(/batchEditApi\.undoSegmentBatch\(/g)].map(match => match.index!);
      expect(sites.length).toBe(2);
      for (const site of sites) {
        const preceding = STORE_SOURCE.slice(Math.max(0, site - 220), site);
        expect(preceding).toMatch(/(requestSchema|schema) === 2\s*\?[\s\S]*:\s*(await\s+)?$/);
      }
      // Ledger resume keeps its own schema: the V1 resume is used for V1 ledger entries only.
      expect(STORE_SOURCE).toContain('batchEditApi.resumeBatchOperation(');
      expect(STORE_SOURCE).toContain('batchEditApi.resumeBatchOperationV2(');
    });
  });
});
