/**
 * Editor Store
 * 
 * Manages the translation editor state including segments,
 * current selection, and editing state.
 */

import { create } from 'zustand';
import { createPendingWrites } from '@jethac/tools-frontend-stack/host';
import { devtools } from 'zustand/middleware';
import type { Segment, SegmentStatus, SegmentStatusFilter, SegmentWithContext, MatchType, BatchQaResult } from '../types';
import { segmentApi, qaApi, SegmentRevisionConflict } from '../lib/api';
import { batchEditApi, DurableBatchUnavailableError } from '../lib/batchEditApi';
import type {
  BatchEditReceipt,
  BatchEditResponse,
  BatchSegmentEditRequest,
  GridPropagationRequest,
  NativeWindowHostBinding,
  SegmentChangeReceipt,
  UndoSegmentBatchRequest,
} from '../types/batchOperation';
import { canEditEditor, canSaveEditor } from '../lib/editorAuthority';
import { isUntranslated, EMPTY_TARGET_STATUS } from '../lib/segmentStatus';
import type { SegmentSnapshot } from '../types/operation';
import { getMissingTags } from '../lib/tagUtils';
import { useProjectStore } from './projectStore';
import { useSettingsStore } from './settingsStore';
import { useTmStore } from './tmStore';

/** Coalesce the project stat refreshes triggered by rapid segment edits */
let statsRefreshTimer: ReturnType<typeof setTimeout> | null = null;
let contextRequestToken = 0;
let selectionRequestToken = 0;
let nextSelectionGeneration = 0;
let nextSelectionOperationToken = 0;
let nextMutationOperationToken = 0;
let latestPropagationOperationToken: string | null = null;
let qaRequestToken = 0;
let committedRefreshRequest = 0;
const mutationTails = new Map<string, Promise<unknown>>();
const pendingWrites = createPendingWrites();
export type EditorNativeBindingProvider = () => NativeWindowHostBinding | null;
let editorNativeBindingProvider: EditorNativeBindingProvider | null = null;

/** Registers the live native owner projection used by durable grid writes. */
export function registerEditorNativeBindingProvider(provider: EditorNativeBindingProvider): () => void {
  editorNativeBindingProvider = provider;
  return () => {
    if (editorNativeBindingProvider === provider) editorNativeBindingProvider = null;
  };
}

function currentEditorNativeBinding(): NativeWindowHostBinding | null {
  return editorNativeBindingProvider?.() ?? null;
}

function trackConfirmation(task: () => Promise<void>): Promise<void> {
  return pendingWrites.track(task());
}

/** A native handoff must include accepted writes even when the buffer is clean. */
export async function settleEditorWrites(): Promise<boolean> {
  const waited = pendingWrites.pendingCount > 0;
  if (!await pendingWrites.settle()) return false;
  const state = useEditorStore.getState();
  const hasUncertainBatch = Boolean(
    state.pendingPropagationOperation?.uncertain || state.pendingGridPropagationOperation?.phase === 'uncertain' ||
      state.pendingUndoOperation?.uncertain,
  );
  return !hasUncertainBatch && !state.committedConflict && !(waited && state.error);
}
// Only acknowledgements from this queue may advance a queued draft's base.
// Reading the latest server row here would hide concurrent external edits.
const queuedRevisions = new Map<string, { base: number; revision: number }>();
function queuedRevision(key: string, base: number): number {
  const acknowledged = queuedRevisions.get(key);
  return acknowledged && base >= acknowledged.base && base <= acknowledged.revision
    ? acknowledged.revision : base;
}
function acknowledgeRevision(key: string, base: number, revision: number): void {
  queuedRevisions.set(key, { base: queuedRevisions.get(key)?.base ?? base, revision });
}
// Latest target value promised by a mutation already reserved/queued for a
// row. Aggregate clears consult this eventual baseline instead of inferring
// intent from the invocation snapshot or merely from tail presence.
const queuedTargetBaselines = new Map<string, string>();
const mutationVersions = new Map<string, number>();
const completedMutationVersions = new Map<string, number>();
const UNCERTAIN_MUTATION_MESSAGE = 'A durable propagation result is still uncertain. Retry that operation before editing these segments.';
const PENDING_BATCH_MUTATION_MESSAGE = 'A durable propagation or undo is already pending for these segments. Finish or retry it before starting another batch operation.';

type MutationDomain = 'target' | 'locked';

function mutationKey(segment: Segment, domain: MutationDomain): string {
  return `${compositeKey(segment)}\u0000${domain}`;
}

function reserveMutation(key: string): number {
  const version = (mutationVersions.get(key) ?? 0) + 1;
  mutationVersions.set(key, version);
  return version;
}

function ownsMutation(key: string, version: number): boolean {
  return mutationVersions.get(key) === version;
}

function publishMutation(key: string, version: number): boolean {
  const completed = completedMutationVersions.get(key) ?? 0;
  if (version < completed) return false;
  completedMutationVersions.set(key, version);
  return true;
}

function mutationVersionStillLatest(key: string, version: number): boolean {
  return (completedMutationVersions.get(key) ?? 0) <= version;
}

function enqueueMutation<T>(key: string, task: () => Promise<T>): Promise<T> {
  const previous = mutationTails.get(key);
  const guardedTask = (): Promise<T> => {
    const state = useEditorStore.getState();
    const uncertain = (state.pendingPropagationOperation?.uncertain && state.pendingPropagationOperation.affectedKeys.includes(key)) ||
      (state.pendingGridPropagationOperation?.phase === 'uncertain' && state.pendingGridPropagationOperation.affectedKeys.includes(key)) ||
      (state.pendingUndoOperation?.uncertain && state.pendingUndoOperation.affectedKeys.includes(key));
    return uncertain
      ? Promise.reject(new Error(UNCERTAIN_MUTATION_MESSAGE))
      : task();
  };
  // Preserve the existing action timing for the first mutation while still
  // queueing every later mutation behind it.
  const next = previous ? previous.then(guardedTask, guardedTask) : guardedTask();
  mutationTails.set(key, next);
  pendingWrites.track(next);
  const cleanup = () => {
    if (mutationTails.get(key) === next) {
      mutationTails.delete(key);
      queuedRevisions.delete(key);
      queuedTargetBaselines.delete(key);
    }
  };
  void next.then(cleanup, cleanup);
  return next;
}

/** Install one shared barrier on every key before any predecessor is awaited. */
function enqueueGroupedMutation<T>(keys: string[], task: () => Promise<T>): Promise<T> {
  const uniqueKeys = Array.from(new Set(keys));
  const predecessors = Array.from(new Set(
    uniqueKeys.map(key => mutationTails.get(key)).filter((tail): tail is Promise<unknown> => Boolean(tail)),
  ));
  const next = Promise.allSettled(predecessors).then(task);
  for (const key of uniqueKeys) mutationTails.set(key, next);
  pendingWrites.track(next);
  const cleanup = () => {
    for (const key of uniqueKeys) {
      if (mutationTails.get(key) !== next) continue;
      mutationTails.delete(key);
      queuedRevisions.delete(key);
      queuedTargetBaselines.delete(key);
    }
  };
  void next.then(cleanup, cleanup);
  return next;
}

function overlapsMutationKeys(left: string[], right: string[]): boolean {
  const leftKeys = new Set(left);
  return right.some(key => leftKeys.has(key));
}

function newOperationId(): string {
  return crypto.randomUUID();
}
const allocateSelectionGeneration = (): number => {
  const currentGeneration = useEditorStore.getState().selectionGeneration ?? 0;
  nextSelectionGeneration = Math.max(nextSelectionGeneration, currentGeneration) + 1;
  return nextSelectionGeneration;
};
const invalidateSegmentOwnership = (): number => {
  // All selection replacements share this operation token. This invalidates
  // autosave, list, navigation, context, and batch continuations together.
  selectionRequestToken += 1;
  const generation = allocateSelectionGeneration();
  const token = `selection-${++nextSelectionOperationToken}`;
  useEditorStore.setState({ selectionGeneration: generation, selectionToken: token, isLoading: false });
  contextRequestToken += 1;
  useTmStore.getState().clearMatches();
  return generation;
};
const scheduleStatsRefresh = (): void => {
  if (statsRefreshTimer) clearTimeout(statsRefreshTimer);
  statsRefreshTimer = setTimeout(() => {
    statsRefreshTimer = null;
    void useProjectStore.getState().refreshStats();
  }, 400);
};

/** Human-readable text for a thrown value */
const errorText = (err: unknown): string =>
  err instanceof Error ? err.message : String(err);

type UnknownRecord = Record<string, unknown>;
const SEGMENT_STATUSES = new Set(['draft', 'translated', 'reviewed', 'approved', 'rejected']);
const NOTE_TYPES = new Set(['comment', 'instruction', 'warning', 'context']);
const MATCH_TYPES = new Set(['exact', 'context_101', 'context_102', 'exact_out_of_voice', 'fuzzy', 'mt', 'none']);
const ATTRIBUTION_SOURCES = new Set(['parser', 'alias', 'manual']);
const PHASE_SOURCES = new Set(['boundary', 'default', 'manual']);

function exactRecord(value: unknown, keys: readonly string[]): value is UnknownRecord {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  const actual = Object.keys(value);
  return actual.length === keys.length && keys.every(key => Object.prototype.hasOwnProperty.call(value, key));
}

function nullableString(value: unknown): boolean {
  return value === null || typeof value === 'string';
}

function validOperationNote(value: unknown): boolean {
  return exactRecord(value, ['id', 'content', 'author', 'created_at', 'note_type']) &&
    typeof value.id === 'string' && typeof value.content === 'string' && nullableString(value.author) &&
    typeof value.created_at === 'string' && typeof value.note_type === 'string' && NOTE_TYPES.has(value.note_type);
}

function validMatchInfo(value: unknown): boolean {
  return value === null || (exactRecord(value,
    ['match_type', 'match_percentage', 'tu_id', 'tm_id', 'from_client_tm', 'original_source']) &&
    typeof value.match_type === 'string' && MATCH_TYPES.has(value.match_type) &&
    Number.isInteger(value.match_percentage) && Number(value.match_percentage) >= 0 && Number(value.match_percentage) <= 255 &&
    typeof value.tu_id === 'string' && typeof value.tm_id === 'string' &&
    typeof value.from_client_tm === 'boolean' && nullableString(value.original_source));
}

function validVoice(value: unknown): boolean {
  return exactRecord(value, ['speaker_raw', 'speaker_id', 'speaker_source', 'phase_id', 'phase_source']) &&
    nullableString(value.speaker_raw) && nullableString(value.speaker_id) &&
    (value.speaker_source === null || (typeof value.speaker_source === 'string' && ATTRIBUTION_SOURCES.has(value.speaker_source))) &&
    nullableString(value.phase_id) &&
    (value.phase_source === null || (typeof value.phase_source === 'string' && PHASE_SOURCES.has(value.phase_source)));
}

function validSegmentSnapshot(value: unknown): value is SegmentSnapshot {
  return exactRecord(value,
    ['segment_id', 'revision', 'target', 'status', 'locked', 'staged', 'notes', 'match_info', 'voice', 'modified_by']) &&
    typeof value.segment_id === 'string' && Number.isSafeInteger(value.revision) && Number(value.revision) >= 0 &&
    typeof value.target === 'string' && typeof value.status === 'string' && SEGMENT_STATUSES.has(value.status) &&
    typeof value.locked === 'boolean' && typeof value.staged === 'boolean' &&
    Array.isArray(value.notes) && value.notes.every(validOperationNote) && validMatchInfo(value.match_info) &&
    validVoice(value.voice) && nullableString(value.modified_by);
}

function sameCanonicalValue(left: unknown, right: unknown): boolean {
  if (left === right) return true;
  if (Array.isArray(left) || Array.isArray(right)) {
    return Array.isArray(left) && Array.isArray(right) && left.length === right.length &&
      left.every((entry, index) => sameCanonicalValue(entry, right[index]));
  }
  if (typeof left !== 'object' || left === null || typeof right !== 'object' || right === null) return false;
  const leftRecord = left as UnknownRecord;
  const rightRecord = right as UnknownRecord;
  const leftKeys = Object.keys(leftRecord);
  const rightKeys = Object.keys(rightRecord);
  return leftKeys.length === rightKeys.length && leftKeys.every(key =>
    Object.prototype.hasOwnProperty.call(rightRecord, key) && sameCanonicalValue(leftRecord[key], rightRecord[key]));
}

function sameStableSnapshotFields(before: SegmentSnapshot, after: SegmentSnapshot): boolean {
  return after.locked === before.locked && after.staged === before.staged &&
    sameCanonicalValue(after.notes, before.notes) && sameCanonicalValue(after.match_info, before.match_info) &&
    sameCanonicalValue(after.voice, before.voice);
}

function validateBatchResponse(
  value: unknown,
  operationId: string,
  validateAppliedChanges: (changes: unknown[]) => boolean,
): BatchEditResponse | null {
  if (!exactRecord(value, ['operation_id', 'outcome']) || value.operation_id !== operationId ||
    typeof value.outcome !== 'object' || value.outcome === null || Array.isArray(value.outcome)) return null;
  const outcome = value.outcome as UnknownRecord;
  const variants = ['applied', 'conflict', 'rejected'].filter(key => Object.prototype.hasOwnProperty.call(outcome, key));
  if (variants.length !== 1 || Object.keys(outcome).length !== 1) return null;
  if (variants[0] === 'conflict') {
    if (!exactRecord(outcome.conflict, ['entity_ids']) || !Array.isArray(outcome.conflict.entity_ids) ||
      !outcome.conflict.entity_ids.every(entityId => typeof entityId === 'string')) return null;
    return value as unknown as BatchEditResponse;
  }
  if (variants[0] === 'rejected') {
    if (!exactRecord(outcome.rejected, ['code', 'message']) || typeof outcome.rejected.code !== 'string' ||
      typeof outcome.rejected.message !== 'string') return null;
    return value as unknown as BatchEditResponse;
  }
  if (!exactRecord(outcome.applied, ['operation_id', 'value']) || outcome.applied.operation_id !== operationId ||
    !exactRecord(outcome.applied.value, ['changes']) || !Array.isArray(outcome.applied.value.changes) ||
    !validateAppliedChanges(outcome.applied.value.changes)) return null;
  return value as unknown as BatchEditResponse;
}

function validDirectChange(value: unknown, requested: BatchSegmentEditRequest['changes'][number]): value is SegmentChangeReceipt {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) ||
    value.segment_id !== requested.segment_id || typeof value.changed !== 'boolean' ||
    !validSegmentSnapshot(value.before) || !validSegmentSnapshot(value.after)) return false;
  const targetPatch = requested.patch.target;
  const statusPatch = requested.patch.status;
  if (!targetPatch || targetPatch === 'keep' || !statusPatch || statusPatch === 'keep') return false;
  const before = value.before;
  const after = value.after;
  if (before.segment_id !== value.segment_id || after.segment_id !== value.segment_id ||
    before.revision !== requested.expected_revision || after.target !== targetPatch.set ||
    after.status !== statusPatch.set || !sameStableSnapshotFields(before, after)) return false;
  if (!value.changed) return sameCanonicalValue(before, after);
  return before.revision < Number.MAX_SAFE_INTEGER && after.revision === before.revision + 1;
}

function validateDirectBatchResponse(value: unknown, request: BatchSegmentEditRequest): BatchEditResponse | null {
  return validateBatchResponse(value, request.operation_id, changes =>
    changes.length === request.changes.length && changes.every((change, index) => {
      const requested = request.changes[index];
      return requested ? validDirectChange(change, requested) : false;
    }));
}

function validUndoChange(value: unknown): value is SegmentChangeReceipt {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) || typeof value.segment_id !== 'string' ||
    value.changed !== true || !validSegmentSnapshot(value.before) || !validSegmentSnapshot(value.after)) return false;
  const before = value.before;
  const after = value.after;
  if (before.segment_id !== value.segment_id || after.segment_id !== value.segment_id ||
    !sameStableSnapshotFields(before, after)) return false;
  return before.revision < Number.MAX_SAFE_INTEGER && after.revision === before.revision + 1;
}

function validExactUndoChange(value: unknown, original: SegmentChangeReceipt): value is SegmentChangeReceipt {
  if (!validUndoChange(value) || !original.changed) return false;
  const current = value.before;
  const propagated = original.after;
  if (current.segment_id !== propagated.segment_id || current.revision !== propagated.revision ||
    current.target !== propagated.target || current.status !== propagated.status ||
    !sameStableSnapshotFields(current, propagated)) return false;
  const restored = value.after;
  const expected = original.before;
  return restored.segment_id === expected.segment_id && restored.target === expected.target &&
    restored.status === expected.status && restored.locked === expected.locked && restored.staged === expected.staged &&
    sameCanonicalValue(restored.notes, expected.notes) && sameCanonicalValue(restored.match_info, expected.match_info) &&
    sameCanonicalValue(restored.voice, expected.voice);
}

function validateUndoBatchResponse(
  value: unknown,
  request: UndoSegmentBatchRequest,
  targetIdentities: SegmentIdentity[],
  changedTargetIdentities: SegmentIdentity[] | undefined,
  changedCount: number,
  originalReceipt: BatchEditReceipt | undefined,
): BatchEditResponse | null {
  const expectedIds = new Set(targetIdentities.map(identity => identity.segmentId));
  const originalChanges = originalReceipt?.changes.filter(change => change.changed);
  return validateBatchResponse(value, request.operation_id, changes => {
    if (changes.length !== changedCount ||
      (changedTargetIdentities && changedTargetIdentities.length !== changedCount) ||
      (originalChanges && originalChanges.length !== changedCount)) return false;
    const seen = new Set<string>();
    return changes.every((change, index) => {
      if (!validUndoChange(change) || !expectedIds.has(change.segment_id) || seen.has(change.segment_id)) return false;
      if (changedTargetIdentities && changedTargetIdentities[index]?.segmentId !== change.segment_id) return false;
      if (originalChanges && (!originalChanges[index] || !validExactUndoChange(change, originalChanges[index]))) return false;
      seen.add(change.segment_id);
      return true;
    });
  });
}

function validGridChange(
  value: unknown,
  target: GridPropagationRequest['groups'][number]['targets'][number],
  donorTarget: string,
): value is SegmentChangeReceipt {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) ||
    value.segment_id !== target.segment_id || typeof value.changed !== 'boolean' ||
    !validSegmentSnapshot(value.before) || !validSegmentSnapshot(value.after)) return false;
  const before = value.before;
  const after = value.after;
  if (before.segment_id !== value.segment_id || after.segment_id !== value.segment_id ||
    before.revision !== target.expected_revision || before.target !== '' ||
    after.target !== donorTarget || after.status !== 'draft' ||
    after.locked !== before.locked || after.staged !== before.staged ||
    !sameCanonicalValue(after.notes, before.notes) || !sameCanonicalValue(after.match_info, before.match_info) ||
    !sameCanonicalValue(after.voice, before.voice)) return false;
  if (!value.changed) return sameCanonicalValue(before, after);
  return before.revision < Number.MAX_SAFE_INTEGER && after.revision === before.revision + 1;
}

function validateGridBatchResponse(
  value: unknown,
  request: GridPropagationRequest,
  groups: FrozenGridPropagationGroup[],
): BatchEditResponse | null {
  if (groups.length !== request.groups.length) return null;
  const expected = request.groups.flatMap((group, groupIndex) =>
    group.targets.map(target => ({ target, donorTarget: groups[groupIndex]?.donorTarget })));
  return validateBatchResponse(value, request.operation_id, changes =>
    changes.length === expected.length && changes.every((change, index) => {
      const expectedChange = expected[index];
      return expectedChange && typeof expectedChange.donorTarget === 'string' &&
        validGridChange(change, expectedChange.target, expectedChange.donorTarget);
    }));
}

function segmentMatchesSnapshot(segment: Segment, snapshot: SegmentChangeReceipt['before']): boolean {
  return segment.id === snapshot.segment_id && segment.revision === snapshot.revision &&
    segment.target === snapshot.target && segment.status === snapshot.status &&
    segment.locked === snapshot.locked && segment.staged === snapshot.staged &&
    sameCanonicalValue(segment.notes, snapshot.notes) && sameCanonicalValue(segment.match_info, snapshot.match_info) &&
    sameCanonicalValue({
      speaker_raw: segment.speaker_raw,
      speaker_id: segment.speaker_id,
      speaker_source: segment.speaker_source,
      phase_id: segment.phase_id,
      phase_source: segment.phase_source,
    }, snapshot.voice) && segment.modified_by === snapshot.modified_by;
}

function mergeBatchSnapshot(segment: Segment, change: SegmentChangeReceipt): Segment {
  const snapshot = change.after;
  return {
    ...segment,
    target: snapshot.target,
    status: snapshot.status,
    notes: snapshot.notes,
    locked: snapshot.locked,
    staged: snapshot.staged,
    match_info: snapshot.match_info,
    speaker_raw: snapshot.voice.speaker_raw,
    speaker_id: snapshot.voice.speaker_id,
    speaker_source: snapshot.voice.speaker_source,
    phase_id: snapshot.voice.phase_id,
    phase_source: snapshot.voice.phase_source,
    revision: snapshot.revision,
    modified_by: snapshot.modified_by,
  };
}

function propagationFailure(
  source: Segment,
  targets: Segment[],
  operationToken: string,
  selectionOwnerToken: string,
  projectSessionToken: number,
  scopeFileId: string | null,
): PropagationResult {
  return {
    projectId: source.project_id,
    fileId: source.file_id,
    sourceSegmentId: source.id,
    targetSegmentIds: [],
    targetIdentities: [],
    translatedText: source.target,
    count: 0,
    failed: targets.length,
    operationToken,
    selectionOwnerToken,
    projectSessionToken,
    scopeFileId,
  };
}

const CONFLICT_MESSAGE = new SegmentRevisionConflict().message;

/** Match type filter values */
export type MatchFilter = MatchType | 'all' | 'has_match' | 'no_match';

export interface SegmentIdentity {
  projectId: string;
  fileId: string;
  segmentId: string;
}

/** Propagation result for tracking */
export interface PropagationResult {
  projectId: string;
  fileId: string;
  sourceSegmentId: string;
  targetSegmentIds: string[];
  targetIdentities?: SegmentIdentity[] | undefined;
  /** Exact changed subset expected in a successful undo receipt. */
  changedTargetIdentities?: SegmentIdentity[];
  /** Exact applied receipt used to verify a later undo reversal. */
  receipt?: BatchEditReceipt;
  translatedText: string;
  count: number;
  /** Number of selected targets whose backend update failed. */
  failed?: number;
  /** Exact invocation token used to guard undo/publication. */
  operationToken?: string;
  selectionOwnerToken?: string;
  projectSessionToken?: number;
  /** Null means the propagation was intentionally project-wide. */
  scopeFileId?: string | null;
  /** Durable operation identity required by exact undo. */
  operationId?: string;
  /** Reused while an undo transport result is uncertain. */
  undoOperationId?: string;
}

export type GridPropagationOutcome =
  | { kind: 'applied' }
  | { kind: 'conflict'; entityIds: string[] }
  | { kind: 'rejected'; code: string; message: string }
  | { kind: 'uncertain'; message: string }
  | { kind: 'no_targets' }
  | {
      kind: 'not_dispatched';
      reason: 'authority' | 'context_changed' | 'pending_operation';
      message: string;
    };

export interface GridPropagationResult {
  projectId: string;
  scopeFileId: string | null;
  operationId: string | null;
  donorIdentities: SegmentIdentity[];
  targetIdentities: SegmentIdentity[];
  /** Exact changed subset expected in a successful undo receipt. */
  changedTargetIdentities?: SegmentIdentity[];
  /** Exact applied receipt used to verify a later undo reversal. */
  receipt?: BatchEditReceipt;
  propagated: number;
  skipped: number;
  failed: number;
  operationToken: string;
  selectionOwnerToken: string;
  projectSessionToken: number;
  outcome: GridPropagationOutcome;
  /** Reused while an undo transport result is uncertain. */
  undoOperationId?: string;
}

export type UndoablePropagation = PropagationResult | GridPropagationResult;

interface PendingPropagationOperation {
  signature: string;
  request: BatchSegmentEditRequest;
  sourceSnapshot: Segment;
  targetSnapshots: Segment[];
  affectedKeys: string[];
  selectionToken: number;
  ownerToken: string;
  projectSessionToken: number;
  sourceIdentity: SegmentIdentity;
  targetIdentities: SegmentIdentity[];
  operationToken: string;
  uncertain: boolean;
}

interface FrozenGridPropagationGroup {
  donorSnapshot: Segment;
  donorIdentity: SegmentIdentity;
  donorTarget: string;
  targets: Array<{ snapshot: Segment; identity: SegmentIdentity; targetBaseline: string }>;
}

interface PendingGridPropagationOperation {
  signature: string;
  operationId: string;
  request: GridPropagationRequest | null;
  groups: FrozenGridPropagationGroup[];
  donorIdentities: SegmentIdentity[];
  targetIdentities: SegmentIdentity[];
  affectedKeys: string[];
  skipped: number;
  selectionToken: number;
  ownerToken: string;
  projectSessionToken: number;
  scopeFileId: string | null;
  operationToken: string;
  phase: 'queued' | 'dispatching' | 'uncertain';
}

interface PendingUndoOperation {
  request: UndoSegmentBatchRequest;
  propagation: UndoablePropagation;
  affectedKeys: string[];
  originalOperationId: string;
  uncertain: boolean;
  selectionToken: number;
  ownerToken: string;
  projectSessionToken: number;
}

/** Undo/redo history entry */
export interface HistoryEntry {
  projectId: string;
  fileId: string;
  segmentId: string;
  previousValue: string;
  newValue: string;
  timestamp: number;
}

interface SegmentContextRequest {
  projectId: string;
  fileId: string;
  segmentId: string;
  token: string;
  status: 'pending' | 'succeeded' | 'failed';
}

/** Maximum history entries to keep per segment */
const MAX_HISTORY_PER_SEGMENT = 50;

/** Maximum navigation history length */
const MAX_NAVIGATION_HISTORY = 100;

interface EditorState {
  // State
  segments: Segment[];
  currentSegmentIndex: number;
  currentSegment: Segment | null;
  selectionGeneration: number;
  selectionToken: string;
  /** Logical selection lineage. Filters retain this; a replacement gets a new one. */
  selectionOwnerToken: string;
  segmentContext: SegmentWithContext | null;
  segmentContextRequest: SegmentContextRequest | null;
  editingTarget: string;
  isDirty: boolean;
  isLoading: boolean;
  error: string | null;
  /**
   * Set when the committed segment moved under the open draft. While it holds
   * a value the draft is never overwritten and no save is attempted: the only
   * ways out are discarding the draft or moving off the segment.
   */
  committedConflict: string | null;

  // Filter state
  filterStatus: SegmentStatusFilter;
  filterMatchType: MatchFilter;
  filterQaIssues: boolean;
  searchQuery: string;
  filteredSegments: Segment[];
  
  // QA state
  segmentsWithQaIssues: Set<string>;
  qaLoading: boolean;
  
  // Propagation state
  lastPropagation: UndoablePropagation | null;
  pendingPropagationOperation: PendingPropagationOperation | null;
  pendingGridPropagationOperation: PendingGridPropagationOperation | null;
  pendingUndoOperation: PendingUndoOperation | null;
  
  // Undo/redo state
  undoStack: HistoryEntry[];
  redoStack: HistoryEntry[];
  
  // Navigation history state
  navigationHistory: Array<SegmentIdentity | number>;  // Composite entries; numbers are legacy state only
  navigationHistoryIndex: number;  // Current position in history (-1 means at latest)
  
  // Bookmark state
  bookmarkedSegments: Set<string>;  // Set of composite project/file/segment keys

  // Actions
  loadSegments: (fileId: string) => Promise<void>;
  loadProjectSegments: (projectId: string) => Promise<void>;
  /** Waits for already queued writes belonging to a project. */
  awaitProjectMutations: (projectId: string) => Promise<void>;
  /** Reconciles durable project-wide writes without replacing a live draft. */
  reconcileProjectSegments: (projectId: string, owner?: { selectionGeneration?: number; sessionToken?: number }) => Promise<boolean>;
  /** Resolves with the exact selection owner token, or null when rejected. */
  selectSegment: (index: number) => Promise<string | null>;
  selectSegmentById: (id: string, owner?: Omit<SegmentIdentity, 'segmentId'>) => Promise<boolean>;
  refreshContext: (segment: Segment, selectionGeneration: number) => Promise<void>;
  clearSelectionOwnership: (preservePropagation?: boolean) => void;
  nextSegment: () => Promise<void>;
  previousSegment: () => Promise<void>;
  nextUntranslated: () => Promise<void>;
  nextTranslated: () => Promise<void>;
  previousUntranslated: () => Promise<void>;
  nextWithNote: () => Promise<void>;
  previousWithNote: () => Promise<void>;
  nextUniqueSegment: () => Promise<void>;
  
  // Editing actions
  setEditingTarget: (target: string) => void;
  saveSegment: () => Promise<boolean>;
  /** Re-read committed segments without disturbing an open draft. */
  refreshCommittedSegments: () => Promise<void>;
  /** Abandon a conflicted draft and take the committed text instead. */
  discardConflictedDraft: () => Promise<boolean>;
  confirmSegment: () => Promise<void>;
  copySourceToTarget: () => void;
  insertMatch: (target: string) => void;
  lockSegment: (locked: boolean) => Promise<void>;
  setSegmentStatus: (segmentId: string, status: SegmentStatus, owner?: Omit<SegmentIdentity, 'segmentId'>) => Promise<void>;
  cycleCase: () => void;
  insertAllMissingTags: () => void;
  
  // Propagation actions
  getIdenticalSegments: (segmentId: string, owner: Omit<SegmentIdentity, 'segmentId'>) => Segment[];
  propagateTranslation: (fromSegmentId: string, toSegmentIds: string[]) => Promise<PropagationResult>;
  /** Returns a validated terminal receipt when one was received; undefined never proves success. */
  undoLastPropagation: (expected?: UndoablePropagation) => Promise<BatchEditResponse | undefined>;
  batchPropagate: () => Promise<GridPropagationResult>;
  
  // Batch operations
  confirmAllSegments: () => Promise<{ confirmed: number; skipped: number; failed: number }>;
  clearAllTargets: () => Promise<{ cleared: number; skipped: number; failed: number }>;
  
  // Filter actions
  setFilterStatus: (status: SegmentStatusFilter) => void;
  setFilterMatchType: (matchType: MatchFilter) => void;
  setFilterQaIssues: (enabled: boolean) => void;
  setSearchQuery: (query: string) => void;
  loadQaResults: (projectId: string) => Promise<boolean>;
  
  // Undo/redo actions
  undo: () => void;
  redo: () => void;
  canUndo: () => boolean;
  canRedo: () => boolean;
  pushHistory: (previousValue: string, newValue: string) => void;
  
  // Navigation history actions
  historyBack: () => Promise<void>;
  historyForward: () => Promise<void>;
  canHistoryBack: () => boolean;
  canHistoryForward: () => boolean;
  
  // Bookmark actions
  toggleBookmark: (segmentId?: string, owner?: Omit<SegmentIdentity, 'segmentId'>) => void;
  isBookmarked: (segmentId: string, owner?: Omit<SegmentIdentity, 'segmentId'>) => boolean;
  nextBookmark: () => Promise<void>;
  previousBookmark: () => Promise<void>;
  clearAllBookmarks: () => void;
  
  // Utility
  clearError: () => void;
}

/**
 * Re-read the committed segments and fold them into the list without taking
 * the draft with them.
 *
 * `discard` is the translator answering a conflict: throw my draft away and
 * give me what is committed. Without it this is a read — it refuses to touch
 * an open draft, and if the committed row moved under one it records the
 * conflict rather than resolving it, because only the translator can say
 * which text is right.
 */
async function reconcileCommittedSegments(
  discard: boolean,
  set: (state: Partial<EditorState>) => void,
  get: () => EditorState,
): Promise<boolean> {
  const request = ++committedRefreshRequest;
  const project = useProjectStore.getState();
  if (!project.currentProject || project.isTransitioning || get().isLoading) return false;
  if (discard && !get().committedConflict) return false;

  const initial = get();
  const ownerToken = initial.selectionOwnerToken;
  const selectionToken = selectionRequestToken;
  // Discarding is destructive, so it additionally aborts if the translator
  // touched the draft while the read was in flight — they may have just
  // rescued the text this call is about to throw away.
  let draftMoved = false;
  const unsubscribeDraft = discard
    ? useEditorStore.subscribe(state => {
        if (!sameSegment(state.currentSegment, initial.currentSegment) ||
            state.editingTarget !== initial.editingTarget) draftMoved = true;
      })
    : () => {};

  const isCurrent = (): boolean =>
    request === committedRefreshRequest &&
    selectionToken === selectionRequestToken &&
    get().selectionOwnerToken === ownerToken &&
    !useProjectStore.getState().isTransitioning &&
    !draftMoved;

  try {
    const committedSegments = project.currentFile
      ? await segmentApi.listByFile(project.currentFile.id)
      : await segmentApi.listByProject(project.currentProject.id);
    if (!isCurrent()) return false;

    const state = get();
    const baseline = state.currentSegment;
    const committed = baseline
      ? committedSegments.find(segment => sameSegment(segment, baseline)) ?? null
      : null;
    // A draft conflicts once the row it was based on has moved or gone. The
    // revision alone would be enough against a well-behaved backend; the text
    // is compared too so an unchecked write from elsewhere is still caught.
    const conflict = discard
      ? null
      : state.isDirty && baseline &&
        (!committed || committed.revision !== baseline.revision || committed.target !== baseline.target)
        ? CONFLICT_MESSAGE
        : state.committedConflict;

    const keepDraft = !discard && (state.isDirty || !!conflict);
    const currentSegment = keepDraft ? baseline : committed;
    const filteredSegments = applyFilters(committedSegments, state.filterStatus,
      state.filterMatchType, state.filterQaIssues, state.segmentsWithQaIssues, state.searchQuery);
    set({
      segments: committedSegments,
      filteredSegments,
      currentSegment,
      currentSegmentIndex: currentSegment
        ? filteredSegments.findIndex(segment => sameSegment(segment, currentSegment))
        : -1,
      editingTarget: keepDraft ? state.editingTarget : committed?.target ?? '',
      isDirty: discard ? false : state.isDirty,
      committedConflict: conflict,
      error: discard ? null : conflict || state.error,
      segmentContext: state.segmentContext && currentSegment
        ? { ...state.segmentContext, current: currentSegment }
        : state.segmentContext,
    });
    return true;
  } catch (error) {
    // A conflict already on record outranks a transport failure: it is the
    // one the translator has to act on.
    if (isCurrent()) set({ error: get().committedConflict || errorText(error) });
    return false;
  } finally {
    unsubscribeDraft();
  }
}

export const useEditorStore = create<EditorState>()(
  devtools(
    (set, get) => ({
      // Initial state
      segments: [],
      currentSegmentIndex: 0,
      currentSegment: null,
      selectionGeneration: 0,
      selectionToken: 'selection-0',
      selectionOwnerToken: 'selection-0',
      segmentContext: null,
      segmentContextRequest: null,
      editingTarget: '',
      isDirty: false,
      isLoading: false,
      error: null,
      committedConflict: null,
      filterStatus: 'all',
      filterMatchType: 'all',
      filterQaIssues: false,
      searchQuery: '',
      filteredSegments: [],
      segmentsWithQaIssues: new Set<string>(),
      qaLoading: false,
      lastPropagation: null,
      pendingPropagationOperation: null,
      pendingGridPropagationOperation: null,
      pendingUndoOperation: null,
      undoStack: [],
      redoStack: [],
      navigationHistory: [],
      navigationHistoryIndex: -1,
      bookmarkedSegments: new Set<string>(),

      clearSelectionOwnership: (preservePropagation = false) => {
        // Cancel list/select/history continuations as part of teardown. The
        // generation alone protects editor publishers; this token also
        // prevents a late list response from repopulating a closed project.
        const selectionGeneration = invalidateSegmentOwnership();
        qaRequestToken += 1;
        set({
          currentSegment: null,
          segmentContext: null,
          segmentContextRequest: null,
          editingTarget: '',
          isDirty: false,
          segments: [],
          filteredSegments: [],
          currentSegmentIndex: 0,
          navigationHistory: [],
          navigationHistoryIndex: -1,
          segmentsWithQaIssues: new Set(),
          qaLoading: false,
          // File selection within one project must not invalidate a
          // project-wide propagation toast. Project teardown still uses the
          // default and clears the record.
          ...(preservePropagation ? {} : { lastPropagation: null }),
          selectionGeneration,
          selectionOwnerToken: get().selectionToken,
        });
        if (!preservePropagation) latestPropagationOperationToken = null;
      },

      refreshContext: async (segment, selectionGeneration) => {
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: segment.project_id,
          fileId: segment.file_id,
          segmentId: segment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContext: null, segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(segment.id, {
            notification: 'silent',
            context: { segmentId: segment.id },
          });
          const current = get().currentSegment;
          if (
            get().selectionGeneration === selectionGeneration &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === segment.project_id && useProjectStore.getState().currentFile?.id === segment.file_id)) &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
        } catch {
          if (
            get().selectionGeneration === selectionGeneration &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === segment.project_id && useProjectStore.getState().currentFile?.id === segment.file_id)) &&
            sameSegment(get().currentSegment, segment)
          ) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
      },

      // Load segments by file
      loadSegments: async (fileId) => {
        const activeProjectId = useProjectStore.getState().currentProject?.id;
        const selectionGeneration = invalidateSegmentOwnership();
        const loadToken = selectionRequestToken;
        const activeFile = useProjectStore.getState().currentFile;
        const activeFileId = activeFile?.id;
        if (!activeProjectId || !activeFile || activeFile.project_id !== activeProjectId || activeFileId !== fileId) {
          set({ currentSegment: null, editingTarget: '', isDirty: false, segmentContext: null, segmentContextRequest: null, segments: [], filteredSegments: [], currentSegmentIndex: 0, navigationHistory: [], navigationHistoryIndex: -1, segmentsWithQaIssues: new Set(), isLoading: false });
          return;
        }
        set({ isLoading: true, error: null, selectionGeneration, selectionOwnerToken: get().selectionToken, currentSegment: null, editingTarget: '', isDirty: false, segmentContext: null, segmentContextRequest: null, segments: [], filteredSegments: [], currentSegmentIndex: 0, navigationHistory: [], navigationHistoryIndex: -1, segmentsWithQaIssues: new Set() });
        try {
          const segments = await segmentApi.listByFile(fileId);
          const ownsLoad = loadToken === selectionRequestToken &&
            get().selectionGeneration === selectionGeneration &&
            useProjectStore.getState().currentProject?.id === activeProjectId &&
            useProjectStore.getState().currentFile?.id === activeFileId &&
            useProjectStore.getState().currentFile?.project_id === activeProjectId;
          if (!ownsLoad) return;
          if (
            segments.some(s => s.project_id !== activeProjectId || s.file_id !== fileId)
          ) {
            set({ isLoading: false });
            return;
          }
          const filtered = applyFilters(segments, 'all', 'all', false, new Set(), '');
          set({
            segments,
            filteredSegments: filtered,
            currentSegmentIndex: 0,
            currentSegment: filtered[0] || null,
            editingTarget: filtered[0]?.target || '',
            isDirty: false,
            isLoading: false,
          });
          
          // Load context for first segment
          if (filtered[0]) {
            const contextToken = ++contextRequestToken;
            const contextOwner = filtered[0];
            const contextRequest = {
              projectId: contextOwner.project_id,
              fileId: contextOwner.file_id,
              segmentId: contextOwner.id,
              token: `segment-context-${contextToken}`,
              status: 'pending' as const,
            };
            set({ segmentContextRequest: contextRequest });
            try {
              const context = await segmentApi.getWithContext(filtered[0].id, {
                notification: 'silent',
                context: { segmentId: filtered[0].id },
              });
              const current = get().currentSegment;
              if (
                loadToken === selectionRequestToken &&
                contextToken === contextRequestToken &&
                get().segmentContextRequest?.token === contextRequest.token &&
                useProjectStore.getState().currentProject?.id === contextOwner.project_id &&
                useProjectStore.getState().currentFile?.project_id === contextOwner.project_id &&
                useProjectStore.getState().currentFile?.id === contextOwner.file_id &&
                current?.project_id === contextOwner.project_id &&
                current.file_id === contextOwner.file_id &&
                current.id === contextOwner.id
              ) {
                set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
              }
            } catch {
              if (
                loadToken === selectionRequestToken &&
                contextToken === contextRequestToken &&
                get().segmentContextRequest?.token === contextRequest.token &&
                useProjectStore.getState().currentProject?.id === contextOwner.project_id &&
                useProjectStore.getState().currentFile?.project_id === contextOwner.project_id &&
                useProjectStore.getState().currentFile?.id === contextOwner.file_id &&
                sameSegment(get().currentSegment, contextOwner)
              ) {
                set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
              }
            }
          }
        } catch (error) {
          if (
            loadToken !== selectionRequestToken ||
            get().selectionGeneration !== selectionGeneration ||
            useProjectStore.getState().currentProject?.id !== activeProjectId ||
            useProjectStore.getState().currentFile?.id !== activeFileId ||
            useProjectStore.getState().currentFile?.project_id !== activeProjectId
          ) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to load segments',
            isLoading: false,
          });
        }
      },

      // Load segments by project
      loadProjectSegments: async (projectId) => {
        const selectionGeneration = invalidateSegmentOwnership();
        const loadToken = selectionRequestToken;
        if (useProjectStore.getState().currentProject?.id !== projectId || useProjectStore.getState().currentFile) {
          set({ segments: [], filteredSegments: [], currentSegment: null, editingTarget: '', isDirty: false, segmentContext: null, segmentContextRequest: null, isLoading: false, selectionGeneration, selectionOwnerToken: get().selectionToken });
          return;
        }
        set({ isLoading: true, error: null, selectionGeneration, selectionOwnerToken: get().selectionToken, currentSegment: null, editingTarget: '', isDirty: false, segmentContext: null, segmentContextRequest: null, segments: [], filteredSegments: [], currentSegmentIndex: 0, navigationHistory: [], navigationHistoryIndex: -1, segmentsWithQaIssues: new Set() });
        try {
          const segments = await segmentApi.listByProject(projectId);
          const ownsLoad = loadToken === selectionRequestToken &&
            get().selectionGeneration === selectionGeneration &&
            useProjectStore.getState().currentProject?.id === projectId &&
            !useProjectStore.getState().currentFile;
          if (!ownsLoad) return;
          if (segments.some(s => s.project_id !== projectId)) {
            set({ isLoading: false });
            return;
          }
          const filtered = applyFilters(segments, 'all', 'all', false, new Set(), '');
          set({
            segments,
            filteredSegments: filtered,
            currentSegmentIndex: 0,
            currentSegment: filtered[0] || null,
            editingTarget: filtered[0]?.target || '',
            isDirty: false,
            isLoading: false,
          });
          if (filtered[0]) {
            const contextToken = ++contextRequestToken;
            const contextOwner = filtered[0];
            const contextRequest = {
              projectId: contextOwner.project_id,
              fileId: contextOwner.file_id,
              segmentId: contextOwner.id,
              token: `segment-context-${contextToken}`,
              status: 'pending' as const,
            };
            set({ segmentContextRequest: contextRequest });
            try {
              const context = await segmentApi.getWithContext(contextOwner.id, {
                notification: 'silent',
                context: { segmentId: contextOwner.id },
              });
              const current = get().currentSegment;
              if (
                loadToken === selectionRequestToken &&
                contextToken === contextRequestToken &&
                get().segmentContextRequest?.token === contextRequest.token &&
                useProjectStore.getState().currentProject?.id === contextOwner.project_id &&
                (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === contextOwner.project_id && useProjectStore.getState().currentFile?.id === contextOwner.file_id)) &&
                current?.project_id === contextOwner.project_id &&
                current.file_id === contextOwner.file_id &&
                current.id === contextOwner.id
              ) {
                set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
              }
            } catch {
              if (
                loadToken === selectionRequestToken &&
                contextToken === contextRequestToken &&
                get().segmentContextRequest?.token === contextRequest.token &&
                useProjectStore.getState().currentProject?.id === contextOwner.project_id &&
                (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === contextOwner.project_id && useProjectStore.getState().currentFile?.id === contextOwner.file_id)) &&
                sameSegment(get().currentSegment, contextOwner)
              ) {
                set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
              }
            }
          }
        } catch (error) {
          if (
            loadToken !== selectionRequestToken ||
            get().selectionGeneration !== selectionGeneration ||
            useProjectStore.getState().currentProject?.id !== projectId
          ) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to load segments',
            isLoading: false,
          });
        }
      },

      awaitProjectMutations: async (projectId) => {
        const projectPrefix = `${projectId}\u0000`;
        const pending = Array.from(mutationTails.entries())
          .filter(([key]) => key.startsWith(projectPrefix))
          .map(([, promise]) => promise);
        await Promise.allSettled(pending);
      },

      reconcileProjectSegments: async (projectId, owner) => {
        if (useProjectStore.getState().currentProject?.id !== projectId) return false;
        const before = get();
        const currentIdentity = before.currentSegment ? compositeKey(before.currentSegment) : null;
        const expectedSelectionGeneration = owner?.selectionGeneration ?? before.selectionGeneration;
        try {
          const segments = await segmentApi.listByProject(projectId);
          const latestProject = useProjectStore.getState().currentProject;
          if (latestProject?.id !== projectId) return false;
          const latest = get();
          const latestProjectSession = useProjectStore.getState().getProjectSessionToken?.();
          if (expectedSelectionGeneration !== undefined && latest.selectionGeneration !== expectedSelectionGeneration) return false;
          if (owner?.sessionToken !== undefined && latestProjectSession !== undefined && latestProjectSession !== owner.sessionToken) return false;
          const filtered = applyFilters(segments, latest.filterStatus, latest.filterMatchType, latest.filterQaIssues, latest.segmentsWithQaIssues, latest.searchQuery);
          const current = currentIdentity ? segments.find(segment => compositeKey(segment) === currentIdentity) ?? null : null;
          // Read the live editor baseline after the await. A newer edit made
          // while the durable replacement was reconciling must remain the
          // user's draft; never restore the pre-await snapshot over it.
          const preserveDraft = Boolean(current && latest.isDirty && latest.editingTarget !== current.target);
          set({
            segments,
            filteredSegments: filtered,
            currentSegment: current,
            editingTarget: preserveDraft ? latest.editingTarget : current?.target ?? '',
            isDirty: preserveDraft,
          });
          return true;
        } catch {
          return false;
        }
      },

      // Select segment by index
      selectSegment: async (index) => {
        if (!canEditEditor()) return null;
        const { filteredSegments, isDirty, navigationHistory, currentSegment } = get();
        const selectionOwnerBeforeSave = get().selectionOwnerToken;
        const editingTargetBeforeSave = get().editingTarget;
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!activeProject || (activeFile && activeFile.project_id !== activeProject.id)) return null;

        if (index < 0 || index >= filteredSegments.length) return null;
        const segment = filteredSegments[index];
        if (!segment) return null;
        if (segment.project_id !== activeProject.id || (activeFile && (activeFile.project_id !== activeProject.id || segment.file_id !== activeFile.id))) return null;
        // Auto-save if dirty
        if (isDirty) {
          const saved = await get().saveSegment();
          if (!saved || !sameSegment(get().currentSegment, currentSegment) || get().selectionOwnerToken !== selectionOwnerBeforeSave || get().editingTarget !== editingTargetBeforeSave) return null;
        }
        // Filter/search changes can replace the visible list while the save is
        // pending. Re-resolve the requested composite row rather than applying
        // its stale numeric index to a new list.
        const latestSelection = get();
        // Always re-resolve by composite identity after the await. Aggregate
        // publishers can replace the visible list without advancing its
        // generation, so the original numeric index may now identify a
        // different row (or the requested row may no longer be visible).
        const resolvedIndex = latestSelection.filteredSegments.findIndex(candidate => sameSegment(candidate, segment));
        if (resolvedIndex < 0 || resolvedIndex >= latestSelection.filteredSegments.length) return null;
        const resolvedSegment = latestSelection.filteredSegments[resolvedIndex];
        if (!resolvedSegment) return null;
        const selectionGeneration = invalidateSegmentOwnership();
        const requestToken = selectionRequestToken;
        const invocationSelectionToken = get().selectionToken;
        set({ selectionGeneration, selectionOwnerToken: get().selectionToken, segmentContext: null, segmentContextRequest: null });
        
        // Push to navigation history (only if different from current)
        let newHistory = [...navigationHistory];
        const currentIdentity = currentSegment ? toIdentity(currentSegment) : null;
        if (currentIdentity && (newHistory.length === 0 || !sameHistoryEntry(newHistory[newHistory.length - 1], currentIdentity))) {
          // Add current position to history before moving
          newHistory.push(currentIdentity);
        }
        // Add the new position
        const nextIdentity = toIdentity(resolvedSegment);
        if (newHistory.length === 0 || !sameHistoryEntry(newHistory[newHistory.length - 1], nextIdentity)) {
          newHistory.push(nextIdentity);
        }
        // Trim history if too long
        if (newHistory.length > MAX_NAVIGATION_HISTORY) {
          newHistory = newHistory.slice(-MAX_NAVIGATION_HISTORY);
        }
        
        set({
          currentSegmentIndex: resolvedIndex,
          currentSegment: resolvedSegment,
          editingTarget: resolvedSegment.target,
          isDirty: false,
          segmentContext: null,
          segmentContextRequest: null,
          navigationHistory: newHistory,
          navigationHistoryIndex: -1, // Reset to latest
        });
        
        // Load context
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: resolvedSegment.project_id,
          fileId: resolvedSegment.file_id,
          segmentId: resolvedSegment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(resolvedSegment.id, {
            notification: 'silent',
            context: { segmentId: resolvedSegment.id },
          });
          const current = get().currentSegment;
          if (
            requestToken === selectionRequestToken &&
            contextToken === contextRequestToken &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === segment.project_id && useProjectStore.getState().currentFile?.id === segment.file_id)) &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) {
            set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
          }
        } catch {
          if (get().segmentContextRequest?.token === contextRequest.token) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
        return requestToken === selectionRequestToken && sameSegment(get().currentSegment, resolvedSegment)
          ? invocationSelectionToken
          : null;
      },

      // Select segment by ID
      selectSegmentById: async (id, owner) => {
        const { filteredSegments } = get();
        const activeProjectId = useProjectStore.getState().currentProject?.id;
        const activeFileId = useProjectStore.getState().currentFile?.id;
        const activeFile = useProjectStore.getState().currentFile;
        if (!owner || owner.projectId !== activeProjectId || (activeFileId && owner.fileId !== activeFileId) || (activeFile && activeFile.project_id !== activeProjectId)) return false;
        const index = filteredSegments.findIndex((s) =>
          s.id === id &&
          (!owner || (s.project_id === owner.projectId && s.file_id === owner.fileId)) &&
          s.project_id === activeProjectId &&
          (!activeFileId || s.file_id === activeFileId)
        );
        if (index === -1) return false;
        const selection = get().selectSegment(index);
        const invocationSelectionToken = await selection;
        if (!invocationSelectionToken) return false;
        const selected = get().currentSegment;
        return get().selectionToken === invocationSelectionToken &&
          Boolean(selected && selected.id === id && selected.project_id === owner.projectId && selected.file_id === owner.fileId);
      },

      // Navigate to next segment
      nextSegment: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        if (currentSegmentIndex < filteredSegments.length - 1) {
          await get().selectSegment(currentSegmentIndex + 1);
        }
      },

      // Navigate to previous segment
      previousSegment: async () => {
        const { currentSegmentIndex } = get();
        if (currentSegmentIndex > 0) {
          await get().selectSegment(currentSegmentIndex - 1);
        }
      },

      // Navigate to next untranslated segment
      nextUntranslated: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        const nextIndex = filteredSegments.findIndex(
          (s, i) => i > currentSegmentIndex && isUntranslated(s)
        );
        if (nextIndex !== -1) {
          await get().selectSegment(nextIndex);
        }
      },

      // Navigate to next translated segment (has content)
      nextTranslated: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        const nextIndex = filteredSegments.findIndex(
          (s, i) => i > currentSegmentIndex && s.target && s.target.trim() !== ''
        );
        if (nextIndex !== -1) {
          await get().selectSegment(nextIndex);
        }
      },

      // Navigate to previous untranslated segment
      previousUntranslated: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        // Search backwards from current position
        for (let i = currentSegmentIndex - 1; i >= 0; i--) {
          const candidate = filteredSegments[i];
          if (candidate && isUntranslated(candidate)) {
            await get().selectSegment(i);
            return;
          }
        }
      },

      // Navigate to next segment with notes
      nextWithNote: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        const nextIndex = filteredSegments.findIndex(
          (s, i) => i > currentSegmentIndex && s.notes && s.notes.length > 0
        );
        if (nextIndex !== -1) {
          await get().selectSegment(nextIndex);
        }
      },

      // Navigate to previous segment with notes
      previousWithNote: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        // Search backwards from current position
        for (let i = currentSegmentIndex - 1; i >= 0; i--) {
          const segment = filteredSegments[i];
          if (segment?.notes && segment.notes.length > 0) {
            await get().selectSegment(i);
            return;
          }
        }
      },

      // Navigate to next unique segment (first occurrence of repeated source)
      nextUniqueSegment: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        
        // Build a set of source texts we've seen before current position
        const seenSources = new Set<string>();
        for (let i = 0; i <= currentSegmentIndex; i++) {
          const seg = filteredSegments[i];
          if (seg) {
            seenSources.add(seg.source.toLowerCase().trim());
          }
        }
        
        // Find next segment whose source hasn't been seen yet
        for (let i = currentSegmentIndex + 1; i < filteredSegments.length; i++) {
          const seg = filteredSegments[i];
          if (seg) {
            const normalizedSource = seg.source.toLowerCase().trim();
            if (!seenSources.has(normalizedSource)) {
              await get().selectSegment(i);
              return;
            }
            seenSources.add(normalizedSource);
          }
        }
      },

      // Set editing target (called on every keystroke)
      setEditingTarget: (target) => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        if (currentSegment && !isActiveSegment(currentSegment)) return;
        set({
          editingTarget: target,
          isDirty: target !== currentSegment?.target,
        });
      },

      // Save current segment
      saveSegment: () => {
        if (!canSaveEditor()) return Promise.resolve(false);
        const { currentSegment, editingTarget, isDirty, selectionOwnerToken } = get();
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!currentSegment || !isDirty || activeProject?.id !== currentSegment.project_id || (activeFile && (activeFile.project_id !== activeProject.id || activeFile.id !== currentSegment.file_id))) return Promise.resolve(false);
        // A recorded conflict means the committed text is not what this draft
        // was based on. Writing now would silently overwrite whatever landed
        // there, so the translator has to resolve it first.
        if (get().committedConflict) {
          set({ error: get().committedConflict });
          return Promise.resolve(false);
        }
        const savedSegment = currentSegment;
        const savedTarget = editingTarget;
        const savedOwnerToken = selectionOwnerToken;
        const savedMutationKey = mutationKey(savedSegment, 'target');
        const savedMutationVersion = reserveMutation(savedMutationKey);
        queuedTargetBaselines.set(savedMutationKey, savedTarget);

        const runSave = async (): Promise<boolean> => {
          try {
          const newStatus: SegmentStatus = 'draft';

          // The revision this draft was based on. Presenting it is what
          // makes a concurrent commit a conflict rather than a silent
          // overwrite of whatever landed in the meantime.
          const acknowledged = await segmentApi.updateTarget(
            savedSegment.id,
            savedTarget,
            newStatus,
            { notification: 'interactive' },
            queuedRevision(savedMutationKey, savedSegment.revision),
          );
          if (acknowledged) acknowledgeRevision(savedMutationKey, savedSegment.revision, acknowledged.revision);
          // Only the fields this mutation owns. The acknowledged segment
          // also carries `locked` and `staged`, which belong to the 'locked'
          // mutation domain — publishing them here would let a save roll back
          // a lock that landed concurrently.
          const saved = {
            target: acknowledged?.target ?? savedTarget,
            status: acknowledged?.status ?? newStatus,
            ...(acknowledged ? { revision: acknowledged.revision } : {}),
          };

          // The native update succeeded even when navigation/filtering moved
          // the editor elsewhere. Never restore the old editor snapshot into
          // the new selection; the durable result remains successful.
          const latest = get();
          const latestSegment = latest.currentSegment;
          const publishesVersion = publishMutation(savedMutationKey, savedMutationVersion);
          // A filter/search replacement may advance generation while retaining
          // the exact editor segment. That segment still owns its persisted
          // baseline; only the live target decides whether dirty state clears.
          const ownsLineage = latest.selectionOwnerToken === savedOwnerToken;
          const ownsSelection = isActiveSegment(latestSegment) &&
            sameSegment(latestSegment, savedSegment) &&
            ownsLineage && publishesVersion;
          const sameCurrent = isActiveSegment(latestSegment) && sameSegment(latestSegment, savedSegment) && publishesVersion;
          const ownsEditor = ownsSelection && latest.editingTarget === savedTarget;
          // Always reconcile the durable response into canonical segment data,
          // even when navigation/filtering moved the editor elsewhere. The
          // current editor baseline is separate and is reclaimed only by the
          // exact unchanged logical selection lineage above.
          set((state) => ({
            isDirty: sameCurrent ? (ownsEditor ? false : latest.editingTarget !== savedTarget) : state.isDirty,
            segments: publishesVersion ? state.segments.map((s) =>
              sameSegment(s, savedSegment) ? { ...s, ...saved } : s
            ) : state.segments,
            filteredSegments: publishesVersion ? state.filteredSegments.map((s) =>
              sameSegment(s, savedSegment) ? { ...s, ...saved } : s
            ) : state.filteredSegments,
            currentSegment: sameCurrent && state.currentSegment
              ? { ...state.currentSegment, ...saved }
              : state.currentSegment,
          }));

          scheduleStatsRefresh();
          return true;
          } catch (error) {
          const latest = get();
          const latestSegment = latest.currentSegment;
          if (
            latestSegment?.id !== savedSegment.id ||
            latestSegment?.file_id !== savedSegment.file_id ||
            latestSegment?.project_id !== savedSegment.project_id ||
            !ownsMutation(savedMutationKey, savedMutationVersion) ||
            latest.selectionOwnerToken !== savedOwnerToken ||
            latest.editingTarget !== savedTarget
          ) return false;
          set({
            error: errorText(error),
            ...(error instanceof SegmentRevisionConflict ? { committedConflict: CONFLICT_MESSAGE } : {}),
          });
          return false;
          }
        };
        return enqueueMutation(savedMutationKey, runSave);
      },

      // Reconcile committed authority without replacing the editing buffer.
      refreshCommittedSegments: async () => {
        await reconcileCommittedSegments(false, set, get);
      },

      discardConflictedDraft: async () => canEditEditor() && reconcileCommittedSegments(true, set, get),

      // Confirm segment (mark as reviewed)
      confirmSegment: () => trackConfirmation(async () => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        if (!currentSegment) return;
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!activeProject || currentSegment.project_id !== activeProject.id || (activeFile && (activeFile.project_id !== activeProject.id || currentSegment.file_id !== activeFile.id))) return;
        const ownedSegment = currentSegment;
        const intendedTarget = get().editingTarget;
        const confirmSelectionToken = selectionRequestToken;
        const confirmSelectionOwnerToken = get().selectionOwnerToken;
        const confirmMutationKey = mutationKey(ownedSegment, 'target');
        let confirmMutationVersion: number | null = null;

        try {
          // First save if dirty
          if (get().isDirty) {
            const saved = await get().saveSegment();
            if (!saved) return;
          }
          // Filter/search replacement may advance the generation while
          // deliberately retaining this exact editor owner. Only a true
          // navigation (which changes selectionOwnerToken) cancels the
          // continuation.
          if (confirmSelectionOwnerToken !== get().selectionOwnerToken ||
            !sameSegment(get().currentSegment, ownedSegment) ||
            get().editingTarget !== intendedTarget) return;
          const confirmedTarget = intendedTarget;
          confirmMutationVersion = reserveMutation(confirmMutationKey);
          queuedTargetBaselines.set(confirmMutationKey, confirmedTarget);
          // Then confirm
          const revision = get().currentSegment!.revision;
          const acknowledged = await enqueueMutation(confirmMutationKey, () =>
            segmentApi.confirm(ownedSegment.id, { notification: 'interactive' },
              queuedRevision(confirmMutationKey, revision)));
          if (acknowledged && mutationTails.has(confirmMutationKey)) {
            acknowledgeRevision(confirmMutationKey, revision, acknowledged.revision);
          }
          const confirmed = { status: 'reviewed' as SegmentStatus,
            ...(acknowledged ? { revision: acknowledged.revision } : {}) };
          const latest = get();
          const publishesVersion = publishMutation(confirmMutationKey, confirmMutationVersion);
          const ownsCurrent = sameSegment(latest.currentSegment, ownedSegment);
          const ownsEditor = publishesVersion && ownsCurrent && latest.editingTarget === confirmedTarget;

          // Update local state
          set((state) => ({
            isDirty: publishesVersion && ownsCurrent
              ? (ownsEditor ? false : latest.editingTarget !== confirmedTarget)
              : state.isDirty,
            segments: publishesVersion ? state.segments.map((s) =>
              sameSegment(s, ownedSegment)
                ? { ...s, ...confirmed }
                : s
            ) : state.segments,
            filteredSegments: publishesVersion ? state.filteredSegments.map((s) =>
              sameSegment(s, ownedSegment)
                ? { ...s, ...confirmed }
                : s
            ) : state.filteredSegments,
            currentSegment: publishesVersion && ownsCurrent && state.currentSegment
              ? { ...state.currentSegment, target: confirmedTarget, ...confirmed }
              : state.currentSegment,
          }));

          // A durable confirmation may finish after the user deliberately
          // navigated away and back to this exact row. Reconcile that row,
          // but only the original continuous lineage may trigger auto-next;
          // otherwise a late confirmation would unexpectedly navigate again.
          const ownsOriginalLineage = confirmSelectionToken === selectionRequestToken &&
            confirmSelectionOwnerToken === get().selectionOwnerToken;
          if (!ownsEditor || !ownsOriginalLineage) return;

          scheduleStatsRefresh();

          // Move on: to the next untranslated segment when configured, else the
          // next segment; fall back to the next segment when none is left.
          const goToUntranslated =
            useSettingsStore.getState().settings.go_to_next_untranslated_after_confirm;
          const indexBefore = get().currentSegmentIndex;
          if (goToUntranslated) {
            await get().nextUntranslated();
          }
          if (get().currentSegmentIndex === indexBefore) {
            await get().nextSegment();
          }
        } catch (error) {
          if (confirmSelectionOwnerToken !== get().selectionOwnerToken ||
            !sameSegment(get().currentSegment, ownedSegment) ||
            get().editingTarget !== intendedTarget || confirmMutationVersion === null ||
            !ownsMutation(confirmMutationKey, confirmMutationVersion)) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to confirm segment',
            ...(error instanceof SegmentRevisionConflict ? { committedConflict: CONFLICT_MESSAGE } : {}),
          });
        }
      }),

      // Copy source to target
      copySourceToTarget: () => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        if (currentSegment && isActiveSegment(currentSegment)) {
          set({
            editingTarget: currentSegment.source,
            isDirty: true,
          });
        }
      },

      // Insert TM match into target
      insertMatch: (target) => {
        if (!canEditEditor()) return;
        const current = get().currentSegment;
        if (current && !isActiveSegment(current)) return;
        set({
          editingTarget: target,
          isDirty: true,
        });
      },

      // Cycle through case transformations: lower -> UPPER -> Title -> Sentence
      cycleCase: () => {
        if (!canEditEditor()) return;
        const { currentSegment, editingTarget } = get();
        if (!currentSegment || !isActiveSegment(currentSegment) || !editingTarget) return;
        
        const text = editingTarget;
        const isAllLower = text === text.toLowerCase();
        const isAllUpper = text === text.toUpperCase();
        const isTitleCase = text.split(/\s+/).every(word => {
          if (word.length === 0) return true;
          const firstChar = word.charAt(0);
          if (!firstChar) return true;
          return firstChar === firstChar.toUpperCase() && word.slice(1) === word.slice(1).toLowerCase();
        });
        
        let newText: string;
        
        if (isAllLower) {
          // lower -> UPPER
          newText = text.toUpperCase();
        } else if (isAllUpper) {
          // UPPER -> Title Case
          newText = text.toLowerCase().replace(/\b\w/g, c => c.toUpperCase());
        } else if (isTitleCase) {
          // Title -> Sentence case (capitalize first letter only)
          newText = text.toLowerCase().replace(/^\w/, c => c.toUpperCase());
        } else {
          // Any other -> lower
          newText = text.toLowerCase();
        }
        
        set({
          editingTarget: newText,
          isDirty: true,
        });
      },

      // Insert all missing tags at the end of target
      insertAllMissingTags: () => {
        if (!canEditEditor()) return;
        const { currentSegment, editingTarget } = get();
        if (!currentSegment || !isActiveSegment(currentSegment)) return;
        
        const missingTags = getMissingTags(currentSegment.source, editingTarget);
        if (missingTags.length === 0) return;
        
        const allTags = missingTags.map(t => t.content).join('');
        const newValue = editingTarget + allTags;
        
        set({
          editingTarget: newValue,
          isDirty: true,
        });
      },

      // Lock/unlock segment
      lockSegment: async (locked) => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        if (!currentSegment) return;
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!activeProject || currentSegment.project_id !== activeProject.id || (activeFile && (activeFile.project_id !== activeProject.id || currentSegment.file_id !== activeFile.id))) return;
        const ownedSegment = currentSegment;
        const lockSelectionToken = selectionRequestToken;
        const lockMutationKey = mutationKey(ownedSegment, 'locked');
        const lockMutationVersion = reserveMutation(lockMutationKey);

        try {
          await enqueueMutation(lockMutationKey, () => segmentApi.lock(ownedSegment.id, locked));
          const latest = get();
          const publishesVersion = publishMutation(lockMutationKey, lockMutationVersion);
          const ownsCurrent = sameSegment(latest.currentSegment, ownedSegment);
          set((state) => ({
            segments: publishesVersion ? state.segments.map((s) =>
              sameSegment(s, ownedSegment) ? { ...s, locked } : s
            ) : state.segments,
            filteredSegments: publishesVersion ? state.filteredSegments.map((s) =>
              sameSegment(s, ownedSegment) ? { ...s, locked } : s
            ) : state.filteredSegments,
            currentSegment: publishesVersion && ownsCurrent && state.currentSegment
              ? { ...state.currentSegment, locked }
              : state.currentSegment,
          }));
        } catch (error) {
          if (lockSelectionToken !== selectionRequestToken || !ownsMutation(lockMutationKey, lockMutationVersion) || !sameSegment(get().currentSegment, ownedSegment)) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to lock segment',
          });
        }
      },

      // Set segment status
      setSegmentStatus: async (segmentId, status, owner) => {
        if (!canEditEditor()) return;
        const { segments, currentSegment } = get();
        const activeProjectId = useProjectStore.getState().currentProject?.id;
        const activeFileId = useProjectStore.getState().currentFile?.id;
        const activeFile = useProjectStore.getState().currentFile;
        if (!owner || owner.projectId !== activeProjectId || (activeFileId && owner.fileId !== activeFileId)) return;
        if (!activeProjectId || (activeFile && activeFile.project_id !== activeProjectId)) return;
        const segment = currentSegment?.id === segmentId &&
          (!owner || (currentSegment.project_id === owner.projectId && currentSegment.file_id === owner.fileId))
          ? currentSegment
          : segments.find(s =>
            s.id === segmentId &&
            (!owner || (s.project_id === owner.projectId && s.file_id === owner.fileId)) &&
            s.project_id === activeProjectId &&
            (!activeFileId || s.file_id === activeFileId)
          );
        if (!segment) return;
        const ownedSegment = currentSegment && sameSegment(currentSegment, segment) ? currentSegment : null;
        const statusTarget = ownedSegment ? get().editingTarget : segment.target;
        const statusOwnerToken = get().selectionOwnerToken;
        const statusMutationKey = mutationKey(segment, 'target');
        const statusMutationVersion = reserveMutation(statusMutationKey);

        try {
          await enqueueMutation(statusMutationKey, () => {
            return segmentApi.updateTarget(segment.id, statusTarget, status);
          });
          const latest = get();
          const publishesVersion = publishMutation(statusMutationKey, statusMutationVersion);
          const ownsCurrent = Boolean(ownedSegment) && sameSegment(latest.currentSegment, ownedSegment);
          const ownsEditor = publishesVersion && ownsCurrent && latest.editingTarget === statusTarget && latest.selectionOwnerToken === statusOwnerToken;
          set((state) => ({
            isDirty: publishesVersion && ownsCurrent ? (ownsEditor ? false : latest.editingTarget !== statusTarget) : state.isDirty,
            segments: publishesVersion ? state.segments.map((s) =>
              sameSegment(s, segment) ? { ...s, target: statusTarget, status } : s
            ) : state.segments,
            filteredSegments: publishesVersion ? state.filteredSegments.map((s) =>
              sameSegment(s, segment) ? { ...s, target: statusTarget, status } : s
            ) : state.filteredSegments,
            currentSegment: publishesVersion && ownsCurrent && state.currentSegment
              ? { ...state.currentSegment, target: statusTarget, status }
              : state.currentSegment,
          }));
        } catch (error) {
          if (get().selectionOwnerToken !== statusOwnerToken ||
            !ownsMutation(statusMutationKey, statusMutationVersion) ||
            (ownedSegment && (!sameSegment(get().currentSegment, ownedSegment) || get().editingTarget !== statusTarget))) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to update segment status',
          });
        }
      },

      // Set filter status
      setFilterStatus: (status) => {
        const previousOwnerToken = get().selectionOwnerToken;
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, searchQuery, filterMatchType, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, status, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        const selectionOwnerToken = selection.currentSegment && currentSegment && sameSegment(selection.currentSegment, currentSegment)
          ? previousOwnerToken
          : get().selectionToken;
        set({
          filterStatus: status,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          selectionOwnerToken,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
      },

      // Set filter match type
      setFilterMatchType: (matchType) => {
        const previousOwnerToken = get().selectionOwnerToken;
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, filterStatus, searchQuery, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, matchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        const selectionOwnerToken = selection.currentSegment && currentSegment && sameSegment(selection.currentSegment, currentSegment)
          ? previousOwnerToken
          : get().selectionToken;
        set({
          filterMatchType: matchType,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          selectionOwnerToken,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
      },

      // Set search query
      setSearchQuery: (query) => {
        const previousOwnerToken = get().selectionOwnerToken;
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, query);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        const selectionOwnerToken = selection.currentSegment && currentSegment && sameSegment(selection.currentSegment, currentSegment)
          ? previousOwnerToken
          : get().selectionToken;
        set({
          searchQuery: query,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          selectionOwnerToken,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
      },

      // Set QA issues filter
      setFilterQaIssues: (enabled) => {
        const previousOwnerToken = get().selectionOwnerToken;
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, filterStatus, filterMatchType, segmentsWithQaIssues, searchQuery, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, enabled, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        const selectionOwnerToken = selection.currentSegment && currentSegment && sameSegment(selection.currentSegment, currentSegment)
          ? previousOwnerToken
          : get().selectionToken;
        set({
          filterQaIssues: enabled,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          selectionOwnerToken,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
      },

      // Load QA results for filtering
      loadQaResults: async (projectId) => {
        const requestToken = ++qaRequestToken;
        set({ qaLoading: true, segmentsWithQaIssues: new Set() });
        try {
          const result: BatchQaResult = await qaApi.runBatch(projectId);
          if (requestToken !== qaRequestToken || useProjectStore.getState().currentProject?.id !== projectId) return false;
          const issueIds = new Set<string>();
          for (const qaResult of result.results) {
            if (qaResult.issues && qaResult.issues.length > 0) {
              const candidates = get().segments.filter(segment => segment.id === qaResult.segment_id && segment.project_id === projectId);
              const activeFile = useProjectStore.getState().currentFile;
              const ownedCandidates = activeFile && activeFile.project_id === projectId
                ? candidates.filter(segment => segment.file_id === activeFile.id)
                : candidates;
              // A project-wide QA response carries only a segment id. Never
              // fan that bare id out to duplicate rows; only a unique loaded
              // composite can be safely associated with the result.
              if (ownedCandidates.length === 1) issueIds.add(compositeKey(ownedCandidates[0]!));
            }
          }
          set({ segmentsWithQaIssues: issueIds, qaLoading: false });
          return true;
        } catch (error) {
          console.error('Failed to load QA results:', error);
          if (requestToken === qaRequestToken && useProjectStore.getState().currentProject?.id === projectId) set({ qaLoading: false });
          return false;
        }
      },

      // Get identical segments (same source text)
      getIdenticalSegments: (segmentId, owner) => {
        const { segments, currentSegment } = get();
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!owner || owner.projectId !== activeProject?.id || (activeFile && (activeFile.project_id !== activeProject.id || owner.fileId !== activeFile.id))) return [];
        const sourceSegment = currentSegment?.id === segmentId &&
          currentSegment.project_id === owner.projectId &&
          currentSegment.file_id === owner.fileId &&
          isActiveSegment(currentSegment)
          ? currentSegment
          : segments.find(s => s.id === segmentId && s.project_id === owner.projectId && s.file_id === owner.fileId);
        if (!sourceSegment) return [];
        if (!activeProject || sourceSegment.project_id !== activeProject.id || (activeFile && (activeFile.project_id !== activeProject.id || sourceSegment.file_id !== activeFile.id))) return [];
        
        // Find all segments with identical source text (excluding the source segment itself)
        const normalizedSource = sourceSegment.source.toLowerCase().trim();
        return segments.filter(s =>
          !sameSegment(s, sourceSegment) &&
          s.project_id === sourceSegment.project_id &&
          (!activeFile || s.file_id === sourceSegment.file_id) &&
          s.source.toLowerCase().trim() === normalizedSource &&
          !s.locked
        );
      },

      // Propagate translation to identical segments
      propagateTranslation: async (fromSegmentId, toSegmentIds) => {
        const { segments, currentSegment } = get();
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        // An uncertain operation is already a fixed request. Reloaded rows are
        // not its inputs: they may be absent or have changed since dispatch.
        const retained = get().pendingPropagationOperation;
        const requestedIds = new Set(toSegmentIds);
        const retry = retained?.uncertain &&
          retained.request.project_id === activeProject?.id &&
          retained.request.intent.scope_file_id === (activeFile?.id ?? null) &&
          retained.sourceIdentity.segmentId === fromSegmentId &&
          requestedIds.size === retained.targetIdentities.length &&
          retained.targetIdentities.every(identity => requestedIds.has(identity.segmentId))
          ? retained : null;
        const sourceSegment = retry?.sourceSnapshot ?? (currentSegment?.id === fromSegmentId && isActiveSegment(currentSegment)
          ? currentSegment
          : segments.find(s => s.id === fromSegmentId && isActiveSegment(s)));

        if (!sourceSegment || !sourceSegment.target) {
          throw new Error('Source segment has no translation');
        }
        if (!activeProject || sourceSegment.project_id !== activeProject.id || (activeFile && (activeFile.project_id !== activeProject.id || sourceSegment.file_id !== activeFile.id))) {
          throw new Error('Source segment is not owned by the active file');
        }

        const translatedText = sourceSegment.target;
        const propagationSelectionToken = selectionRequestToken;
        const propagationOwnerToken = get().selectionOwnerToken;
        const propagationProjectSessionToken = useProjectStore.getState().getProjectSessionToken();
        let propagationOperationToken = latestPropagationOperationToken ?? 'propagation-not-dispatched';
        const targetIds = new Set(
          toSegmentIds.filter(targetId => segments.some(s =>
            s.id === targetId &&
            s.project_id === sourceSegment.project_id &&
            (!activeFile || s.file_id === sourceSegment.file_id)
          ))
        );
        const propagationTargets = retry?.targetSnapshots ?? Array.from(targetIds)
          .map(targetId => segments.find(s => s.id === targetId && s.project_id === sourceSegment.project_id && (!activeFile || s.file_id === sourceSegment.file_id)))
          .filter((target): target is Segment => Boolean(target));
        const scopeFileId = activeFile?.id ?? null;
        if (propagationTargets.length === 0) {
          return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
            propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
        }
        if (!canEditEditor() || !canSaveEditor() || !currentEditorNativeBinding()) {
          set({ error: 'Editor write authority is unavailable.' });
          return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
            propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
        }
        const sourceIdentity = toIdentity(sourceSegment);
        const targetIdentities = propagationTargets.map(toIdentity);
        const affectedKeys = [sourceSegment, ...propagationTargets].flatMap(segment => [
          mutationKey(segment, 'target'),
          mutationKey(segment, 'locked'),
        ]);
        const pendingGrid = get().pendingGridPropagationOperation;
        if (pendingGrid && overlapsMutationKeys(affectedKeys, pendingGrid.affectedKeys)) {
          set({ error: pendingGrid.phase === 'uncertain' ? UNCERTAIN_MUTATION_MESSAGE : PENDING_BATCH_MUTATION_MESSAGE });
          return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
            propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
        }
        const pendingUndo = get().pendingUndoOperation;
        if (pendingUndo && overlapsMutationKeys(affectedKeys, pendingUndo.affectedKeys)) {
          set({ error: PENDING_BATCH_MUTATION_MESSAGE });
          return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
            propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
        }
        const signature = JSON.stringify({
          projectId: sourceSegment.project_id,
          scopeFileId,
          sourceIdentity,
          targetIdentities,
        });
        const existingPending = get().pendingPropagationOperation;
        if (existingPending && (!existingPending.uncertain || existingPending.signature !== signature)) {
          set({ error: existingPending.uncertain ? UNCERTAIN_MUTATION_MESSAGE : PENDING_BATCH_MUTATION_MESSAGE });
          return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
            propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
        }
        if (existingPending) {
          propagationOperationToken = existingPending.operationToken;
        } else {
          propagationOperationToken = `propagation-${++nextMutationOperationToken}`;
          latestPropagationOperationToken = propagationOperationToken;
        }

        const predecessorDonorTarget = queuedTargetBaselines.get(mutationKey(sourceSegment, 'target')) ?? translatedText;
        const pending: PendingPropagationOperation = existingPending ?? {
          signature,
          sourceSnapshot: sourceSegment,
          targetSnapshots: propagationTargets,
          request: {
            operation_id: newOperationId(),
            project_id: sourceSegment.project_id,
            intent: {
              kind: 'propagation',
              source_segment_id: sourceSegment.id,
              source_expected_revision: sourceSegment.revision,
              scope_file_id: scopeFileId,
            },
            changes: propagationTargets.map(target => ({
              segment_id: target.id,
              expected_revision: target.revision,
              patch: {
                target: { set: predecessorDonorTarget },
                status: { set: 'draft' },
              },
            })),
          },
          affectedKeys,
          selectionToken: propagationSelectionToken,
          ownerToken: propagationOwnerToken,
          projectSessionToken: propagationProjectSessionToken,
          sourceIdentity,
          targetIdentities,
          operationToken: propagationOperationToken,
          uncertain: false,
        };
        set({ pendingPropagationOperation: existingPending ? { ...pending, uncertain: false } : pending });

        const targetMutationVersions = new Map<string, number>();
        for (const target of propagationTargets) {
          const targetKey = compositeKey(target);
          const targetMutationKey = mutationKey(target, 'target');
          targetMutationVersions.set(targetKey, reserveMutation(targetMutationKey));
          queuedTargetBaselines.set(targetMutationKey, predecessorDonorTarget);
        }

        return enqueueGroupedMutation(pending.affectedKeys, async () => {
          try {
            const projectState = useProjectStore.getState();
            const live = get();
            const liveSource = live.segments.find(segment =>
              segment.id === pending.sourceIdentity.segmentId &&
              segment.project_id === pending.sourceIdentity.projectId &&
              segment.file_id === pending.sourceIdentity.fileId);
            const liveTargets = pending.targetIdentities.map(identity => live.segments.find(segment =>
              segment.id === identity.segmentId && segment.project_id === identity.projectId && segment.file_id === identity.fileId));
            const stillAttached = propagationSelectionToken === selectionRequestToken &&
              propagationOwnerToken === live.selectionOwnerToken &&
              projectState.currentProject?.id === pending.request.project_id &&
              projectState.getProjectSessionToken() === propagationProjectSessionToken;
            const hasAuthority = canEditEditor() && canSaveEditor();
            const dispatchBinding = currentEditorNativeBinding();
            const donorTarget = existingPending
              ? (pending.request.changes[0]?.patch.target as { set?: string } | undefined)?.set ?? predecessorDonorTarget
              : predecessorDonorTarget;
            const invalidLiveRows = !existingPending && (!liveSource || liveTargets.some(target => !target) ||
              liveTargets.some(target => target!.locked || target!.source.toLowerCase().trim() !== liveSource.source.toLowerCase().trim()) ||
              (sameSegment(live.currentSegment, liveSource) && live.editingTarget !== donorTarget));
            if (!stillAttached || !hasAuthority || !dispatchBinding || invalidLiveRows) {
              if (get().pendingPropagationOperation?.request.operation_id === pending.request.operation_id) {
                set({
                  pendingPropagationOperation: existingPending ? { ...pending, uncertain: true } : null,
                  ...(stillAttached ? { error: hasAuthority && dispatchBinding
                    ? 'Propagation context changed before the durable operation started.'
                    : 'Editor write authority is unavailable.' } : {}),
                });
              }
              return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
                propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
            }

            if (!existingPending) {
              pending.request.intent.source_expected_revision = queuedRevision(
                mutationKey(liveSource!, 'target'), sourceSegment.revision);
              pending.request.changes.forEach((change, index) => {
                const target = propagationTargets[index]!;
                change.expected_revision = queuedRevision(mutationKey(target, 'target'), target.revision);
                change.patch = { target: { set: donorTarget }, status: { set: 'draft' } };
              });
            }

            let responseValue: unknown;
            try {
              responseValue = await batchEditApi.applySegmentBatch(pending.request, dispatchBinding);
            } catch (error) {
              if (error instanceof DurableBatchUnavailableError) {
                if (get().pendingPropagationOperation?.request.operation_id === pending.request.operation_id) {
                  set({
                    pendingPropagationOperation: existingPending ? { ...pending, uncertain: true } : null,
                    error: error.message,
                  });
                }
                return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
                  propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
              }
              const ownsError = propagationSelectionToken === selectionRequestToken &&
                propagationOwnerToken === get().selectionOwnerToken &&
                useProjectStore.getState().currentProject?.id === pending.request.project_id &&
                useProjectStore.getState().getProjectSessionToken() === propagationProjectSessionToken;
              if (get().pendingPropagationOperation?.request.operation_id === pending.request.operation_id) {
                set({
                  pendingPropagationOperation: { ...pending, uncertain: true },
                  ...(ownsError ? { error: `${errorText(error)} The durable result is uncertain; retry the same propagation.` } : {}),
                });
              }
              return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
                propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
            }

            const response = validateDirectBatchResponse(responseValue, pending.request);
            if (!response) throw new Error('The propagation response was malformed');
            if (get().pendingPropagationOperation?.request.operation_id === pending.request.operation_id) {
              set({ pendingPropagationOperation: null });
            }
            if ('conflict' in response.outcome || 'rejected' in response.outcome) {
              const message = 'conflict' in response.outcome
                ? `Propagation conflicted because segments changed: ${response.outcome.conflict.entity_ids.join(', ')}`
                : response.outcome.rejected.message;
              const ownsError = propagationSelectionToken === selectionRequestToken &&
                propagationOwnerToken === get().selectionOwnerToken &&
                useProjectStore.getState().currentProject?.id === pending.request.project_id &&
                useProjectStore.getState().getProjectSessionToken() === propagationProjectSessionToken;
              if (ownsError) set({ error: message });
              return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
                propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
            }

            const receipt: BatchEditReceipt = response.outcome.applied.value;
            const changesByComposite = new Map(receipt.changes.map((change, index) => [
              compositeKey(pending.targetSnapshots[index]!), change,
            ]));
            const publishedKeys = new Set<string>();
            const publicationProject = useProjectStore.getState();
            const ownsProject = publicationProject.currentProject?.id === pending.request.project_id &&
              publicationProject.getProjectSessionToken() === pending.projectSessionToken;
            const prepublication = get();
            for (const target of propagationTargets) {
              const change = changesByComposite.get(compositeKey(target));
              const version = targetMutationVersions.get(compositeKey(target));
              const current = prepublication.segments.find(segment => sameIdentity(segment, toIdentity(target)));
              if (!ownsProject || !change || version === undefined || !current || !segmentMatchesSnapshot(current, change.before)) continue;
              acknowledgeRevision(mutationKey(target, 'target'), change.before.revision, change.after.revision);
              if (publishMutation(mutationKey(target, 'target'), version)) publishedKeys.add(compositeKey(target));
            }
            const latest = get();
            const updatedSegments = ownsProject ? latest.segments.map(segment => {
              const change = changesByComposite.get(compositeKey(segment));
              return change && publishedKeys.has(compositeKey(segment)) &&
                pending.targetIdentities.some(identity => identity.projectId === segment.project_id && identity.fileId === segment.file_id && identity.segmentId === segment.id)
                ? mergeBatchSnapshot(segment, change) : segment;
            }) : latest.segments;
            const ownsSelection = ownsProject && pending.selectionToken === selectionRequestToken &&
              pending.ownerToken === latest.selectionOwnerToken;
            const currentChange = latest.currentSegment ? changesByComposite.get(compositeKey(latest.currentSegment)) : undefined;
            const currentIdentityOwned = Boolean(latest.currentSegment && currentChange &&
              publishedKeys.has(compositeKey(latest.currentSegment)) &&
              pending.targetIdentities.some(identity => identity.projectId === latest.currentSegment!.project_id && identity.fileId === latest.currentSegment!.file_id && identity.segmentId === latest.currentSegment!.id));
            const currentSegment = ownsSelection && currentIdentityOwned && latest.currentSegment && currentChange
              ? mergeBatchSnapshot(latest.currentSegment, currentChange) : latest.currentSegment;
            const ownsEditor = Boolean(ownsSelection && currentSegment && currentChange && currentIdentityOwned &&
              latest.editingTarget === currentChange.before.target);
            const translated = receipt.changes[0]?.after.target ?? donorTarget;
            const result: PropagationResult = {
              projectId: pending.request.project_id,
              fileId: pending.sourceIdentity.fileId,
              sourceSegmentId: pending.sourceIdentity.segmentId,
              targetSegmentIds: pending.targetIdentities.map(identity => identity.segmentId),
              targetIdentities: pending.targetIdentities,
              changedTargetIdentities: receipt.changes.flatMap((change, index) =>
                change.changed && pending.targetIdentities[index] ? [pending.targetIdentities[index]!] : []),
              receipt,
              translatedText: translated,
              count: receipt.changes.filter(change => change.changed).length,
              failed: 0,
              operationToken: propagationOperationToken,
              selectionOwnerToken: pending.ownerToken,
              projectSessionToken: pending.projectSessionToken,
              scopeFileId: pending.request.intent.scope_file_id,
              operationId: pending.request.operation_id,
            };
            const canPublishPropagationRecord = ownsSelection &&
              latestPropagationOperationToken === propagationOperationToken;
            const filters = get();
            set({
              segments: updatedSegments,
              filteredSegments: ownsProject ? applyFilters(updatedSegments, filters.filterStatus, filters.filterMatchType,
                filters.filterQaIssues, filters.segmentsWithQaIssues, filters.searchQuery) : filters.filteredSegments,
              ...(canPublishPropagationRecord ? { lastPropagation: result, error: null } : {}),
              currentSegment,
              editingTarget: ownsEditor ? currentChange!.after.target : latest.editingTarget,
              isDirty: ownsEditor ? false : latest.isDirty,
            });
            if (ownsProject) scheduleStatsRefresh();
            return result;
          } catch (error) {
            if (get().pendingPropagationOperation?.request.operation_id === pending.request.operation_id) {
              const ownsError = propagationSelectionToken === selectionRequestToken &&
                propagationOwnerToken === get().selectionOwnerToken &&
                useProjectStore.getState().currentProject?.id === pending.request.project_id &&
                useProjectStore.getState().getProjectSessionToken() === propagationProjectSessionToken;
              set({
                pendingPropagationOperation: { ...pending, uncertain: true },
                ...(ownsError ? { error: `${errorText(error)} The durable result is uncertain; retry the same propagation.` } : {}),
              });
            }
            return propagationFailure(sourceSegment, propagationTargets, propagationOperationToken,
              propagationOwnerToken, propagationProjectSessionToken, scopeFileId);
          }
        });
      },

      // Undo last propagation
      undoLastPropagation: async (expectedPropagation) => {
        const stateAtEntry = get();
        const retainedUndo = stateAtEntry.pendingUndoOperation;
        const expectedRetainedUndo = retainedUndo?.uncertain && expectedPropagation &&
          retainedUndo.originalOperationId === expectedPropagation.operationId &&
          (retainedUndo.propagation === expectedPropagation ||
            (retainedUndo.propagation.operationToken !== undefined &&
              retainedUndo.propagation.operationToken === expectedPropagation.operationToken));
        const lastPropagation = expectedRetainedUndo ? retainedUndo.propagation : stateAtEntry.lastPropagation;
        
        if (!lastPropagation) {
          throw new Error('No propagation to undo');
        }
        // A toast may outlive a newer propagation. Bind the action to the
        // exact completion record that created it instead of reading whatever
        // happens to be global when the user clicks Undo.
        if (expectedPropagation && lastPropagation !== expectedPropagation &&
          (expectedPropagation.operationToken === undefined ||
            lastPropagation.operationToken !== expectedPropagation.operationToken)) return;
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        // `undefined` is legacy (file-scoped); an explicit null is the
        // project-wide scope and must not collapse to the source file.
        const propagationScopeFileId = lastPropagation.scopeFileId === undefined
          ? ('fileId' in lastPropagation ? lastPropagation.fileId : null)
          : lastPropagation.scopeFileId;
        if (
          activeProject?.id !== lastPropagation.projectId ||
          (propagationScopeFileId === null
            ? Boolean(activeFile && activeFile.project_id !== lastPropagation.projectId)
            : !(activeFile && activeFile.project_id === lastPropagation.projectId && activeFile.id === propagationScopeFileId))
        ) return;
        if (!lastPropagation.operationId) {
          set({ error: 'This propagation has no durable operation ID and cannot be undone safely.' });
          return;
        }
        if (!canEditEditor() || !canSaveEditor() || !currentEditorNativeBinding()) {
          set({ error: 'Editor write authority is unavailable.' });
          return;
        }
        const undoInvocationSelectionToken = selectionRequestToken;
        const undoInvocationOwnerToken = get().selectionOwnerToken;
        const undoInvocationProjectSessionToken = useProjectStore.getState().getProjectSessionToken();
        const undoTargetIdentities = lastPropagation.targetIdentities ??
          ('targetSegmentIds' in lastPropagation ? lastPropagation.targetSegmentIds.map(segmentId => ({
            projectId: lastPropagation.projectId,
            fileId: lastPropagation.fileId,
            segmentId,
          })) : []);
        const undoTargets = undoTargetIdentities.map(identity =>
          get().segments.find(s => s.id === identity.segmentId && s.project_id === identity.projectId && s.file_id === identity.fileId) ??
          ({ id: identity.segmentId, project_id: identity.projectId, file_id: identity.fileId } as Segment)
        );
        const affectedKeys = undoTargets.flatMap(target => [mutationKey(target, 'target'), mutationKey(target, 'locked')]);
        const pendingGrid = get().pendingGridPropagationOperation;
        if (pendingGrid && overlapsMutationKeys(affectedKeys, pendingGrid.affectedKeys)) {
          set({ error: pendingGrid.phase === 'uncertain' ? UNCERTAIN_MUTATION_MESSAGE : PENDING_BATCH_MUTATION_MESSAGE });
          return;
        }
        const pendingPropagation = get().pendingPropagationOperation;
        if (pendingPropagation && overlapsMutationKeys(affectedKeys, pendingPropagation.affectedKeys)) {
          set({ error: PENDING_BATCH_MUTATION_MESSAGE });
          return;
        }
        const existingPending = get().pendingUndoOperation;
        if (existingPending && (!existingPending.uncertain || existingPending.originalOperationId !== lastPropagation.operationId)) {
          set({ error: existingPending.uncertain ? UNCERTAIN_MUTATION_MESSAGE : PENDING_BATCH_MUTATION_MESSAGE });
          return;
        }
        const pending: PendingUndoOperation = existingPending ?? {
          request: {
            operation_id: lastPropagation.undoOperationId ?? newOperationId(),
            project_id: lastPropagation.projectId,
            original_operation_id: lastPropagation.operationId,
          },
          propagation: lastPropagation,
          affectedKeys,
          originalOperationId: lastPropagation.operationId,
          uncertain: false,
          selectionToken: selectionRequestToken,
          ownerToken: get().selectionOwnerToken,
          projectSessionToken: useProjectStore.getState().getProjectSessionToken(),
        };
        set({ pendingUndoOperation: existingPending ? { ...pending, uncertain: false } : pending });
        const undoMutationVersions = new Map<string, number>();
        for (const target of undoTargets) {
          const targetKey = compositeKey(target);
          undoMutationVersions.set(targetKey, reserveMutation(mutationKey(target, 'target')));
        }

        return enqueueGroupedMutation(pending.affectedKeys, async () => {
          try {
            const invocationProject = useProjectStore.getState();
            const invocationFile = invocationProject.currentFile;
            const ownsScope = invocationProject.currentProject?.id === pending.request.project_id &&
              (propagationScopeFileId === null
                ? !invocationFile || invocationFile.project_id === pending.request.project_id
                : invocationFile?.project_id === pending.request.project_id && invocationFile.id === propagationScopeFileId);
            const stillAttached = ownsScope &&
              invocationProject.getProjectSessionToken() === undoInvocationProjectSessionToken &&
              undoInvocationSelectionToken === selectionRequestToken &&
              undoInvocationOwnerToken === get().selectionOwnerToken &&
              (Boolean(existingPending) || get().lastPropagation?.operationId === pending.originalOperationId);
            const hasAuthority = canEditEditor() && canSaveEditor();
            const dispatchBinding = currentEditorNativeBinding();
            if (!stillAttached || !hasAuthority || !dispatchBinding) {
              if (get().pendingUndoOperation?.request.operation_id === pending.request.operation_id) {
                set({
                  pendingUndoOperation: existingPending ? { ...pending, uncertain: true } : null,
                  ...(stillAttached ? { error: 'Editor write authority is unavailable.' } : {}),
                });
              }
              return;
            }
            const responseValue: unknown = await batchEditApi.undoSegmentBatch(pending.request, dispatchBinding);
            const changedCount = 'propagated' in lastPropagation ? lastPropagation.propagated : lastPropagation.count;
            const response = validateUndoBatchResponse(
              responseValue,
              pending.request,
              undoTargetIdentities,
              lastPropagation.changedTargetIdentities,
              changedCount,
              lastPropagation.receipt,
            );
            if (!response) throw new Error('The undo response was malformed');
            if (get().pendingUndoOperation?.request.operation_id === pending.request.operation_id) {
              set({ pendingUndoOperation: null });
            }
            if ('conflict' in response.outcome || 'rejected' in response.outcome) {
              const message = 'conflict' in response.outcome
                ? `Undo conflicted because segments changed: ${response.outcome.conflict.entity_ids.join(', ')}`
                : response.outcome.rejected.message;
              const ownsError = undoInvocationSelectionToken === selectionRequestToken &&
                undoInvocationOwnerToken === get().selectionOwnerToken &&
                useProjectStore.getState().currentProject?.id === pending.request.project_id &&
                useProjectStore.getState().getProjectSessionToken() === undoInvocationProjectSessionToken;
              if (ownsError && get().lastPropagation?.operationId === pending.originalOperationId) set({ error: message });
              return response;
            }
            const identityById = new Map(undoTargetIdentities.map(identity => [identity.segmentId, identity]));
            const changesByComposite = new Map<string, SegmentChangeReceipt>(response.outcome.applied.value.changes.flatMap(change => {
              const identity = identityById.get(change.segment_id);
              return identity ? [[`${identity.projectId}\u0000${identity.fileId}\u0000${identity.segmentId}`, change] as const] : [];
            }));
            const publishedKeys = new Set<string>();
            const projectState = useProjectStore.getState();
            const ownsProject = projectState.currentProject?.id === lastPropagation.projectId &&
              (lastPropagation.projectSessionToken === undefined || projectState.getProjectSessionToken() === lastPropagation.projectSessionToken);
            const prepublication = get();
            for (const target of undoTargets) {
              const change = changesByComposite.get(compositeKey(target));
              const version = undoMutationVersions.get(compositeKey(target));
              const current = prepublication.segments.find(segment => sameIdentity(segment, toIdentity(target)));
              if (!ownsProject || !change || version === undefined || !current || !segmentMatchesSnapshot(current, change.before)) continue;
              acknowledgeRevision(mutationKey(target, 'target'), change.before.revision, change.after.revision);
              if (publishMutation(mutationKey(target, 'target'), version)) publishedKeys.add(compositeKey(target));
            }
            const latest = get();
            const updatedSegments = ownsProject ? latest.segments.map(segment => {
              const change = changesByComposite.get(compositeKey(segment));
              return change && publishedKeys.has(compositeKey(segment)) && undoTargetIdentities.some(identity =>
                identity.projectId === segment.project_id && identity.fileId === segment.file_id && identity.segmentId === segment.id)
                ? mergeBatchSnapshot(segment, change) : segment;
            }) : latest.segments;
            const currentChange = latest.currentSegment ? changesByComposite.get(compositeKey(latest.currentSegment)) : undefined;
            const ownsSelection = ownsProject && pending.selectionToken === selectionRequestToken &&
              pending.ownerToken === latest.selectionOwnerToken &&
              pending.projectSessionToken === projectState.getProjectSessionToken();
            const currentOwned = Boolean(ownsSelection && latest.currentSegment && currentChange &&
              publishedKeys.has(compositeKey(latest.currentSegment)) && undoTargetIdentities.some(identity =>
                identity.projectId === latest.currentSegment!.project_id && identity.fileId === latest.currentSegment!.file_id && identity.segmentId === latest.currentSegment!.id));
            const currentSegment = currentOwned && latest.currentSegment && currentChange
              ? mergeBatchSnapshot(latest.currentSegment, currentChange) : latest.currentSegment;
            const ownsEditor = Boolean(currentOwned && currentChange && latest.editingTarget === currentChange.before.target);
            const filters = get();
            set({
              segments: updatedSegments,
              filteredSegments: ownsProject ? applyFilters(updatedSegments, filters.filterStatus, filters.filterMatchType,
                filters.filterQaIssues, filters.segmentsWithQaIssues, filters.searchQuery) : filters.filteredSegments,
              currentSegment,
              editingTarget: ownsEditor ? currentChange!.after.target : latest.editingTarget,
              isDirty: ownsEditor ? false : latest.isDirty,
              ...(get().lastPropagation?.operationId === pending.originalOperationId
                ? { lastPropagation: null, ...(ownsSelection ? { error: null } : {}) } : {}),
            });
            if (ownsProject) scheduleStatsRefresh();
            return response;
          } catch (error) {
            if (error instanceof DurableBatchUnavailableError) {
              if (get().pendingUndoOperation?.request.operation_id === pending.request.operation_id) {
                set({
                  pendingUndoOperation: existingPending ? { ...pending, uncertain: true } : null,
                  error: error.message,
                });
              }
              return;
            }
            if (get().pendingUndoOperation?.request.operation_id === pending.request.operation_id) {
              const ownsError = undoInvocationSelectionToken === selectionRequestToken &&
                undoInvocationOwnerToken === get().selectionOwnerToken &&
                useProjectStore.getState().currentProject?.id === pending.request.project_id &&
                useProjectStore.getState().getProjectSessionToken() === undoInvocationProjectSessionToken;
              set({
                pendingUndoOperation: { ...pending, uncertain: true },
                lastPropagation: get().lastPropagation?.operationId === pending.originalOperationId
                  ? { ...lastPropagation, undoOperationId: pending.request.operation_id } : get().lastPropagation,
                ...(ownsError ? { error: `${errorText(error)} The durable undo result is uncertain; retry Undo.` } : {}),
              });
            }
          }
        });
      },

      // Batch propagate all identical segments in the project
      batchPropagate: async () => {
        const projectState = useProjectStore.getState();
        const batchProjectId = projectState.currentProject?.id ?? '';
        const batchFile = projectState.currentFile;
        const scopeFileId = batchFile?.id ?? null;
        const retained = get().pendingGridPropagationOperation;
        const emptyResult = (
          outcome: GridPropagationOutcome,
          operationToken: string,
          skipped = 0,
          donors: SegmentIdentity[] = [],
          targets: SegmentIdentity[] = [],
        ): GridPropagationResult => ({
          projectId: batchProjectId,
          scopeFileId,
          operationId: null,
          donorIdentities: donors,
          targetIdentities: targets,
          propagated: 0,
          skipped,
          failed: targets.length,
          operationToken,
          selectionOwnerToken: get().selectionOwnerToken,
          projectSessionToken: projectState.getProjectSessionToken(),
          outcome,
        });

        if (retained && retained.phase !== 'uncertain') {
          return emptyResult({ kind: 'not_dispatched', reason: 'pending_operation', message: PENDING_BATCH_MUTATION_MESSAGE },
            retained.operationToken, retained.skipped, retained.donorIdentities, retained.targetIdentities);
        }
        const retry = retained?.phase === 'uncertain' && retained.request?.project_id === batchProjectId &&
          retained.scopeFileId === scopeFileId ? retained : null;
        if (retained && !retry) {
          return emptyResult({ kind: 'not_dispatched', reason: 'pending_operation', message: UNCERTAIN_MUTATION_MESSAGE },
            retained.operationToken, retained.skipped, retained.donorIdentities, retained.targetIdentities);
        }

        const batchSelectionToken = selectionRequestToken;
        const batchOwnerToken = get().selectionOwnerToken;
        const batchProjectSessionToken = projectState.getProjectSessionToken();
        let batchOperationToken = retry?.operationToken ?? latestPropagationOperationToken ?? 'propagation-not-dispatched';
        if (!batchProjectId || (batchFile && batchFile.project_id !== batchProjectId)) {
          return emptyResult({ kind: 'not_dispatched', reason: 'context_changed', message: 'Propagation context is unavailable.' }, batchOperationToken);
        }

        let pending = retry;
        if (!pending) {
          const activeSegments = get().segments.filter(segment => isActiveSegment(segment) &&
            segment.project_id === batchProjectId && (!scopeFileId || segment.file_id === scopeFileId));
          const sourceGroups = new Map<string, Segment[]>();
          for (const segment of activeSegments) {
            const normalizedSource = segment.source.trim().toLowerCase();
            const groupKey = `${segment.project_id}\u0000${scopeFileId ? segment.file_id : ''}\u0000${normalizedSource}`;
            const group = sourceGroups.get(groupKey);
            if (group) group.push(segment);
            else sourceGroups.set(groupKey, [segment]);
          }

          let skipped = 0;
          const groups: FrozenGridPropagationGroup[] = [];
          const allDonors: SegmentIdentity[] = [];
          for (const group of sourceGroups.values()) {
            if (group.length <= 1) continue;
            const donor = group.find(segment => !segment.locked && Boolean(segment.target));
            if (!donor) {
              skipped += group.length;
              continue;
            }
            const donorIdentity = toIdentity(donor);
            allDonors.push(donorIdentity);
            const donorTarget = queuedTargetBaselines.get(mutationKey(donor, 'target')) ?? donor.target;
            const targets: FrozenGridPropagationGroup['targets'] = [];
            for (const target of group) {
              if (sameSegment(target, donor)) continue;
              if (target.locked || target.target) {
                skipped += 1;
                continue;
              }
              targets.push({
                snapshot: target,
                identity: toIdentity(target),
                targetBaseline: queuedTargetBaselines.get(mutationKey(target, 'target')) ?? target.target,
              });
            }
            if (targets.length > 0) groups.push({ donorSnapshot: donor, donorIdentity, donorTarget, targets });
          }
          const targetIdentities = groups.flatMap(group => group.targets.map(target => target.identity));
          if (targetIdentities.length === 0) {
            return emptyResult({ kind: 'no_targets' }, batchOperationToken, skipped, allDonors, []);
          }
          if (!canEditEditor() || !canSaveEditor() || !currentEditorNativeBinding()) {
            const message = 'Editor write authority is unavailable.';
            set({ error: message });
            return emptyResult({ kind: 'not_dispatched', reason: 'authority', message }, batchOperationToken,
              skipped, groups.map(group => group.donorIdentity), targetIdentities);
          }
          const affectedSegments = groups.flatMap(group => [group.donorSnapshot, ...group.targets.map(target => target.snapshot)]);
          const affectedKeys = affectedSegments.flatMap(segment => [mutationKey(segment, 'target'), mutationKey(segment, 'locked')]);
          const pendingDirect = get().pendingPropagationOperation;
          const pendingUndo = get().pendingUndoOperation;
          if ((pendingDirect && overlapsMutationKeys(affectedKeys, pendingDirect.affectedKeys)) ||
            (pendingUndo && overlapsMutationKeys(affectedKeys, pendingUndo.affectedKeys))) {
            const message = PENDING_BATCH_MUTATION_MESSAGE;
            set({ error: message });
            return emptyResult({ kind: 'not_dispatched', reason: 'pending_operation', message }, batchOperationToken,
              skipped, groups.map(group => group.donorIdentity), targetIdentities);
          }
          batchOperationToken = `propagation-${++nextMutationOperationToken}`;
          latestPropagationOperationToken = batchOperationToken;
          pending = {
            signature: JSON.stringify({ projectId: batchProjectId, scopeFileId,
              donors: groups.map(group => group.donorIdentity), targets: targetIdentities }),
            operationId: newOperationId(),
            request: null,
            groups,
            donorIdentities: groups.map(group => group.donorIdentity),
            targetIdentities,
            affectedKeys,
            skipped,
            selectionToken: batchSelectionToken,
            ownerToken: batchOwnerToken,
            projectSessionToken: batchProjectSessionToken,
            scopeFileId,
            operationToken: batchOperationToken,
            phase: 'queued',
          };
          set({ pendingGridPropagationOperation: pending });
        } else {
          if (!canEditEditor() || !canSaveEditor() || !currentEditorNativeBinding()) {
            const message = 'Editor write authority is unavailable.';
            set({ error: message });
            return emptyResult({ kind: 'not_dispatched', reason: 'authority', message }, pending.operationToken,
              pending.skipped, pending.donorIdentities, pending.targetIdentities);
          }
          pending = {
            ...pending,
            selectionToken: batchSelectionToken,
            ownerToken: batchOwnerToken,
            projectSessionToken: batchProjectSessionToken,
            phase: 'queued',
          };
          set({ pendingGridPropagationOperation: pending });
        }
        const targetMutationVersions = new Map<string, number>();
        for (const group of pending.groups) {
          for (const target of group.targets) {
            const key = mutationKey(target.snapshot, 'target');
            targetMutationVersions.set(compositeKey(target.snapshot), reserveMutation(key));
            queuedTargetBaselines.set(key, group.donorTarget);
          }
        }
        const activePending = pending;
        return enqueueGroupedMutation(activePending.affectedKeys, async () => {
          const result = (outcome: GridPropagationOutcome, operationId: string | null, propagated: number, failed: number): GridPropagationResult => ({
            projectId: activePending.request?.project_id ?? batchProjectId,
            scopeFileId: activePending.scopeFileId,
            operationId,
            donorIdentities: activePending.donorIdentities,
            targetIdentities: activePending.targetIdentities,
            propagated,
            skipped: activePending.skipped,
            failed,
            operationToken: activePending.operationToken,
            selectionOwnerToken: activePending.ownerToken,
            projectSessionToken: activePending.projectSessionToken,
            outcome,
          });
          const ownsOriginalPublisher = () => {
            const currentProject = useProjectStore.getState();
            return activePending.selectionToken === selectionRequestToken &&
              activePending.ownerToken === get().selectionOwnerToken &&
              currentProject.currentProject?.id === batchProjectId &&
              currentProject.getProjectSessionToken() === activePending.projectSessionToken;
          };
          const clearOwnPending = () => {
            if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
              set({ pendingGridPropagationOperation: null });
            }
          };
          const notDispatched = (reason: 'authority' | 'context_changed', message: string): GridPropagationResult => {
            if (!retry) clearOwnPending();
            if (ownsOriginalPublisher()) set({ error: message });
            return result({ kind: 'not_dispatched', reason, message }, null, 0, activePending.targetIdentities.length);
          };

          let request = activePending.request;
          let dispatchBinding: NativeWindowHostBinding | null = null;
          if (!retry) {
            const currentProject = useProjectStore.getState();
            const live = get();
            const ownsContext = activePending.selectionToken === selectionRequestToken &&
              activePending.ownerToken === live.selectionOwnerToken &&
              currentProject.currentProject?.id === batchProjectId &&
              currentProject.getProjectSessionToken() === activePending.projectSessionToken &&
              (activePending.scopeFileId === null
                ? currentProject.currentFile === null
                : currentProject.currentFile?.project_id === batchProjectId && currentProject.currentFile.id === activePending.scopeFileId);
            if (!ownsContext) return notDispatched('context_changed', 'Propagation context changed before the durable operation started.');
            if (!canEditEditor() || !canSaveEditor()) return notDispatched('authority', 'Editor write authority is unavailable.');

            const wireGroups: GridPropagationRequest['groups'] = [];
            let rowsValid = true;
            for (const group of activePending.groups) {
              const donor = live.segments.find(segment => sameIdentity(segment, group.donorIdentity));
              const donorRevision = queuedRevision(mutationKey(group.donorSnapshot, 'target'), group.donorSnapshot.revision);
              const normalizedSource = group.donorSnapshot.source.trim().toLowerCase();
              if (!donor || donor.source !== group.donorSnapshot.source || donor.source.trim().toLowerCase() !== normalizedSource ||
                donor.locked || !group.donorTarget || donor.target !== group.donorTarget || donor.revision !== donorRevision ||
                (sameSegment(live.currentSegment, donor) && live.editingTarget !== group.donorTarget)) {
                rowsValid = false;
                break;
              }
              const wireTargets: GridPropagationRequest['groups'][number]['targets'] = [];
              for (const frozenTarget of group.targets) {
                const target = live.segments.find(segment => sameIdentity(segment, frozenTarget.identity));
                const targetRevision = queuedRevision(mutationKey(frozenTarget.snapshot, 'target'), frozenTarget.snapshot.revision);
                if (!target || target.locked || target.source.trim().toLowerCase() !== normalizedSource ||
                  target.target !== frozenTarget.targetBaseline || target.target !== '' || target.revision !== targetRevision) {
                  rowsValid = false;
                  break;
                }
                wireTargets.push({ file_id: target.file_id, segment_id: target.id, expected_revision: targetRevision });
              }
              if (!rowsValid) break;
              wireGroups.push({
                donor_file_id: donor.file_id,
                donor_segment_id: donor.id,
                donor_expected_revision: donorRevision,
                donor_expected_source: group.donorSnapshot.source,
                targets: wireTargets,
              });
            }
            if (!rowsValid) return notDispatched('context_changed', 'Propagation rows changed before the durable operation started.');
            dispatchBinding = currentEditorNativeBinding();
            if (!dispatchBinding) return notDispatched('authority', 'Editor write authority is unavailable.');
            request = {
              operation_id: activePending.operationId,
              project_id: batchProjectId,
              scope_file_id: activePending.scopeFileId,
              groups: wireGroups,
            };
            const dispatching: PendingGridPropagationOperation = { ...activePending, request, phase: 'dispatching' };
            if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
              set({ pendingGridPropagationOperation: dispatching });
            }
          } else {
            const currentProject = useProjectStore.getState();
            const currentFile = currentProject.currentFile;
            const requestedProjectId = request?.project_id;
            const ownsScope = Boolean(requestedProjectId) && currentProject.currentProject?.id === requestedProjectId &&
              (activePending.scopeFileId === null
                ? currentFile === null
                : Boolean(currentFile && currentFile.project_id === requestedProjectId && currentFile.id === activePending.scopeFileId));
            const ownsAttempt = ownsScope && activePending.selectionToken === selectionRequestToken &&
              activePending.ownerToken === get().selectionOwnerToken &&
              currentProject.getProjectSessionToken() === activePending.projectSessionToken;
            if (!ownsAttempt) {
              if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
                set({ pendingGridPropagationOperation: { ...activePending, phase: 'uncertain' } });
              }
              return result({ kind: 'not_dispatched', reason: 'context_changed', message: 'Propagation context is unavailable.' },
                null, 0, activePending.targetIdentities.length);
            }
            if (!canEditEditor() || !canSaveEditor()) {
              if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
                set({ pendingGridPropagationOperation: { ...activePending, phase: 'uncertain' } });
              }
              return result({ kind: 'not_dispatched', reason: 'authority', message: 'Editor write authority is unavailable.' },
                null, 0, activePending.targetIdentities.length);
            }
            dispatchBinding = currentEditorNativeBinding();
            if (!dispatchBinding) {
              if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
                set({ pendingGridPropagationOperation: { ...activePending, phase: 'uncertain' } });
              }
              return result({ kind: 'not_dispatched', reason: 'authority', message: 'Editor write authority is unavailable.' },
                null, 0, activePending.targetIdentities.length);
            }
            if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
              set({ pendingGridPropagationOperation: { ...activePending, phase: 'dispatching' } });
            }
          }

          if (!request || !dispatchBinding) return notDispatched('context_changed', 'Propagation request was not ready.');
          let responseValue: unknown;
          try {
            responseValue = await batchEditApi.applyGridPropagation(request, dispatchBinding);
          } catch (error) {
            const message = `${errorText(error)} The durable result is uncertain; retry the same propagation.`;
            if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
              set({ pendingGridPropagationOperation: { ...activePending, request, phase: 'uncertain' },
                ...(ownsOriginalPublisher() ? { error: message } : {}) });
            }
            return result({ kind: 'uncertain', message }, request.operation_id, 0, activePending.targetIdentities.length);
          }

          const flattenedTargets = activePending.groups.flatMap(group => group.targets);
          const response = validateGridBatchResponse(responseValue, request, activePending.groups);
          if (!response) {
            const message = 'The propagation response was malformed; retry the same durable operation.';
            if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
              set({ pendingGridPropagationOperation: { ...activePending, request, phase: 'uncertain' },
                ...(ownsOriginalPublisher() ? { error: message } : {}) });
            }
            return result({ kind: 'uncertain', message }, request.operation_id, 0, activePending.targetIdentities.length);
          }

          clearOwnPending();
          if ('conflict' in response.outcome) {
            const message = `Propagation conflicted because segments changed: ${response.outcome.conflict.entity_ids.join(', ')}`;
            if (ownsOriginalPublisher()) set({ error: message });
            return result({ kind: 'conflict', entityIds: response.outcome.conflict.entity_ids }, request.operation_id, 0,
              activePending.targetIdentities.length);
          }
          if ('rejected' in response.outcome) {
            if (ownsOriginalPublisher()) set({ error: response.outcome.rejected.message });
            return result({ kind: 'rejected', code: response.outcome.rejected.code, message: response.outcome.rejected.message },
              request.operation_id, 0, activePending.targetIdentities.length);
          }

          const changesByComposite = new Map<string, SegmentChangeReceipt>();
          const publishedKeys = new Set<string>();
          const publicationProject = useProjectStore.getState();
          const ownsProject = publicationProject.currentProject?.id === request.project_id &&
            publicationProject.getProjectSessionToken() === activePending.projectSessionToken;
          const prepublication = get();
          response.outcome.applied.value.changes.forEach((change, index) => {
            const frozenTarget = flattenedTargets[index]!;
            const key = `${frozenTarget.identity.projectId}\u0000${frozenTarget.identity.fileId}\u0000${frozenTarget.identity.segmentId}`;
            changesByComposite.set(key, change);
            const current = prepublication.segments.find(segment => sameIdentity(segment, frozenTarget.identity));
            if (!ownsProject || !current || !segmentMatchesSnapshot(current, change.before)) return;
            acknowledgeRevision(mutationKey(frozenTarget.snapshot, 'target'), change.before.revision, change.after.revision);
            const version = targetMutationVersions.get(compositeKey(frozenTarget.snapshot));
            if (version !== undefined && publishMutation(mutationKey(frozenTarget.snapshot, 'target'), version)) publishedKeys.add(key);
          });
          const latest = get();
          const updatedSegments = ownsProject ? latest.segments.map(segment => {
            const key = compositeKey(segment);
            const change = changesByComposite.get(key);
            return change && publishedKeys.has(key) ? mergeBatchSnapshot(segment, change) : segment;
          }) : latest.segments;
          const currentKey = latest.currentSegment ? compositeKey(latest.currentSegment) : null;
          const currentChange = currentKey ? changesByComposite.get(currentKey) : undefined;
          const ownsSelection = ownsProject && activePending.selectionToken === selectionRequestToken &&
            activePending.ownerToken === latest.selectionOwnerToken;
          const currentOwned = Boolean(ownsSelection && currentKey && currentChange && publishedKeys.has(currentKey));
          const currentSegment = currentOwned && latest.currentSegment && currentChange
            ? mergeBatchSnapshot(latest.currentSegment, currentChange) : latest.currentSegment;
          const ownsEditor = Boolean(currentOwned && currentChange && latest.editingTarget === currentChange.before.target);
          const appliedResult = result({ kind: 'applied' }, request.operation_id,
            response.outcome.applied.value.changes.filter(change => change.changed).length, 0);
          appliedResult.changedTargetIdentities = response.outcome.applied.value.changes.flatMap((change, index) =>
            change.changed && activePending.targetIdentities[index] ? [activePending.targetIdentities[index]!] : []);
          appliedResult.receipt = response.outcome.applied.value;
          const canPublishPropagationRecord = ownsSelection && latestPropagationOperationToken === activePending.operationToken;
          const filters = get();
          set({
            segments: updatedSegments,
            filteredSegments: ownsProject ? applyFilters(updatedSegments, filters.filterStatus, filters.filterMatchType,
              filters.filterQaIssues, filters.segmentsWithQaIssues, filters.searchQuery) : filters.filteredSegments,
            currentSegment,
            editingTarget: ownsEditor ? currentChange!.after.target : latest.editingTarget,
            isDirty: ownsEditor ? false : latest.isDirty,
            ...(canPublishPropagationRecord ? { lastPropagation: appliedResult, error: null } : {}),
          });
          if (ownsProject) scheduleStatsRefresh();
          return appliedResult;
        });
      },

      // Confirm all segments with translations
      confirmAllSegments: async () => {
        const initial = get();
        const confirmAllSelectionToken = selectionRequestToken;
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        const confirmAllProjectId = activeProject?.id;
        const confirmAllFileId = activeFile?.id;
        if (!activeProject || (activeFile && activeFile.project_id !== activeProject.id)) {
          return { confirmed: 0, skipped: 0, failed: 0 };
        }

        // Confirming a dirty current row is a save-then-confirm operation. Do
        // this before taking the batch snapshot so a canonical empty target is
        // not mistaken for an untranslated row and skipped entirely.
        if (initial.currentSegment && initial.isDirty) {
          const saved = await get().saveSegment();
          if (!saved) return { confirmed: 0, skipped: 0, failed: 1 };
        }

        const { segments, selectionOwnerToken } = get();
        
        // Find all segments that have translations and are not already reviewed/approved
        const segmentsToConfirm = segments.filter(s => isActiveSegment(s) &&
          s.project_id === confirmAllProjectId &&
          (!confirmAllFileId || s.file_id === confirmAllFileId) &&
          s.target && 
          s.target.trim() !== '' &&
          !s.locked &&
          s.status !== 'reviewed' &&
          s.status !== 'approved'
        );
        
        let confirmed = 0;
        let failed = 0;
        let skipped = 0;
        const errors: string[] = [];
        const publisherErrors: string[] = [];
        const confirmedKeys = new Set<string>();
        const confirmMutationVersions = new Map<string, number>();
        for (const segment of segmentsToConfirm) {
          const targetKey = compositeKey(segment);
          const targetMutationKey = mutationKey(segment, 'target');
          confirmMutationVersions.set(targetKey, reserveMutation(targetMutationKey));
          queuedTargetBaselines.set(targetMutationKey, segment.target);
        }
        for (const segment of segmentsToConfirm) {
          const targetKey = compositeKey(segment);
          const targetVersion = confirmMutationVersions.get(targetKey)!;
          if (!ownsMutation(mutationKey(segment, 'target'), targetVersion)) continue;
          try {
            await enqueueMutation(mutationKey(segment, 'target'), () => segmentApi.confirm(segment.id, {
              notification: 'silent',
              operation: 'segment-batch-confirm',
              context: { segmentId: segment.id },
            }));
            if (publishMutation(mutationKey(segment, 'target'), targetVersion)) confirmedKeys.add(targetKey);
            confirmed++;
          } catch (err) {
            failed++;
            const message = `Failed to confirm segment ${segment.segment_number + 1}: ${errorText(err)}`;
            errors.push(message);
            if (ownsMutation(mutationKey(segment, 'target'), targetVersion)) publisherErrors.push(message);
            skipped++;
          }
        }
        
        const ownsConfirmAllPublisher = confirmAllSelectionToken === selectionRequestToken &&
          selectionOwnerToken === get().selectionOwnerToken &&
          useProjectStore.getState().currentProject?.id === confirmAllProjectId &&
          (!useProjectStore.getState().currentFile ||
            (useProjectStore.getState().currentFile?.project_id === confirmAllProjectId &&
              useProjectStore.getState().currentFile?.id === confirmAllFileId));
        if (publisherErrors.length > 0 && ownsConfirmAllPublisher) {
          set({ error: publisherErrors.slice(0, 5).join('; ') + (publisherErrors.length > 5 ? ` and ${publisherErrors.length - 5} more...` : '') });
        }
        
        // Update local state
        const latest = get();
        const currentConfirmKey = latest.currentSegment ? compositeKey(latest.currentSegment) : null;
        const currentConfirmVersion = currentConfirmKey ? confirmMutationVersions.get(currentConfirmKey) : undefined;
        const currentWasConfirmed = Boolean(currentConfirmKey && currentConfirmVersion !== undefined && confirmedKeys.has(currentConfirmKey) && mutationVersionStillLatest(mutationKey(latest.currentSegment!, 'target'), currentConfirmVersion));
        const updatedSegments = latest.segments.map(s => {
          const key = compositeKey(s);
          const targetVersion = confirmMutationVersions.get(key);
          if (confirmedKeys.has(key) && targetVersion !== undefined && mutationVersionStillLatest(mutationKey(s, 'target'), targetVersion)) {
            return { ...s, status: 'reviewed' as SegmentStatus };
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, latest.filterStatus, latest.filterMatchType, latest.filterQaIssues, latest.segmentsWithQaIssues, latest.searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          // A later draft save may have reserved this target mutation and then
          // failed.  The completed confirm is still the durable baseline; keep
          // it on the current row while preserving the newer live draft.
          isDirty: currentWasConfirmed && latest.currentSegment
            ? latest.editingTarget !== latest.currentSegment.target
            : latest.isDirty,
          currentSegment: currentWasConfirmed && latest.currentSegment
            ? { ...latest.currentSegment, status: 'reviewed' as SegmentStatus }
            : latest.currentSegment,
        });
        
        return { confirmed, skipped, failed };
      },

      // Clear all targets (reset to empty)
      clearAllTargets: async () => {
        const { segments, currentSegment, editingTarget, isDirty } = get();
        const intendedTarget = currentSegment ? editingTarget : '';
        const clearOwnerToken = get().selectionOwnerToken;
        const clearActiveProject = useProjectStore.getState().currentProject;
        const clearActiveFile = useProjectStore.getState().currentFile;
        const clearProjectId = clearActiveProject?.id;
        const clearFileId = clearActiveFile?.id;
        if (!clearActiveProject || (clearActiveFile && clearActiveFile.project_id !== clearProjectId)) {
          return { cleared: 0, skipped: 0, failed: 0 };
        }

        // Find all segments that have translations and are not locked
        // Include a dirty current draft even when its canonical row still has
        // the previous persisted target: a save→clear sequence must clear the
        // value after the queued save completes.
        const segmentsToClear = segments
          // Candidate selection is based on the persisted canonical target.
          // A live empty draft must not hide a row that still needs clearing.
          .filter(segment => segment.project_id === clearProjectId && (!clearFileId || segment.file_id === clearFileId) &&
            isActiveSegment(segment) && !segment.locked &&
            (segment.target.trim() !== '' ||
              Boolean(queuedTargetBaselines.get(mutationKey(segment, 'target'))?.trim()) ||
              (sameSegment(segment, currentSegment) && isDirty && intendedTarget.trim() !== '')))
          .map(s => sameSegment(s, currentSegment) && isDirty ? { ...s, target: intendedTarget } : s);
        
        let cleared = 0;
        let failed = 0;
        let skipped = 0;
        const errors: string[] = [];
        const publisherErrors: string[] = [];
        const clearedKeys = new Set<string>();
        const clearMutationVersions = new Map<string, number>();
        const clearTargetSnapshots = new Map(segmentsToClear.map(segment => [compositeKey(segment), segment.target]));
        for (const segment of segmentsToClear) {
          const targetKey = compositeKey(segment);
          const targetMutationKey = mutationKey(segment, 'target');
          clearMutationVersions.set(targetKey, reserveMutation(targetMutationKey));
        }
        for (const segment of segmentsToClear) {
          const targetKey = compositeKey(segment);
          const targetVersion = clearMutationVersions.get(targetKey)!;
          if (!ownsMutation(mutationKey(segment, 'target'), targetVersion)) continue;
          try {
            const canonical = segments.find(candidate => sameSegment(candidate, segment));
            // A dirty draft may already have a save queued on this key. In
            // that case the canonical snapshot is still empty, but the clear
            // must enqueue a real empty write behind the save rather than a
            // no-op that leaves the just-persisted draft translated.
            const eventualTarget = queuedTargetBaselines.get(mutationKey(segment, 'target')) ?? canonical?.target ?? segment.target;
            const clearAfterPendingSave = canonical?.target.trim() === '' && eventualTarget.trim() !== '';
            queuedTargetBaselines.set(mutationKey(segment, 'target'), '');
            if (canonical?.target.trim() !== '' || clearAfterPendingSave) {
              await enqueueMutation(mutationKey(segment, 'target'), () => segmentApi.updateTarget(segment.id, '', EMPTY_TARGET_STATUS, {
                notification: 'silent',
                operation: 'segment-batch-clear',
                context: { segmentId: segment.id },
              }));
            } else {
              // The backend is already empty; serialize the local reset through
              // the same mutation tail so a concurrently queued save wins.
              await enqueueMutation(mutationKey(segment, 'target'), () => Promise.resolve());
            }
            if (publishMutation(mutationKey(segment, 'target'), targetVersion)) clearedKeys.add(targetKey);
            cleared++;
          } catch (err) {
            failed++;
            const message = `Failed to clear segment ${segment.segment_number + 1}: ${errorText(err)}`;
            errors.push(message);
            if (ownsMutation(mutationKey(segment, 'target'), targetVersion)) publisherErrors.push(message);
            skipped++;
          }
        }
        
        const ownsClearPublisher = clearOwnerToken === get().selectionOwnerToken &&
          useProjectStore.getState().currentProject?.id === clearProjectId &&
          (!useProjectStore.getState().currentFile ||
            (useProjectStore.getState().currentFile?.project_id === clearProjectId &&
              useProjectStore.getState().currentFile?.id === clearFileId));
        if (publisherErrors.length > 0 && ownsClearPublisher) {
          set({ error: publisherErrors.slice(0, 5).join('; ') + (publisherErrors.length > 5 ? ` and ${publisherErrors.length - 5} more...` : '') });
        }
        
        // Update local state
        const latest = get();
        const currentClearKey = latest.currentSegment ? compositeKey(latest.currentSegment) : null;
        const currentClearVersion = currentClearKey ? clearMutationVersions.get(currentClearKey) : undefined;
        const currentWasCleared = Boolean(currentClearKey && currentClearVersion !== undefined && clearedKeys.has(currentClearKey) && mutationVersionStillLatest(mutationKey(latest.currentSegment!, 'target'), currentClearVersion));
        // Compare against the draft captured when clear was invoked. The
        // current row's canonical target is intentionally changed to empty by
        // this operation, so comparing with it would mistake the original
        // draft for a newer edit and leave the editor dirty.
        const currentClearOriginalTarget = currentClearKey ? clearTargetSnapshots.get(currentClearKey) : undefined;
        const ownsEditor = currentWasCleared && latest.currentSegment && latest.editingTarget ===
          (currentClearKey === (currentSegment ? compositeKey(currentSegment) : null) ? intendedTarget : currentClearOriginalTarget);
        const updatedSegments = latest.segments.map(s => {
          const key = compositeKey(s);
          const targetVersion = clearMutationVersions.get(key);
          if (clearedKeys.has(key) && targetVersion !== undefined && mutationVersionStillLatest(mutationKey(s, 'target'), targetVersion)) {
            return { ...s, target: '', status: EMPTY_TARGET_STATUS };
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, latest.filterStatus, latest.filterMatchType, latest.filterQaIssues, latest.segmentsWithQaIssues, latest.searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          isDirty: currentWasCleared ? (ownsEditor ? false : latest.editingTarget !== '') : latest.isDirty,
          editingTarget: ownsEditor && currentWasCleared ? '' : latest.editingTarget,
          currentSegment: currentWasCleared && latest.currentSegment
            ? { ...latest.currentSegment, target: '', status: EMPTY_TARGET_STATUS }
            : latest.currentSegment,
        });
        
        return { cleared, skipped, failed };
      },

      // Push to undo history (called when editing)
      pushHistory: (previousValue, newValue) => {
        const { currentSegment, undoStack } = get();
        if (!currentSegment || previousValue === newValue) return;
        
        const entry: HistoryEntry = {
          projectId: currentSegment.project_id,
          fileId: currentSegment.file_id,
          segmentId: currentSegment.id,
          previousValue,
          newValue,
          timestamp: Date.now(),
        };
        
        // Limit history size
        const newStack = [...undoStack, entry].slice(-MAX_HISTORY_PER_SEGMENT);
        
        set({
          undoStack: newStack,
          redoStack: [], // Clear redo on new action
        });
      },

      // Undo last change
      undo: () => {
        if (!canEditEditor()) return;
        const { undoStack, redoStack, currentSegment } = get();
        
        if (undoStack.length === 0 || !currentSegment) return;
        
        const lastEntry = undoStack[undoStack.length - 1];
        if (!lastEntry || lastEntry.projectId !== currentSegment.project_id || lastEntry.fileId !== currentSegment.file_id || lastEntry.segmentId !== currentSegment.id) return;
        
        // Move to redo stack
        const newUndoStack = undoStack.slice(0, -1);
        const newRedoStack = [...redoStack, lastEntry];
        
        // Update editing target
        set({
          undoStack: newUndoStack,
          redoStack: newRedoStack,
          editingTarget: lastEntry.previousValue,
          isDirty: lastEntry.previousValue !== currentSegment.target,
        });
      },

      // Redo last undone change
      redo: () => {
        if (!canEditEditor()) return;
        const { undoStack, redoStack, currentSegment } = get();
        
        if (redoStack.length === 0 || !currentSegment) return;
        
        const lastEntry = redoStack[redoStack.length - 1];
        if (!lastEntry || lastEntry.projectId !== currentSegment.project_id || lastEntry.fileId !== currentSegment.file_id || lastEntry.segmentId !== currentSegment.id) return;
        
        // Move back to undo stack
        const newRedoStack = redoStack.slice(0, -1);
        const newUndoStack = [...undoStack, lastEntry];
        
        // Update editing target
        set({
          undoStack: newUndoStack,
          redoStack: newRedoStack,
          editingTarget: lastEntry.newValue,
          isDirty: lastEntry.newValue !== currentSegment.target,
        });
      },

      // Check if undo is available
      canUndo: () => {
        const { undoStack, currentSegment } = get();
        if (!currentSegment || undoStack.length === 0) return false;
        const lastEntry = undoStack[undoStack.length - 1];
        return !!lastEntry && lastEntry.projectId === currentSegment.project_id && lastEntry.fileId === currentSegment.file_id && lastEntry.segmentId === currentSegment.id;
      },

      // Check if redo is available
      canRedo: () => {
        const { redoStack, currentSegment } = get();
        if (!currentSegment || redoStack.length === 0) return false;
        const lastEntry = redoStack[redoStack.length - 1];
        return !!lastEntry && lastEntry.projectId === currentSegment.project_id && lastEntry.fileId === currentSegment.file_id && lastEntry.segmentId === currentSegment.id;
      },

      // Navigate back in history
      historyBack: async () => {
        if (!canEditEditor()) return;
        const { navigationHistory, navigationHistoryIndex, filteredSegments, isDirty } = get();
        
        if (navigationHistory.length === 0) return;
        
        // Calculate the new index
        const currentIdx = navigationHistoryIndex === -1 
          ? navigationHistory.length - 1 
          : navigationHistoryIndex;
        
        if (currentIdx <= 0) return; // Already at the beginning
        
        const newIdx = currentIdx - 1;
        let targetSegmentIndex = resolveHistoryIndex(navigationHistory[newIdx], filteredSegments);
        if (targetSegmentIndex === -1) return;
        let segment = filteredSegments[targetSegmentIndex];
        if (!segment) return;
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!activeProject || segment.project_id !== activeProject.id || (activeFile && (activeFile.project_id !== activeProject.id || segment.file_id !== activeFile.id))) return;
        const savedFromSegment = get().currentSegment;
        const savedFromOwnerToken = get().selectionOwnerToken;
        const savedFromTarget = get().editingTarget;
        if (isDirty) {
          const saved = await get().saveSegment();
          if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget) return;
        }
        const latestNavigation = get();
        targetSegmentIndex = resolveHistoryIndex(navigationHistory[newIdx], latestNavigation.filteredSegments);
        if (targetSegmentIndex === -1) return;
        segment = latestNavigation.filteredSegments[targetSegmentIndex];
        if (!segment) return;
        const selectionGeneration = invalidateSegmentOwnership();
        const requestToken = selectionRequestToken;
        set({ selectionGeneration, selectionOwnerToken: get().selectionToken, segmentContext: null, segmentContextRequest: null });

        set({
          navigationHistoryIndex: newIdx,
          currentSegmentIndex: targetSegmentIndex,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
        });
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: segment.project_id,
          fileId: segment.file_id,
          segmentId: segment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(segment.id, {
            notification: 'silent',
            context: { segmentId: segment.id },
          });
          const current = get().currentSegment;
          if (
            requestToken === selectionRequestToken &&
            contextToken === contextRequestToken &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === segment.project_id && useProjectStore.getState().currentFile?.id === segment.file_id)) &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
        } catch {
          if (get().segmentContextRequest?.token === contextRequest.token) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
      },

      // Navigate forward in history
      historyForward: async () => {
        if (!canEditEditor()) return;
        const { navigationHistory, navigationHistoryIndex, filteredSegments, isDirty } = get();
        
        if (navigationHistoryIndex === -1 || navigationHistoryIndex >= navigationHistory.length - 1) {
          return; // Already at the latest
        }
        
        const newIdx = navigationHistoryIndex + 1;
        let targetSegmentIndex = resolveHistoryIndex(navigationHistory[newIdx], filteredSegments);
        if (targetSegmentIndex === -1) return;
        let segment = filteredSegments[targetSegmentIndex];
        if (!segment) return;
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!activeProject || segment.project_id !== activeProject.id || (activeFile && (activeFile.project_id !== activeProject.id || segment.file_id !== activeFile.id))) return;
        const savedFromSegment = get().currentSegment;
        const savedFromOwnerToken = get().selectionOwnerToken;
        const savedFromTarget = get().editingTarget;
        if (isDirty) {
          const saved = await get().saveSegment();
          if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget) return;
        }
        const latestNavigation = get();
        targetSegmentIndex = resolveHistoryIndex(navigationHistory[newIdx], latestNavigation.filteredSegments);
        if (targetSegmentIndex === -1) return;
        segment = latestNavigation.filteredSegments[targetSegmentIndex];
        if (!segment) return;
        const selectionGeneration = invalidateSegmentOwnership();
        const requestToken = selectionRequestToken;
        set({ selectionGeneration, selectionOwnerToken: get().selectionToken, segmentContext: null, segmentContextRequest: null });

        // If we're at the end, reset to -1
        const finalIdx = newIdx === navigationHistory.length - 1 ? -1 : newIdx;

        set({
          navigationHistoryIndex: finalIdx,
          currentSegmentIndex: targetSegmentIndex,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
        });
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: segment.project_id,
          fileId: segment.file_id,
          segmentId: segment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(segment.id, {
            notification: 'silent',
            context: { segmentId: segment.id },
          });
          const current = get().currentSegment;
          if (
            requestToken === selectionRequestToken &&
            contextToken === contextRequestToken &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === segment.project_id && useProjectStore.getState().currentFile?.id === segment.file_id)) &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
        } catch {
          if (
            requestToken === selectionRequestToken &&
            contextToken === contextRequestToken &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || (useProjectStore.getState().currentFile?.project_id === segment.project_id && useProjectStore.getState().currentFile?.id === segment.file_id)) &&
            sameSegment(get().currentSegment, segment)
          ) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
      },

      // Check if can go back in history
      canHistoryBack: () => {
        const { navigationHistory, navigationHistoryIndex } = get();
        if (navigationHistory.length === 0) return false;
        const currentIdx = navigationHistoryIndex === -1 
          ? navigationHistory.length - 1 
          : navigationHistoryIndex;
        return currentIdx > 0;
      },

      // Check if can go forward in history
      canHistoryForward: () => {
        const { navigationHistory, navigationHistoryIndex } = get();
        return navigationHistoryIndex !== -1 && navigationHistoryIndex < navigationHistory.length - 1;
      },

      // Toggle bookmark on a segment (defaults to current segment)
      toggleBookmark: (segmentId?: string, owner?: Omit<SegmentIdentity, 'segmentId'>) => {
        const { currentSegment, filteredSegments, bookmarkedSegments } = get();
        const activeProjectId = useProjectStore.getState().currentProject?.id;
        const activeFile = useProjectStore.getState().currentFile;
        if (!activeProjectId || (activeFile && activeFile.project_id !== activeProjectId) || (owner && (owner.projectId !== activeProjectId || (activeFile && owner.fileId !== activeFile.id)))) return;
        const target = segmentId
          ? filteredSegments.find(segment => segment.id === segmentId && isActiveSegment(segment) && (!owner || (segment.project_id === owner.projectId && segment.file_id === owner.fileId)))
          : currentSegment;
        if (!target || !isActiveSegment(target)) return;
        const targetKey = compositeKey(target);

        const newBookmarks = new Set(bookmarkedSegments);
        if (newBookmarks.has(targetKey)) {
          newBookmarks.delete(targetKey);
        } else {
          newBookmarks.add(targetKey);
        }
        
        set({ bookmarkedSegments: newBookmarks });
      },

      // Check if a segment is bookmarked
      isBookmarked: (segmentId: string, owner) => {
        const activeProjectId = useProjectStore.getState().currentProject?.id;
        const activeFile = useProjectStore.getState().currentFile;
        if (!activeProjectId || (activeFile && activeFile.project_id !== activeProjectId) || (owner && (owner.projectId !== activeProjectId || (activeFile && owner.fileId !== activeFile.id)))) return false;
        const target = get().filteredSegments.find(segment =>
          segment.id === segmentId && isActiveSegment(segment) && (!owner || (segment.project_id === owner.projectId && segment.file_id === owner.fileId))
        );
        return Boolean(target && get().bookmarkedSegments.has(compositeKey(target)));
      },

      // Navigate to next bookmarked segment
      nextBookmark: async () => {
        const { currentSegmentIndex, filteredSegments, bookmarkedSegments, isDirty } = get();
        
        if (bookmarkedSegments.size === 0) return;

        const savedFromSegment = get().currentSegment;
        const savedFromOwnerToken = get().selectionOwnerToken;
        const savedFromTarget = get().editingTarget;
        const moveToBookmark = async (candidate: Segment) => {
          if (isDirty) {
            const saved = await get().saveSegment();
            if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget) return;
          }
          const targetIndex = get().filteredSegments.findIndex(row => sameSegment(row, candidate));
          if (targetIndex !== -1) await get().selectSegment(targetIndex);
        };
        
        // Find next bookmarked segment after current position
        for (let i = currentSegmentIndex + 1; i < filteredSegments.length; i++) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(compositeKey(segment))) {
            await moveToBookmark(segment);
            return;
          }
        }
        
        // Wrap around to beginning
        for (let i = 0; i < currentSegmentIndex; i++) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(compositeKey(segment))) {
            await moveToBookmark(segment);
            return;
          }
        }
      },

      // Navigate to previous bookmarked segment
      previousBookmark: async () => {
        const { currentSegmentIndex, filteredSegments, bookmarkedSegments, isDirty } = get();
        
        if (bookmarkedSegments.size === 0) return;

        const savedFromSegment = get().currentSegment;
        const savedFromOwnerToken = get().selectionOwnerToken;
        const savedFromTarget = get().editingTarget;
        const moveToBookmark = async (candidate: Segment) => {
          if (isDirty) {
            const saved = await get().saveSegment();
            if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget) return;
          }
          const targetIndex = get().filteredSegments.findIndex(row => sameSegment(row, candidate));
          if (targetIndex !== -1) await get().selectSegment(targetIndex);
        };
        
        // Find previous bookmarked segment before current position
        for (let i = currentSegmentIndex - 1; i >= 0; i--) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(compositeKey(segment))) {
            await moveToBookmark(segment);
            return;
          }
        }
        
        // Wrap around to end
        for (let i = filteredSegments.length - 1; i > currentSegmentIndex; i--) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(compositeKey(segment))) {
            await moveToBookmark(segment);
            return;
          }
        }
      },

      // Clear all bookmarks
      clearAllBookmarks: () => {
        set({ bookmarkedSegments: new Set<string>() });
      },

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'editor-store' }
  )
);

// Helper function to apply filters
function sameSegment(a: Segment | null, b: Segment | null): boolean {
  return Boolean(
    a && b &&
    a.id === b.id &&
    a.file_id === b.file_id &&
    a.project_id === b.project_id
  );
}

function sameIdentity(segment: Segment, identity: SegmentIdentity): boolean {
  return segment.id === identity.segmentId && segment.file_id === identity.fileId && segment.project_id === identity.projectId;
}

function compositeKey(segment: Segment): string {
  return `${segment.project_id}\u0000${segment.file_id}\u0000${segment.id}`;
}

function toIdentity(segment: Segment): SegmentIdentity {
  return { projectId: segment.project_id, fileId: segment.file_id, segmentId: segment.id };
}

function sameHistoryEntry(entry: SegmentIdentity | number | undefined, identity: SegmentIdentity): boolean {
  return Boolean(
    entry && typeof entry !== 'number' &&
    entry.projectId === identity.projectId &&
    entry.fileId === identity.fileId &&
    entry.segmentId === identity.segmentId
  );
}

function resolveHistoryIndex(entry: SegmentIdentity | number | undefined, filtered: Segment[]): number {
  if (entry === undefined) return -1;
  if (typeof entry === 'number') return entry >= 0 && entry < filtered.length ? entry : -1;
  return filtered.findIndex(segment =>
    segment.project_id === entry.projectId &&
    segment.file_id === entry.fileId &&
    segment.id === entry.segmentId
  );
}

function isActiveSegment(segment: Segment | null): boolean {
  const activeProject = useProjectStore.getState().currentProject;
  const activeFile = useProjectStore.getState().currentFile;
  return Boolean(
    segment &&
    activeProject &&
    activeProject.id === segment.project_id &&
    (!activeFile || (activeFile.project_id === activeProject.id && activeFile.id === segment.file_id))
  );
}

function selectionForFilter(
  filtered: Segment[],
  previous: Segment | null,
  previousTarget: string,
  wasDirty: boolean,
): Pick<EditorState, 'currentSegmentIndex' | 'currentSegment' | 'editingTarget' | 'isDirty'> {
  const retainedIndex = previous ? filtered.findIndex(segment => sameSegment(segment, previous)) : -1;
  if (retainedIndex >= 0 && previous) {
    return {
      currentSegmentIndex: retainedIndex,
      currentSegment: previous,
      editingTarget: previousTarget,
      isDirty: wasDirty,
    };
  }
  const first = filtered[0] || null;
  return {
    currentSegmentIndex: 0,
    currentSegment: first,
    editingTarget: first?.target || '',
    isDirty: false,
  };
}

function applyFilters(
  segments: Segment[],
  status: SegmentStatusFilter,
  matchType: MatchFilter,
  filterQaIssues: boolean,
  segmentsWithQaIssues: Set<string>,
  query: string
): Segment[] {
  let filtered = segments;

  // Filter by status
  if (status === 'untranslated') {
    filtered = filtered.filter(isUntranslated);
  } else if (status !== 'all') {
    filtered = filtered.filter((s) => s.status === status);
  }

  // Filter by match type
  if (matchType !== 'all') {
    filtered = filtered.filter((s) => {
      const hasMatch = s.match_info && s.match_info.match_type !== 'none';
      
      switch (matchType) {
        case 'has_match':
          return hasMatch;
        case 'no_match':
          return !hasMatch;
        case 'exact':
          return s.match_info?.match_type === 'exact' ||
                 s.match_info?.match_type === 'context_101' ||
                 s.match_info?.match_type === 'context_102';
        case 'fuzzy':
          return s.match_info?.match_type === 'fuzzy';
        case 'mt':
          return s.match_info?.match_type === 'mt';
        default:
          return s.match_info?.match_type === matchType;
      }
    });
  }

  // Filter by QA issues
  if (filterQaIssues) {
    filtered = filtered.filter((s) => segmentsWithQaIssues.has(compositeKey(s)));
  }

  // Filter by search query
  if (query.trim()) {
    const lowerQuery = query.toLowerCase();
    filtered = filtered.filter(
      (s) =>
        s.source.toLowerCase().includes(lowerQuery) ||
        s.target.toLowerCase().includes(lowerQuery)
    );
  }

  return filtered;
}
