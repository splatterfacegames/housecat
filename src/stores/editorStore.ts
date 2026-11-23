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
  BatchEditOutcome,
  BatchEditReceipt,
  BatchEditResponse,
  BatchSegmentEditRequest,
  BatchRecoveryState,
  NativeWindowHostBinding,
  RecoverableBatchOperation,
  RecoverableBatchRequest,
  RecoveredBatchSegmentEditRequest,
  RecoveredGridPropagationRequest,
  RecoveredPropagation,
  RecoveredSegmentIdentity,
  RecoveredUndoSegmentBatchRequest,
  RecoveredUndoState,
  SegmentChangeReceipt,
  UndoSegmentBatchRequest,
} from '../types/batchOperation';
import type { BatchRecoveryPhase, RecoveredBatchNotice } from '../types/batchRecovery';
import { canEditEditor, canSaveEditor } from '../lib/editorAuthority';
import { isUntranslated, EMPTY_TARGET_STATUS } from '../lib/segmentStatus';
import type {
  BatchEditOutcomeV2,
  BatchEditReceiptV2,
  BatchEditResponseV2,
  BatchSegmentEditRequestV2,
  BatchSegmentPatchV2,
  GridPropagationRequestV2,
  RecoverableBatchOperationV2,
  RecoverableBatchRequestV2,
  RecoveredBatchSegmentEditRequestV2,
  RecoveredGridPropagationRequestV2,
  RecoveredPropagationV2,
  SegmentChangeReceiptV2,
  SegmentSnapshot,
  SegmentSnapshotV2,
  TargetChangeV2,
  UndoSegmentBatchRequestV2,
} from '../types/operation';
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
let batchRecoveryAttemptToken = 0;
let retainedRecoveryNotices: {
  projectId: string;
  projectSessionToken: number;
  notices: Map<string, RecoveredBatchNotice>;
} | null = null;
const mutationTails = new Map<string, Promise<unknown>>();
const pendingWrites = createPendingWrites();
export type EditorNativeBindingProvider = () => NativeWindowHostBinding | null;
export type { BatchRecoveryPhase } from '../types/batchRecovery';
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

async function settleEditorWritesForRelease(allowDurableRecoveryBlock: boolean): Promise<boolean> {
  const waited = pendingWrites.pendingCount > 0;
  if (!await pendingWrites.settle()) return false;
  const state = useEditorStore.getState();
  const hasUncertainBatch = Boolean(
    state.pendingPropagationOperation?.uncertain || state.pendingGridPropagationOperation?.phase === 'uncertain' ||
      state.pendingUndoOperation?.uncertain,
  );
  const recoveryBlocks = state.batchRecovery.phase === 'recovering' || state.batchRecovery.phase === 'blocked';
  return !hasUncertainBatch && (allowDurableRecoveryBlock || !recoveryBlocks) &&
    !state.committedConflict && !(waited && state.error);
}

/** A native handoff must include accepted writes even when the buffer is clean. */
export async function settleEditorWrites(): Promise<boolean> {
  return settleEditorWritesForRelease(false);
}

/**
 * A window may close over a durable recovery blocker because the SQLite
 * ledger survives the process. Local uncertain request identity, accepted
 * writes and draft conflicts remain process-owned and must not be discarded.
 */
export async function settleEditorCloseWrites(): Promise<boolean> {
  return settleEditorWritesForRelease(true);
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

/**
 * Schema-2 snapshot: the V1 fields plus a required `target_present` that must
 * agree with the text (an absent target is exactly the empty string). It is
 * validated, never defaulted.
 */
function validSegmentSnapshotV2(value: unknown): value is SegmentSnapshotV2 {
  return exactRecord(value,
    ['segment_id', 'revision', 'target', 'target_present', 'status', 'locked', 'staged', 'notes', 'match_info', 'voice', 'modified_by']) &&
    typeof value.target_present === 'boolean' && typeof value.target === 'string' &&
    (value.target_present || value.target === '') &&
    validSegmentSnapshot(withoutTargetPresence(value));
}

function withoutTargetPresence(value: UnknownRecord): UnknownRecord {
  const { target_present: _presence, ...rest } = value;
  return rest;
}

/**
 * Which wire a batch operation was, or will be, dispatched on. A V2 original
 * is undone and recovered under V2; a V1 original keeps the V1 path.
 */
export type RequestSchema = 1 | 2;

/**
 * Presence for a row merged from a schema-1 receipt. The V1 wire carries a
 * string only, and Rust defines its meaning once, in
 * `TargetState::from_legacy` / `SegmentSnapshotV2::lift_legacy`: empty is
 * absent, text is present. A V1 operation cannot describe a present-empty row
 * at all (`project_legacy` refuses it), so this mirror is lossless for every
 * snapshot a V1 receipt can contain. It is the V1 wire's contract, not a
 * guess about the editor's own state, and it is used nowhere else.
 */
function liftLegacySnapshotPresence(snapshot: SegmentSnapshot): boolean {
  return snapshot.target !== '';
}

function snapshotPresence(snapshot: SegmentSnapshot | SegmentSnapshotV2): boolean {
  return 'target_present' in snapshot ? snapshot.target_present : liftLegacySnapshotPresence(snapshot);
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

const CANONICAL_UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

function canonicalUuid(value: unknown): value is string {
  return typeof value === 'string' && CANONICAL_UUID.test(value);
}

function signedSafeInteger(value: unknown): value is number {
  return Number.isSafeInteger(value);
}

function validFieldChange(value: unknown, setValue: (entry: unknown) => boolean): boolean {
  return value === 'keep' || (exactRecord(value, ['set']) && setValue(value.set));
}

function validRecoveryNote(value: unknown): boolean {
  return validOperationNote(value) && canonicalUuid((value as UnknownRecord).id);
}

function validRecoveryMatch(value: unknown): boolean {
  return validMatchInfo(value) && (value === null ||
    (canonicalUuid((value as UnknownRecord).tu_id) && canonicalUuid((value as UnknownRecord).tm_id)));
}

function validRecoveryVoice(value: unknown): boolean {
  return validVoice(value) && exactRecord(value, ['speaker_raw', 'speaker_id', 'speaker_source', 'phase_id', 'phase_source']) &&
    (value.speaker_id === null || canonicalUuid(value.speaker_id)) &&
    (value.phase_id === null || canonicalUuid(value.phase_id));
}

function validRecoverySnapshot(value: unknown): value is SegmentSnapshot {
  return validSegmentSnapshot(value) && canonicalUuid(value.segment_id) && value.notes.every(validRecoveryNote) &&
    validRecoveryMatch(value.match_info) && validRecoveryVoice(value.voice);
}

function validRecoveryMetadata(value: unknown): boolean {
  if (!exactRecord(value,
    ['original_id', 'context_group', 'resname', 'max_length', 'size_unit', 'state_qualifier', 'properties']) ||
    !nullableString(value.original_id) || !nullableString(value.context_group) || !nullableString(value.resname) ||
    !(value.max_length === null || (Number.isSafeInteger(value.max_length) && Number(value.max_length) >= 0)) ||
    !nullableString(value.size_unit) || !nullableString(value.state_qualifier) ||
    typeof value.properties !== 'object' || value.properties === null || Array.isArray(value.properties)) return false;
  return Object.values(value.properties).every(entry => typeof entry === 'string');
}

function validRecoveryRow(value: unknown, projectId: string, fileId: string | null): value is Segment {
  if (!exactRecord(value, [
    'id', 'file_id', 'project_id', 'segment_number', 'source', 'target', 'target_present', 'status', 'locked', 'staged',
    'match_info', 'metadata', 'notes', 'created_at', 'modified_at', 'modified_by', 'revision',
    'speaker_raw', 'speaker_id', 'speaker_source', 'phase_id', 'phase_source',
  ])) return false;
  return canonicalUuid(value.id) && canonicalUuid(value.file_id) && canonicalUuid(value.project_id) &&
    value.project_id === projectId && (fileId === null || value.file_id === fileId) &&
    Number.isSafeInteger(value.segment_number) && Number(value.segment_number) >= 0 &&
    typeof value.source === 'string' && typeof value.target === 'string' &&
    // Schema 10 always emits the presence flag; a row without it is not a
    // current committed row. An absent target must be the empty string.
    typeof value.target_present === 'boolean' && (value.target_present || value.target === '') &&
    typeof value.status === 'string' && SEGMENT_STATUSES.has(value.status) &&
    typeof value.locked === 'boolean' && typeof value.staged === 'boolean' &&
    validRecoveryMatch(value.match_info) && validRecoveryMetadata(value.metadata) &&
    Array.isArray(value.notes) && value.notes.every(validRecoveryNote) &&
    typeof value.created_at === 'string' && typeof value.modified_at === 'string' && nullableString(value.modified_by) &&
    Number.isSafeInteger(value.revision) && Number(value.revision) >= 0 && nullableString(value.speaker_raw) &&
    (value.speaker_id === null || canonicalUuid(value.speaker_id)) &&
    (value.speaker_source === null || (typeof value.speaker_source === 'string' && ATTRIBUTION_SOURCES.has(value.speaker_source))) &&
    (value.phase_id === null || canonicalUuid(value.phase_id)) &&
    (value.phase_source === null || (typeof value.phase_source === 'string' && PHASE_SOURCES.has(value.phase_source)));
}

function validCanonicalPatch(value: unknown): boolean {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  const keys = Object.keys(value);
  const required = ['target', 'status', 'notes', 'locked', 'match_info', 'voice'];
  if (!(keys.length === required.length || (keys.length === required.length + 1 && keys.includes('append_note'))) ||
    !required.every(key => Object.prototype.hasOwnProperty.call(value, key))) return false;
  const patch = value as UnknownRecord;
  return validFieldChange(patch.target, entry => typeof entry === 'string') &&
    validFieldChange(patch.status, entry => typeof entry === 'string' && SEGMENT_STATUSES.has(entry)) &&
    validFieldChange(patch.notes, entry => Array.isArray(entry) && entry.every(validRecoveryNote)) &&
    validFieldChange(patch.locked, entry => typeof entry === 'boolean') &&
    validFieldChange(patch.match_info, validRecoveryMatch) && validFieldChange(patch.voice, validRecoveryVoice) &&
    (!keys.includes('append_note') || (exactRecord(patch.append_note, ['content', 'note_type']) &&
      typeof patch.append_note.content === 'string' && typeof patch.append_note.note_type === 'string' &&
      NOTE_TYPES.has(patch.append_note.note_type)));
}

function validRecoveredDirectRequest(value: unknown, projectId: string): value is RecoveredBatchSegmentEditRequest {
  if (!exactRecord(value, ['operation_id', 'actor_id', 'intent', 'project_id', 'changes']) ||
    !canonicalUuid(value.operation_id) || value.actor_id !== 'desktop:local' || value.project_id !== projectId ||
    !exactRecord(value.intent, ['kind', 'source_segment_id', 'source_expected_revision', 'scope_file_id']) ||
    value.intent.kind !== 'propagation' || !canonicalUuid(value.intent.source_segment_id) ||
    !signedSafeInteger(value.intent.source_expected_revision) ||
    !(value.intent.scope_file_id === null || canonicalUuid(value.intent.scope_file_id)) || !Array.isArray(value.changes)) return false;
  return value.changes.every(change => exactRecord(change, ['segment_id', 'expected_revision', 'patch']) &&
    canonicalUuid(change.segment_id) && signedSafeInteger(change.expected_revision) && validCanonicalPatch(change.patch));
}

function validRecoveredGridRequest(value: unknown, projectId: string): value is RecoveredGridPropagationRequest {
  if (!exactRecord(value, ['operation_id', 'actor_id', 'project_id', 'scope_file_id', 'groups']) ||
    !canonicalUuid(value.operation_id) || value.actor_id !== 'desktop:local' || value.project_id !== projectId ||
    !(value.scope_file_id === null || canonicalUuid(value.scope_file_id)) || !Array.isArray(value.groups)) return false;
  return value.groups.every(group => exactRecord(group,
    ['donor_file_id', 'donor_segment_id', 'donor_expected_revision', 'donor_expected_source', 'targets']) &&
    canonicalUuid(group.donor_file_id) && canonicalUuid(group.donor_segment_id) &&
    signedSafeInteger(group.donor_expected_revision) && typeof group.donor_expected_source === 'string' &&
    Array.isArray(group.targets) && group.targets.every(target => exactRecord(target,
      ['file_id', 'segment_id', 'expected_revision']) && canonicalUuid(target.file_id) &&
      canonicalUuid(target.segment_id) && signedSafeInteger(target.expected_revision)));
}

function validRecoveredUndoRequest(value: unknown, projectId: string): value is RecoveredUndoSegmentBatchRequest {
  return exactRecord(value, ['operation_id', 'actor_id', 'project_id', 'original_operation_id']) &&
    canonicalUuid(value.operation_id) && value.actor_id === 'desktop:local' && value.project_id === projectId &&
    canonicalUuid(value.original_operation_id);
}

function validateRecoverableRequest(value: unknown, projectId: string): RecoverableBatchRequest | null {
  if (!exactRecord(value, ['kind', 'request']) || typeof value.kind !== 'string') return null;
  if (value.kind === 'direct' && validRecoveredDirectRequest(value.request, projectId)) return value as unknown as RecoverableBatchRequest;
  if (value.kind === 'grid' && validRecoveredGridRequest(value.request, projectId)) return value as unknown as RecoverableBatchRequest;
  if (value.kind === 'undo' && validRecoveredUndoRequest(value.request, projectId)) return value as unknown as RecoverableBatchRequest;
  return null;
}

// ---- schema 2 recovery validation ------------------------------------------
// The same strictness as the V1 validators above, over the V2 shapes: the
// patch's target is a `TargetChangeV2` and every snapshot states presence.

function validRecoverySnapshotV2(value: unknown): value is SegmentSnapshotV2 {
  return validSegmentSnapshotV2(value) && validRecoverySnapshot(withoutTargetPresence(value as unknown as UnknownRecord));
}

function validTargetChangeV2(value: unknown): boolean {
  return value === 'keep' || value === 'unset' || (exactRecord(value, ['set']) && typeof value.set === 'string');
}

function validCanonicalPatchV2(value: unknown): boolean {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  const keys = Object.keys(value);
  const required = ['target', 'status', 'notes', 'locked', 'match_info', 'voice'];
  if (!(keys.length === required.length || (keys.length === required.length + 1 && keys.includes('append_note'))) ||
    !required.every(key => Object.prototype.hasOwnProperty.call(value, key))) return false;
  const patch = value as UnknownRecord;
  return validTargetChangeV2(patch.target) &&
    validFieldChange(patch.status, entry => typeof entry === 'string' && SEGMENT_STATUSES.has(entry)) &&
    validFieldChange(patch.notes, entry => Array.isArray(entry) && entry.every(validRecoveryNote)) &&
    validFieldChange(patch.locked, entry => typeof entry === 'boolean') &&
    validFieldChange(patch.match_info, validRecoveryMatch) && validFieldChange(patch.voice, validRecoveryVoice) &&
    (!keys.includes('append_note') || (exactRecord(patch.append_note, ['content', 'note_type']) &&
      typeof patch.append_note.content === 'string' && typeof patch.append_note.note_type === 'string' &&
      NOTE_TYPES.has(patch.append_note.note_type)));
}

function validRecoveredDirectRequestV2(value: unknown, projectId: string): value is RecoveredBatchSegmentEditRequestV2 {
  if (!exactRecord(value, ['operation_id', 'actor_id', 'intent', 'project_id', 'changes']) ||
    !canonicalUuid(value.operation_id) || value.actor_id !== 'desktop:local' || value.project_id !== projectId ||
    !exactRecord(value.intent, ['kind', 'source_segment_id', 'source_expected_revision', 'scope_file_id']) ||
    value.intent.kind !== 'propagation' || !canonicalUuid(value.intent.source_segment_id) ||
    !signedSafeInteger(value.intent.source_expected_revision) ||
    !(value.intent.scope_file_id === null || canonicalUuid(value.intent.scope_file_id)) || !Array.isArray(value.changes)) return false;
  return value.changes.every(change => exactRecord(change, ['segment_id', 'expected_revision', 'patch']) &&
    canonicalUuid(change.segment_id) && signedSafeInteger(change.expected_revision) && validCanonicalPatchV2(change.patch));
}

function validateRecoverableRequestV2(value: unknown, projectId: string): RecoverableBatchRequestV2 | null {
  if (!exactRecord(value, ['kind', 'request']) || typeof value.kind !== 'string') return null;
  if (value.kind === 'direct' && validRecoveredDirectRequestV2(value.request, projectId)) return value as unknown as RecoverableBatchRequestV2;
  // Grid and undo requests carry no target text, so their V2 shapes are the V1 ones.
  if (value.kind === 'grid' && validRecoveredGridRequest(value.request, projectId)) return value as unknown as RecoverableBatchRequestV2;
  if (value.kind === 'undo' && validRecoveredUndoRequest(value.request, projectId)) return value as unknown as RecoverableBatchRequestV2;
  return null;
}

function sameTargetState(left: SegmentSnapshotV2, right: SegmentSnapshotV2): boolean {
  return left.target === right.target && left.target_present === right.target_present;
}

/** A change's `after` must be exactly what its `TargetChangeV2` said. */
function targetChangeApplied(change: unknown, before: SegmentSnapshotV2, after: SegmentSnapshotV2): boolean {
  if (change === 'keep') return sameTargetState(before, after);
  if (change === 'unset') return after.target === '' && !after.target_present;
  return exactRecord(change, ['set']) && after.target === change.set && after.target_present;
}

function validDirectChangeV2(value: unknown, requested: RecoveredBatchSegmentEditRequestV2['changes'][number]): value is SegmentChangeReceiptV2 {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) ||
    value.segment_id !== requested.segment_id || typeof value.changed !== 'boolean' ||
    !validRecoverySnapshotV2(value.before) || !validRecoverySnapshotV2(value.after)) return false;
  const statusPatch = requested.patch.status;
  const before = value.before;
  const after = value.after;
  if (before.segment_id !== value.segment_id || after.segment_id !== value.segment_id ||
    before.revision !== requested.expected_revision || !sameStableSnapshotFields(before, after)) return false;
  if (!value.changed) return sameCanonicalValue(before, after);
  if (!targetChangeApplied(requested.patch.target ?? 'keep', before, after) ||
    (statusPatch && statusPatch !== 'keep' && after.status !== statusPatch.set)) return false;
  return before.revision < Number.MAX_SAFE_INTEGER && after.revision === before.revision + 1;
}

function validRecoveryGridChangeV2(value: unknown, target: { segment_id: string; expected_revision: number }): boolean {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) || value.segment_id !== target.segment_id ||
    typeof value.changed !== 'boolean' || !validRecoverySnapshotV2(value.before) || !validRecoverySnapshotV2(value.after)) return false;
  if (value.before.revision !== target.expected_revision || value.before.segment_id !== value.segment_id ||
    value.after.segment_id !== value.segment_id || !sameStableSnapshotFields(value.before, value.after)) return false;
  if (!value.changed) return sameCanonicalValue(value.before, value.after);
  // Under schema 2 only an absent recipient is filled; a present-empty one is kept.
  return !value.before.target_present && value.before.target === '' && value.after.target_present &&
    value.after.target !== '' && value.after.status === 'draft' &&
    value.before.revision < Number.MAX_SAFE_INTEGER && value.after.revision === value.before.revision + 1;
}

function validUndoChangeV2(value: unknown): value is SegmentChangeReceiptV2 {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) || typeof value.segment_id !== 'string' ||
    value.changed !== true || !validSegmentSnapshotV2(value.before) || !validSegmentSnapshotV2(value.after)) return false;
  const before = value.before;
  const after = value.after;
  if (before.segment_id !== value.segment_id || after.segment_id !== value.segment_id ||
    !sameStableSnapshotFields(before, after)) return false;
  return before.revision < Number.MAX_SAFE_INTEGER && after.revision === before.revision + 1;
}

function validExactUndoChangeV2(value: unknown, original: SegmentChangeReceiptV2): value is SegmentChangeReceiptV2 {
  if (!validUndoChangeV2(value) || !original.changed) return false;
  const current = value.before;
  const propagated = original.after;
  if (current.segment_id !== propagated.segment_id || current.revision !== propagated.revision ||
    !sameTargetState(current, propagated) || current.status !== propagated.status ||
    !sameStableSnapshotFields(current, propagated)) return false;
  const restored = value.after;
  const expected = original.before;
  return restored.segment_id === expected.segment_id && sameTargetState(restored, expected) &&
    restored.status === expected.status && restored.locked === expected.locked && restored.staged === expected.staged &&
    sameCanonicalValue(restored.notes, expected.notes) && sameCanonicalValue(restored.match_info, expected.match_info) &&
    sameCanonicalValue(restored.voice, expected.voice);
}

function validateUndoBatchResponseV2(
  value: unknown,
  request: UndoSegmentBatchRequestV2,
  targetIdentities: SegmentIdentity[],
  changedTargetIdentities: SegmentIdentity[] | undefined,
  changedCount: number,
  originalReceipt: BatchEditReceiptV2 | undefined,
): BatchEditResponseV2 | null {
  const expectedIds = new Set(targetIdentities.map(identity => identity.segmentId));
  const originalChanges = originalReceipt?.changes.filter(change => change.changed);
  return validateBatchResponse(value, request.operation_id, changes => {
    if (changes.length !== changedCount ||
      (changedTargetIdentities && changedTargetIdentities.length !== changedCount) ||
      (originalChanges && originalChanges.length !== changedCount)) return false;
    const seen = new Set<string>();
    return changes.every((change, index) => {
      if (!validUndoChangeV2(change) || !expectedIds.has(change.segment_id) || seen.has(change.segment_id)) return false;
      if (changedTargetIdentities && changedTargetIdentities[index]?.segmentId !== change.segment_id) return false;
      if (originalChanges && (!originalChanges[index] || !validExactUndoChangeV2(change, originalChanges[index]))) return false;
      seen.add(change.segment_id);
      return true;
    });
  }) as BatchEditResponseV2 | null;
}

function validLatestReceiptChangeV2(value: unknown, expectedId: string): value is SegmentChangeReceiptV2 {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) || value.segment_id !== expectedId ||
    typeof value.changed !== 'boolean' || !validRecoverySnapshotV2(value.before) || !validRecoverySnapshotV2(value.after) ||
    value.before.segment_id !== expectedId || value.after.segment_id !== expectedId ||
    !sameStableSnapshotFields(value.before, value.after)) return false;
  return value.changed
    ? value.before.revision < Number.MAX_SAFE_INTEGER && value.after.revision === value.before.revision + 1 &&
      value.after.status === 'draft' && value.after.modified_by === 'desktop:local'
    : sameCanonicalValue(value.before, value.after);
}

function validateRecoveryOutcomeV2(value: unknown, operationId: string, request: RecoverableBatchRequestV2): BatchEditOutcomeV2 | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null;
  const outcome = value as UnknownRecord;
  const variants = ['applied', 'conflict', 'rejected'].filter(key => Object.prototype.hasOwnProperty.call(outcome, key));
  if (variants.length !== 1 || Object.keys(outcome).length !== 1) return null;
  if (variants[0] === 'conflict') {
    if (!exactRecord(outcome.conflict, ['entity_ids']) || !Array.isArray(outcome.conflict.entity_ids) ||
      !outcome.conflict.entity_ids.every(canonicalUuid) || new Set(outcome.conflict.entity_ids).size !== outcome.conflict.entity_ids.length) return null;
    return value as BatchEditOutcomeV2;
  }
  if (variants[0] === 'rejected') {
    if (!exactRecord(outcome.rejected, ['code', 'message']) || typeof outcome.rejected.code !== 'string' ||
      typeof outcome.rejected.message !== 'string') return null;
    return value as BatchEditOutcomeV2;
  }
  if (!successfulRecoveryRequest(request as unknown as RecoverableBatchRequest) || !exactRecord(outcome.applied, ['operation_id', 'value']) ||
    outcome.applied.operation_id !== operationId || !exactRecord(outcome.applied.value, ['changes']) ||
    !Array.isArray(outcome.applied.value.changes)) return null;
  const changes = outcome.applied.value.changes;
  if (request.kind === 'direct') {
    return changes.length === request.request.changes.length &&
      changes.every((change, index) => validDirectChangeV2(change, request.request.changes[index]!))
      ? value as BatchEditOutcomeV2 : null;
  }
  if (request.kind === 'grid') {
    const targets = request.request.groups.flatMap(group => group.targets);
    if (changes.length !== targets.length || !changes.every((change, index) => validRecoveryGridChangeV2(change, targets[index]!))) return null;
    return value as BatchEditOutcomeV2;
  }
  const seen = new Set<string>();
  if (!changes.every(change => {
    if (!validUndoChangeV2(change) || !canonicalUuid(change.segment_id) || !validRecoverySnapshotV2(change.before) ||
      !validRecoverySnapshotV2(change.after) || seen.has(change.segment_id)) return false;
    seen.add(change.segment_id);
    return true;
  })) return null;
  return value as BatchEditOutcomeV2;
}

function validateRecoveryResponseV2(value: unknown, operationId: string, request: RecoverableBatchRequestV2): BatchEditResponseV2 | null {
  if (!exactRecord(value, ['operation_id', 'outcome']) || value.operation_id !== operationId) return null;
  const outcome = validateRecoveryOutcomeV2(value.outcome, operationId, request);
  return outcome ? { operation_id: operationId, outcome } : null;
}

/** A version-dispatched resume answers under the stored schema; here only a schema-2 answer is acceptable. */
function validateResumedResponseV2(value: unknown, operationId: string, request: RecoverableBatchRequestV2): BatchEditResponseV2 | null {
  if (!exactRecord(value, ['operation_id', 'schema', 'outcome']) || value.operation_id !== operationId || value.schema !== 'v2') return null;
  const outcome = validateRecoveryOutcomeV2(value.outcome, operationId, request);
  return outcome ? { operation_id: operationId, outcome } : null;
}

function validateRecoveredPropagationV2(value: unknown, projectId: string): RecoveredPropagationV2 | null {
  if (!exactRecord(value, ['operation_id', 'kind', 'project_id', 'scope_file_id', 'donors', 'targets', 'receipt', 'undo_state']) ||
    !canonicalUuid(value.operation_id) || (value.kind !== 'direct' && value.kind !== 'grid') || value.project_id !== projectId ||
    !(value.scope_file_id === null || canonicalUuid(value.scope_file_id)) || !Array.isArray(value.donors) ||
    !Array.isArray(value.targets) || !exactRecord(value.receipt, ['changes']) || !Array.isArray(value.receipt.changes)) return null;
  if (!value.donors.every(identity => validRecoveredIdentity(identity, projectId)) ||
    !value.targets.every(identity => validRecoveredIdentity(identity, projectId))) return null;
  const donors = value.donors as RecoveredSegmentIdentity[];
  const targets = value.targets as RecoveredSegmentIdentity[];
  if ((value.kind === 'direct' && donors.length !== 1) ||
    (value.kind === 'grid' && donors.length === 0) || targets.length === 0 ||
    (value.kind === 'grid' && [...donors, ...targets].some(identity => identity.file_id === null)) ||
    (value.scope_file_id !== null && [...donors, ...targets].some(identity =>
      identity.file_id !== null && identity.file_id !== value.scope_file_id))) return null;
  const segmentIds = [...donors, ...targets].map(identity => identity.segment_id);
  if (new Set(segmentIds).size !== segmentIds.length ||
    value.receipt.changes.length !== targets.length ||
    !value.receipt.changes.every((change, index) => validLatestReceiptChangeV2(change, targets[index]!.segment_id))) return null;
  const targetIds = new Set(targets.map(identity => identity.segment_id));
  const undoState = validateRecoveredUndoState(value.undo_state, value.operation_id, targetIds);
  if (!undoState || (undoState.state === 'ready' && targets.some(identity => identity.file_id === null))) return null;
  return value as unknown as RecoveredPropagationV2;
}

/** Discovery, with both schema lists present (Rust omits the V2 fields when empty). */
interface RecoveryState extends BatchRecoveryState {
  unacknowledged_v2: RecoverableBatchOperationV2[];
  latest_propagation_v2: RecoveredPropagationV2 | null;
}

function directWithoutActor(request: RecoveredBatchSegmentEditRequest): BatchSegmentEditRequest {
  return { operation_id: request.operation_id, intent: request.intent, project_id: request.project_id, changes: request.changes };
}

// Retained (in-memory, uncertain) requests are the store's own dispatches,
// which are schema 2; their canonical forms are validated as such.
function retainedDirectCanonical(request: BatchSegmentEditRequestV2, projectId: string): RecoveredBatchSegmentEditRequestV2 | null {
  if (!exactRecord(request, ['operation_id', 'intent', 'project_id', 'changes'])) return null;
  const value = {
    ...request,
    actor_id: 'desktop:local',
    changes: Array.isArray(request.changes) ? request.changes.map(change => ({
      ...change,
      patch: {
        target: change.patch.target ?? 'keep',
        status: change.patch.status ?? 'keep',
        notes: change.patch.notes ?? 'keep',
        locked: change.patch.locked ?? 'keep',
        match_info: change.patch.match_info ?? 'keep',
        voice: change.patch.voice ?? 'keep',
        ...(change.patch.append_note === undefined ? {} : { append_note: change.patch.append_note }),
      },
    })) : request.changes,
  };
  return validRecoveredDirectRequestV2(value, projectId) ? value : null;
}

function retainedGridCanonical(request: GridPropagationRequestV2, projectId: string): RecoveredGridPropagationRequestV2 | null {
  if (!exactRecord(request, ['operation_id', 'project_id', 'scope_file_id', 'groups'])) return null;
  const value = { ...request, actor_id: 'desktop:local' };
  // Grid requests carry no target text, so the schema-2 shape is the schema-1 one.
  return validRecoveredGridRequest(value, projectId) ? (value as unknown as RecoveredGridPropagationRequestV2) : null;
}

function retainedUndoCanonical(request: UndoSegmentBatchRequest, projectId: string): RecoveredUndoSegmentBatchRequest | null {
  if (!exactRecord(request, ['operation_id', 'project_id', 'original_operation_id'])) return null;
  const value = { ...request, actor_id: 'desktop:local' };
  return validRecoveredUndoRequest(value, projectId) ? value : null;
}

function validRecoveryGridChange(value: unknown, target: { segment_id: string; expected_revision: number }): boolean {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) || value.segment_id !== target.segment_id ||
    typeof value.changed !== 'boolean' || !validRecoverySnapshot(value.before) || !validRecoverySnapshot(value.after)) return false;
  if (value.before.revision !== target.expected_revision || value.before.target !== '' || value.after.status !== 'draft' ||
    value.before.segment_id !== value.segment_id || value.after.segment_id !== value.segment_id ||
    !sameStableSnapshotFields(value.before, value.after)) return false;
  return value.changed
    ? value.before.revision < Number.MAX_SAFE_INTEGER && value.after.revision === value.before.revision + 1
    : sameCanonicalValue(value.before, value.after);
}

function successfulRecoveryRequest(request: RecoverableBatchRequest): boolean {
  if (request.kind === 'direct') {
    const ids = request.request.changes.map(change => change.segment_id);
    return request.request.intent.source_expected_revision >= 0 && request.request.changes.length > 0 &&
      new Set(ids).size === ids.length && request.request.changes.every(change => change.expected_revision >= 0);
  }
  if (request.kind === 'grid') {
    if (request.request.groups.length === 0) return false;
    const donors = new Set<string>();
    const targets = new Set<string>();
    for (const group of request.request.groups) {
      if (group.donor_expected_revision < 0 || group.targets.length === 0 || donors.has(group.donor_segment_id)) return false;
      donors.add(group.donor_segment_id);
      for (const target of group.targets) {
        if (target.expected_revision < 0 || targets.has(target.segment_id) || donors.has(target.segment_id)) return false;
        targets.add(target.segment_id);
      }
    }
    return [...donors].every(id => !targets.has(id));
  }
  return request.request.original_operation_id !== request.request.operation_id;
}

function validateRecoveryOutcome(value: unknown, operationId: string, request: RecoverableBatchRequest): BatchEditOutcome | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null;
  const outcome = value as UnknownRecord;
  const variants = ['applied', 'conflict', 'rejected'].filter(key => Object.prototype.hasOwnProperty.call(outcome, key));
  if (variants.length !== 1 || Object.keys(outcome).length !== 1) return null;
  if (variants[0] === 'conflict') {
    if (!exactRecord(outcome.conflict, ['entity_ids']) || !Array.isArray(outcome.conflict.entity_ids) ||
      !outcome.conflict.entity_ids.every(canonicalUuid) || new Set(outcome.conflict.entity_ids).size !== outcome.conflict.entity_ids.length) return null;
    return value as BatchEditOutcome;
  }
  if (variants[0] === 'rejected') {
    if (!exactRecord(outcome.rejected, ['code', 'message']) || typeof outcome.rejected.code !== 'string' ||
      typeof outcome.rejected.message !== 'string') return null;
    return value as BatchEditOutcome;
  }
  if (!successfulRecoveryRequest(request) || !exactRecord(outcome.applied, ['operation_id', 'value']) ||
    outcome.applied.operation_id !== operationId || !exactRecord(outcome.applied.value, ['changes']) ||
    !Array.isArray(outcome.applied.value.changes)) return null;
  const changes = outcome.applied.value.changes;
  if (request.kind === 'direct') {
    if (!changes.every(change => exactRecord(change, ['segment_id', 'changed', 'before', 'after']) &&
      canonicalUuid(change.segment_id) && validRecoverySnapshot(change.before) && validRecoverySnapshot(change.after))) return null;
    const response = validateDirectBatchResponse({ operation_id: operationId, outcome: value }, directWithoutActor(request.request));
    return response?.outcome ?? null;
  }
  if (request.kind === 'grid') {
    const targets = request.request.groups.flatMap(group => group.targets);
    if (changes.length !== targets.length || !changes.every((change, index) => validRecoveryGridChange(change, targets[index]!))) return null;
    return value as BatchEditOutcome;
  }
  const seen = new Set<string>();
  if (!changes.every(change => {
    if (!validUndoChange(change) || !canonicalUuid(change.segment_id) || !validRecoverySnapshot(change.before) ||
      !validRecoverySnapshot(change.after) || seen.has(change.segment_id)) return false;
    seen.add(change.segment_id);
    return true;
  })) return null;
  return value as BatchEditOutcome;
}

function validateRecoveryResponse(value: unknown, operationId: string, request: RecoverableBatchRequest): BatchEditResponse | null {
  if (!exactRecord(value, ['operation_id', 'outcome']) || value.operation_id !== operationId) return null;
  const outcome = validateRecoveryOutcome(value.outcome, operationId, request);
  return outcome ? { operation_id: operationId, outcome } : null;
}

function validRecoveredIdentity(value: unknown, projectId: string): value is RecoveredSegmentIdentity {
  return exactRecord(value, ['project_id', 'file_id', 'segment_id']) && value.project_id === projectId &&
    (value.file_id === null || canonicalUuid(value.file_id)) && canonicalUuid(value.segment_id);
}

function validLatestReceiptChange(value: unknown, expectedId: string): value is SegmentChangeReceipt {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) || value.segment_id !== expectedId ||
    typeof value.changed !== 'boolean' || !validRecoverySnapshot(value.before) || !validRecoverySnapshot(value.after) ||
    value.before.segment_id !== expectedId || value.after.segment_id !== expectedId ||
    !sameStableSnapshotFields(value.before, value.after)) return false;
  return value.changed
    ? value.before.revision < Number.MAX_SAFE_INTEGER && value.after.revision === value.before.revision + 1 &&
      value.after.status === 'draft' && value.after.modified_by === 'desktop:local'
    : sameCanonicalValue(value.before, value.after);
}

function validateRecoveredUndoState(value: unknown, operationId: string, targetIds: Set<string>): RecoveredUndoState | null {
  if (exactRecord(value, ['state']) && value.state === 'ready') return value as unknown as RecoveredUndoState;
  if (exactRecord(value, ['state', 'entity_ids']) && value.state === 'conflicted' && Array.isArray(value.entity_ids) &&
    value.entity_ids.every(id => canonicalUuid(id) && targetIds.has(id)) && new Set(value.entity_ids).size === value.entity_ids.length) {
    return value as unknown as RecoveredUndoState;
  }
  if (exactRecord(value, ['state', 'undo_operation_id']) && value.state === 'undone' &&
    canonicalUuid(value.undo_operation_id) && value.undo_operation_id !== operationId) return value as unknown as RecoveredUndoState;
  return null;
}

function validateRecoveredPropagation(value: unknown, projectId: string): RecoveredPropagation | null {
  if (!exactRecord(value, ['operation_id', 'kind', 'project_id', 'scope_file_id', 'donors', 'targets', 'receipt', 'undo_state']) ||
    !canonicalUuid(value.operation_id) || (value.kind !== 'direct' && value.kind !== 'grid') || value.project_id !== projectId ||
    !(value.scope_file_id === null || canonicalUuid(value.scope_file_id)) || !Array.isArray(value.donors) ||
    !Array.isArray(value.targets) || !exactRecord(value.receipt, ['changes']) || !Array.isArray(value.receipt.changes)) return null;
  if (!value.donors.every(identity => validRecoveredIdentity(identity, projectId)) ||
    !value.targets.every(identity => validRecoveredIdentity(identity, projectId))) return null;
  const donors = value.donors as RecoveredSegmentIdentity[];
  const targets = value.targets as RecoveredSegmentIdentity[];
  if ((value.kind === 'direct' && donors.length !== 1) ||
    (value.kind === 'grid' && donors.length === 0) || targets.length === 0 ||
    (value.kind === 'grid' && [...donors, ...targets].some(identity => identity.file_id === null)) ||
    (value.scope_file_id !== null && [...donors, ...targets].some(identity =>
      identity.file_id !== null && identity.file_id !== value.scope_file_id))) return null;
  const segmentIds = [...donors, ...targets].map(identity => identity.segment_id);
  if (new Set(segmentIds).size !== segmentIds.length ||
    value.receipt.changes.length !== targets.length ||
    !value.receipt.changes.every((change, index) => validLatestReceiptChange(change, targets[index]!.segment_id))) return null;
  const targetIds = new Set(targets.map(identity => identity.segment_id));
  const undoState = validateRecoveredUndoState(value.undo_state, value.operation_id, targetIds);
  if (!undoState || (undoState.state === 'ready' && targets.some(identity => identity.file_id === null))) return null;
  return value as unknown as RecoveredPropagation;
}

function validateBatchRecoveryState(value: unknown, projectId: string): RecoveryState | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null;
  const record = value as UnknownRecord;
  const keys = Object.keys(record);
  const knownKeys = ['unacknowledged', 'latest_propagation', 'unacknowledged_v2', 'latest_propagation_v2'];
  if (!keys.includes('unacknowledged') || !keys.includes('latest_propagation') || !keys.every(key => knownKeys.includes(key)) ||
    !Array.isArray(record.unacknowledged)) return null;
  // Rust omits both V2 fields when empty; present, they must be well-formed.
  const unacknowledgedV2Raw = keys.includes('unacknowledged_v2') ? record.unacknowledged_v2 : [];
  const latestV2Raw = keys.includes('latest_propagation_v2') ? record.latest_propagation_v2 : null;
  if (!Array.isArray(unacknowledgedV2Raw)) return null;
  const operations: RecoverableBatchOperation[] = [];
  const ids = new Set<string>();
  for (const entry of record.unacknowledged) {
    if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) return null;
    const record = entry as UnknownRecord;
    if (!canonicalUuid(record.operation_id) || ids.has(record.operation_id)) return null;
    ids.add(record.operation_id);
    if (record.state === 'unsupported') {
      if (!exactRecord(record, ['state', 'operation_id', 'kind', 'request_schema']) ||
        typeof record.kind !== 'string' || record.kind.length === 0 || !Number.isSafeInteger(record.request_schema) ||
        Number(record.request_schema) <= 0) return null;
      operations.push(record as unknown as RecoverableBatchOperation);
      continue;
    }
    if (record.state !== 'pending' && record.state !== 'completed') return null;
    const expectedKeys = record.state === 'pending'
      ? ['state', 'operation_id', 'request']
      : ['state', 'operation_id', 'request', 'outcome'];
    if (!exactRecord(record, expectedKeys)) return null;
    const request = validateRecoverableRequest(record.request, projectId);
    if (!request || request.request.operation_id !== record.operation_id) return null;
    if (record.state === 'completed' && !validateRecoveryOutcome(record.outcome, record.operation_id, request)) return null;
    operations.push(record as unknown as RecoverableBatchOperation);
  }
  const operationsV2: RecoverableBatchOperationV2[] = [];
  for (const entry of unacknowledgedV2Raw) {
    if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) return null;
    const operation = entry as UnknownRecord;
    // A schema-2 dispatch is never `unsupported`, and an ID is listed under one schema only.
    if (!canonicalUuid(operation.operation_id) || ids.has(operation.operation_id)) return null;
    ids.add(operation.operation_id);
    if (operation.state !== 'pending' && operation.state !== 'completed') return null;
    const expectedKeys = operation.state === 'pending'
      ? ['state', 'operation_id', 'request']
      : ['state', 'operation_id', 'request', 'outcome'];
    if (!exactRecord(operation, expectedKeys)) return null;
    const request = validateRecoverableRequestV2(operation.request, projectId);
    if (!request || request.request.operation_id !== operation.operation_id) return null;
    if (operation.state === 'completed' && !validateRecoveryOutcomeV2(operation.outcome, operation.operation_id, request)) return null;
    operationsV2.push(operation as unknown as RecoverableBatchOperationV2);
  }
  const latest = record.latest_propagation === null
    ? null
    : validateRecoveredPropagation(record.latest_propagation, projectId);
  if (record.latest_propagation !== null && !latest) return null;
  const latestV2 = latestV2Raw === null ? null : validateRecoveredPropagationV2(latestV2Raw, projectId);
  if (latestV2Raw !== null && !latestV2) return null;
  // The newest durable propagation is reported under exactly one schema.
  if (latest && latestV2) return null;
  return { unacknowledged: operations, latest_propagation: latest, unacknowledged_v2: operationsV2, latest_propagation_v2: latestV2 };
}

function validateAcknowledgement(value: unknown, operationId: string): string | null {
  return exactRecord(value, ['operation_id', 'acknowledged_at']) && value.operation_id === operationId &&
    typeof value.acknowledged_at === 'string' && value.acknowledged_at.length > 0
    ? value.acknowledged_at : null;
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

// ---- schema 2 live receipts ------------------------------------------------
// What the store's own direct and grid dispatches must get back. The same
// strictness as the V1 validators they replace, over snapshots that state
// presence; segment IDs are whatever the rows carry (recovery is stricter).

/** The text a dispatched `{ set }` carries; `keep` and `unset` carry none. */
function setTargetOf(change: TargetChangeV2 | undefined): string | undefined {
  return typeof change === 'object' ? change.set : undefined;
}

function validDirectChangeLiveV2(value: unknown, requested: BatchSegmentPatchV2): value is SegmentChangeReceiptV2 {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) ||
    value.segment_id !== requested.segment_id || typeof value.changed !== 'boolean' ||
    !validSegmentSnapshotV2(value.before) || !validSegmentSnapshotV2(value.after)) return false;
  const targetPatch = requested.patch.target;
  const statusPatch = requested.patch.status;
  if (!targetPatch || targetPatch === 'keep' || !statusPatch || statusPatch === 'keep') return false;
  const before = value.before;
  const after = value.after;
  if (before.segment_id !== value.segment_id || after.segment_id !== value.segment_id ||
    before.revision !== requested.expected_revision || !targetChangeApplied(targetPatch, before, after) ||
    after.status !== statusPatch.set || !sameStableSnapshotFields(before, after)) return false;
  if (!value.changed) return sameCanonicalValue(before, after);
  return before.revision < Number.MAX_SAFE_INTEGER && after.revision === before.revision + 1;
}

function validateDirectBatchResponseV2(value: unknown, request: BatchSegmentEditRequestV2): BatchEditResponseV2 | null {
  return validateBatchResponse(value, request.operation_id, changes =>
    changes.length === request.changes.length && changes.every((change, index) => {
      const requested = request.changes[index];
      return requested ? validDirectChangeLiveV2(change, requested) : false;
    })) as BatchEditResponseV2 | null;
}

/**
 * A grid recipient is filled only when absent; one the backend kept comes
 * back unchanged (`before` is `after`) and is counted as kept, not failed.
 */
function validGridChangeV2(
  value: unknown,
  target: GridPropagationRequestV2['groups'][number]['targets'][number],
  donorTarget: string,
): value is SegmentChangeReceiptV2 {
  if (!exactRecord(value, ['segment_id', 'changed', 'before', 'after']) ||
    value.segment_id !== target.segment_id || typeof value.changed !== 'boolean' ||
    !validSegmentSnapshotV2(value.before) || !validSegmentSnapshotV2(value.after)) return false;
  const before = value.before;
  const after = value.after;
  if (before.segment_id !== value.segment_id || after.segment_id !== value.segment_id ||
    before.revision !== target.expected_revision || !sameStableSnapshotFields(before, after)) return false;
  if (!value.changed) return sameCanonicalValue(before, after);
  return !before.target_present && before.target === '' &&
    after.target_present && after.target === donorTarget && after.status === 'draft' &&
    before.revision < Number.MAX_SAFE_INTEGER && after.revision === before.revision + 1;
}

function validateGridBatchResponseV2(
  value: unknown,
  request: GridPropagationRequestV2,
  groups: FrozenGridPropagationGroup[],
): BatchEditResponseV2 | null {
  if (groups.length !== request.groups.length) return null;
  const expected = request.groups.flatMap((group, groupIndex) =>
    group.targets.map(target => ({ target, donorTarget: groups[groupIndex]?.donorTarget })));
  return validateBatchResponse(value, request.operation_id, changes =>
    changes.length === expected.length && changes.every((change, index) => {
      const expectedChange = expected[index];
      return expectedChange && typeof expectedChange.donorTarget === 'string' &&
        validGridChangeV2(change, expectedChange.target, expectedChange.donorTarget);
    })) as BatchEditResponseV2 | null;
}

function segmentMatchesSnapshot(segment: Segment, snapshot: SegmentSnapshot | SegmentSnapshotV2): boolean {
  return segment.id === snapshot.segment_id && segment.revision === snapshot.revision &&
    segment.target === snapshot.target && segment.status === snapshot.status &&
    // A V2 snapshot states presence and must agree with the row; a V1 one cannot say.
    (!('target_present' in snapshot) || segment.target_present === snapshot.target_present) &&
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

function mergeBatchSnapshot(segment: Segment, change: SegmentChangeReceipt | SegmentChangeReceiptV2): Segment {
  const snapshot = change.after;
  return {
    ...segment,
    target: snapshot.target,
    target_present: snapshotPresence(snapshot),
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
    requestSchema: 2,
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
  receipt?: BatchEditReceiptV2;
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
  /** Wire the operation was dispatched on; its undo uses the same one. Absent means 1. */
  requestSchema?: RequestSchema;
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
  receipt?: BatchEditReceiptV2;
  propagated: number;
  /**
   * Recipients the receipt reports unchanged. Under schema 2 that is a
   * protected present-empty target: it was kept, not failed.
   */
  kept?: number;
  skipped: number;
  failed: number;
  operationToken: string;
  selectionOwnerToken: string;
  projectSessionToken: number;
  outcome: GridPropagationOutcome;
  /** Reused while an undo transport result is uncertain. */
  undoOperationId?: string;
  /** Wire the operation was dispatched on; its undo uses the same one. Absent means 1. */
  requestSchema?: RequestSchema;
}

export interface RecoveredPropagationResult {
  recovered: true;
  kind: 'direct' | 'grid';
  projectId: string;
  scopeFileId: string | null;
  operationId: string;
  donorIdentities: RecoveredSegmentIdentity[];
  targetIdentities: SegmentIdentity[];
  changedTargetIdentities: SegmentIdentity[];
  receipt: BatchEditReceipt | BatchEditReceiptV2;
  count: number;
  operationToken: string;
  projectSessionToken: number;
  undoOperationId?: string;
  /** Stored schema the ledger reported it under; its undo uses the same one. */
  requestSchema?: RequestSchema;
}

function propagationSchema(propagation: UndoablePropagation): RequestSchema {
  return propagation.requestSchema ?? 1;
}

export type UndoablePropagation = PropagationResult | GridPropagationResult | RecoveredPropagationResult;

interface PendingPropagationOperation {
  signature: string;
  request: BatchSegmentEditRequestV2;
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
  request: GridPropagationRequestV2 | null;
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
  request: UndoSegmentBatchRequest | UndoSegmentBatchRequestV2;
  /**
   * Command the exact bytes above were, or will be, sent to. Retained with
   * the request so an uncertain undo replays under its own schema. Absent
   * means 1.
   */
  requestSchema?: RequestSchema;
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
  /** History stores the complete target state, so presence undoes and redoes with the text. */
  previousPresent: boolean;
  newPresent: boolean;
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
  /**
   * A panel-requested insert into the target editor — glossary term picks,
   * QA suggestions. The request is bound to the selection token it was made
   * under so a stale request can never land in a later segment's draft.
   * The target editor claims and clears it when applying.
   */
  pendingTargetInsert: { text: string; selectionToken: string } | null;
  /**
   * The draft's presence, the other half of the pair. Every read sets it from
   * the row; every edit sets it explicitly. It is never inferred from
   * `editingTarget === ''`: an empty present draft saves as `Set("")`, an
   * absent one as `Unset`.
   */
  editingTargetPresent: boolean;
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
  batchRecovery: BatchRecoveryPhase;
  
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
  recoverBatchOperations: (
    projectId: string,
    binding: NativeWindowHostBinding,
    current: () => boolean,
  ) => Promise<void>;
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
  /** Typing makes the draft present, whatever the text. */
  setEditingTarget: (target: string) => void;
  /** Present with empty text: the line is deliberately empty. */
  markTargetIntentionallyEmpty: () => void;
  /** Absent: the line goes back to untranslated. */
  clearTargetToUntranslated: () => void;
  saveSegment: () => Promise<boolean>;
  /** Re-read committed segments without disturbing an open draft. */
  refreshCommittedSegments: () => Promise<void>;
  /** Abandon a conflicted draft and take the committed text instead. */
  discardConflictedDraft: () => Promise<boolean>;
  confirmSegment: () => Promise<void>;
  copySourceToTarget: () => void;
  insertMatch: (target: string) => void;
  /** Ask the target editor to insert text at its caret in the current draft. */
  requestTargetInsert: (text: string) => void;
  /** The target editor claims a pending insert it is about to apply. */
  consumeTargetInsert: () => void;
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
  /**
   * Presence defaults to the draft's current presence before and present
   * after, which is what typing does; the presence actions pass theirs.
   */
  pushHistory: (previousValue: string, newValue: string, presence?: { previous: boolean; next: boolean }) => void;
  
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
            state.editingTarget !== initial.editingTarget ||
            state.editingTargetPresent !== initial.editingTargetPresent) draftMoved = true;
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
    // and its presence are compared too so an unchecked write from elsewhere
    // is still caught — including one that only changed presence.
    const conflict = discard
      ? null
      : state.isDirty && baseline &&
        (!committed || committed.revision !== baseline.revision || committed.target !== baseline.target ||
          committed.target_present !== baseline.target_present)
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
      editingTargetPresent: keepDraft ? state.editingTargetPresent : committed?.target_present ?? false,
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

type RecoveryReason = Extract<BatchRecoveryPhase, { phase: 'blocked' }>['reason'];

class BatchRecoveryFailure extends Error {
  constructor(
    readonly reason: RecoveryReason,
    message: string,
    readonly operation?: { operationId: string; kind: string; requestSchema: number },
  ) {
    super(message);
    this.name = 'BatchRecoveryFailure';
  }
}

class StaleBatchRecovery extends Error {
  constructor() {
    super('Batch recovery context changed before convergence.');
    this.name = 'StaleBatchRecovery';
  }
}

/**
 * A retained uncertain request with the schema its bytes belong to. Direct
 * and grid propagation dispatch on V2; an undo follows its original, so it
 * is V1 only for a recovered schema-1 propagation. Each is matched only
 * against the ledger list of its own schema.
 */
type RetainedRecovery =
  | { kind: 'direct'; schema: 2; reference: PendingPropagationOperation; request: RecoverableBatchRequestV2 & { kind: 'direct' } }
  | { kind: 'grid'; schema: 2; reference: PendingGridPropagationOperation; request: RecoverableBatchRequestV2 & { kind: 'grid' } }
  | { kind: 'undo'; schema: 1; reference: PendingUndoOperation; request: RecoverableBatchRequest & { kind: 'undo' } }
  | { kind: 'undo'; schema: 2; reference: PendingUndoOperation; request: RecoverableBatchRequestV2 & { kind: 'undo' } };

type RecoveryTerminal =
  | { schema: 1; request: RecoverableBatchRequest; outcome: BatchEditOutcome }
  | { schema: 2; request: RecoverableBatchRequestV2; outcome: BatchEditOutcomeV2 };

function captureRetainedRecovery(state: EditorState, projectId: string): RetainedRecovery[] {
  const captured: RetainedRecovery[] = [];
  if (state.pendingPropagationOperation) {
    const pending = state.pendingPropagationOperation;
    const request = retainedDirectCanonical(pending.request, projectId);
    if (!pending.uncertain || !request) throw new BatchRecoveryFailure(
      'reconciliation', 'A retained direct propagation cannot be safely matched for recovery.');
    captured.push({ kind: 'direct', schema: 2, reference: pending, request: { kind: 'direct', request } });
  }
  if (state.pendingGridPropagationOperation) {
    const pending = state.pendingGridPropagationOperation;
    const request = pending.request && retainedGridCanonical(pending.request, projectId);
    if (pending.phase !== 'uncertain' || !request) throw new BatchRecoveryFailure(
      'reconciliation', 'A retained grid propagation cannot be safely matched for recovery.');
    captured.push({ kind: 'grid', schema: 2, reference: pending, request: { kind: 'grid', request } });
  }
  if (state.pendingUndoOperation) {
    const pending = state.pendingUndoOperation;
    const request = retainedUndoCanonical(pending.request, projectId);
    if (!pending.uncertain || !request) throw new BatchRecoveryFailure(
      'reconciliation', 'A retained propagation undo cannot be safely matched for recovery.');
    if (pending.requestSchema === 2) captured.push({ kind: 'undo', schema: 2, reference: pending, request: { kind: 'undo', request } });
    else captured.push({ kind: 'undo', schema: 1, reference: pending, request: { kind: 'undo', request } });
  }
  return captured;
}

function retainedMatchesRecovered(retained: RetainedRecovery, recovered: RecoverableBatchRequest | RecoverableBatchRequestV2, schema: RequestSchema): boolean {
  return retained.schema === schema && retained.kind === recovered.kind &&
    sameCanonicalValue(retained.request.request, recovered.request);
}

function retainedStillExact(retained: RetainedRecovery, state: EditorState, projectId: string): boolean {
  if (retained.kind === 'direct') {
    return state.pendingPropagationOperation === retained.reference && retained.reference.uncertain &&
      sameCanonicalValue(retainedDirectCanonical(retained.reference.request, projectId), retained.request.request);
  }
  if (retained.kind === 'grid') {
    return state.pendingGridPropagationOperation === retained.reference && retained.reference.phase === 'uncertain' &&
      Boolean(retained.reference.request) &&
      sameCanonicalValue(retainedGridCanonical(retained.reference.request!, projectId), retained.request.request);
  }
  return state.pendingUndoOperation === retained.reference && retained.reference.uncertain &&
    sameCanonicalValue(retainedUndoCanonical(retained.reference.request, projectId), retained.request.request);
}

function clearExactRetained(retained: RetainedRecovery, set: (state: Partial<EditorState>) => void,
  get: () => EditorState, projectId: string): void {
  if (!retainedStillExact(retained, get(), projectId)) throw new BatchRecoveryFailure(
    'reconciliation', 'Retained batch state changed while recovery was reconciling committed rows.');
  if (retained.kind === 'direct') set({ pendingPropagationOperation: null });
  else if (retained.kind === 'grid') set({ pendingGridPropagationOperation: null });
  else set({ pendingUndoOperation: null });
}

function validateExactRetainedResponse(value: unknown, retained: RetainedRecovery): BatchEditResponse | BatchEditResponseV2 | null {
  if (retained.kind === 'direct') return validateDirectBatchResponseV2(value, retained.reference.request);
  if (retained.kind === 'grid') return retained.reference.request
    ? validateGridBatchResponseV2(value, retained.reference.request, retained.reference.groups)
    : null;
  const propagation = retained.reference.propagation;
  const targetIdentities = propagation.targetIdentities ??
    ('targetSegmentIds' in propagation ? propagation.targetSegmentIds.map(segmentId => ({
      projectId: propagation.projectId,
      fileId: propagation.fileId,
      segmentId,
    })) : []);
  const changedCount = 'propagated' in propagation ? propagation.propagated : propagation.count;
  if (!propagation.receipt || !propagation.changedTargetIdentities) return null;
  if (retained.schema === 2) {
    return propagationSchema(propagation) === 2
      ? validateUndoBatchResponseV2(value, retained.reference.request, targetIdentities,
        propagation.changedTargetIdentities, changedCount, propagation.receipt as BatchEditReceiptV2)
      : null;
  }
  return validateUndoBatchResponse(value, retained.reference.request, targetIdentities,
    propagation.changedTargetIdentities, changedCount, propagation.receipt as BatchEditReceipt);
}

function recoveredResult(latest: RecoveredPropagation | RecoveredPropagationV2, projectSessionToken: number, attempt: number, schema: RequestSchema): RecoveredPropagationResult {
  const targetIdentities = latest.targets.map(identity => ({
    projectId: identity.project_id,
    fileId: identity.file_id!,
    segmentId: identity.segment_id,
  }));
  return {
    recovered: true,
    kind: latest.kind,
    projectId: latest.project_id,
    scopeFileId: latest.scope_file_id,
    operationId: latest.operation_id,
    donorIdentities: latest.donors,
    targetIdentities,
    changedTargetIdentities: latest.receipt.changes.flatMap((change, index) =>
      change.changed && targetIdentities[index] ? [targetIdentities[index]!] : []),
    receipt: latest.receipt,
    count: latest.receipt.changes.filter(change => change.changed).length,
    operationToken: `recovery-${attempt}-${latest.operation_id}`,
    projectSessionToken,
    requestSchema: schema,
  };
}

async function loadRecoveryRows(
  projectId: string,
  fileId: string | null,
  currentIdentity: string | null,
  initialDraft: { target: string; present: boolean },
  isCurrent: () => boolean,
  set: (state: Partial<EditorState>) => void,
  get: () => EditorState,
): Promise<void> {
  let rows: Segment[];
  try {
    rows = fileId ? await segmentApi.listByFile(fileId) : await segmentApi.listByProject(projectId);
  } catch (error) {
    throw new BatchRecoveryFailure('unavailable', errorText(error));
  }
  if (!isCurrent()) throw new StaleBatchRecovery();
  if (!Array.isArray(rows) || rows.some(row => !validRecoveryRow(row, projectId, fileId)) ||
    new Set(rows.map(compositeKey)).size !== rows.length) throw new BatchRecoveryFailure(
      'malformed', 'Committed recovery rows were malformed or did not belong to the captured project selection.');
  const state = get();
  if (state.isDirty || state.committedConflict || state.editingTarget !== initialDraft.target ||
    state.editingTargetPresent !== initialDraft.present ||
    (state.currentSegment ? compositeKey(state.currentSegment) : null) !== currentIdentity) throw new BatchRecoveryFailure(
      'reconciliation', 'The editor selection or draft changed while batch recovery was running.');
  const currentSegment = currentIdentity ? rows.find(row => compositeKey(row) === currentIdentity) ?? null : null;
  if (currentIdentity && !currentSegment) throw new BatchRecoveryFailure(
    'reconciliation', 'The selected segment disappeared while batch recovery was running.');
  const filteredSegments = applyFilters(rows, state.filterStatus, state.filterMatchType,
    state.filterQaIssues, state.segmentsWithQaIssues, state.searchQuery);
  set({
    segments: rows,
    filteredSegments,
    currentSegment,
    currentSegmentIndex: currentSegment ? filteredSegments.findIndex(row => sameSegment(row, currentSegment)) : -1,
    editingTarget: currentSegment?.target ?? '',
    editingTargetPresent: currentSegment?.target_present ?? false,
    isDirty: false,
    committedConflict: null,
    segmentContext: state.segmentContext && currentSegment
      ? { ...state.segmentContext, current: currentSegment }
      : state.segmentContext,
  });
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
      pendingTargetInsert: null,
      editingTargetPresent: false,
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
      batchRecovery: { phase: 'idle' },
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
          editingTargetPresent: false,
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
          ...(preservePropagation ? {} : { lastPropagation: null, batchRecovery: { phase: 'idle' } }),
          selectionGeneration,
          selectionOwnerToken: get().selectionToken,
        });
        if (!preservePropagation) {
          latestPropagationOperationToken = null;
          retainedRecoveryNotices = null;
        }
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
          set({ currentSegment: null, editingTarget: '', editingTargetPresent: false, isDirty: false, segmentContext: null, segmentContextRequest: null, segments: [], filteredSegments: [], currentSegmentIndex: 0, navigationHistory: [], navigationHistoryIndex: -1, segmentsWithQaIssues: new Set(), isLoading: false });
          return;
        }
        set({ isLoading: true, error: null, selectionGeneration, selectionOwnerToken: get().selectionToken, currentSegment: null, editingTarget: '', editingTargetPresent: false, isDirty: false, segmentContext: null, segmentContextRequest: null, segments: [], filteredSegments: [], currentSegmentIndex: 0, navigationHistory: [], navigationHistoryIndex: -1, segmentsWithQaIssues: new Set() });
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
            editingTargetPresent: filtered[0]?.target_present ?? false,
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
          set({ segments: [], filteredSegments: [], currentSegment: null, editingTarget: '', editingTargetPresent: false, isDirty: false, segmentContext: null, segmentContextRequest: null, isLoading: false, selectionGeneration, selectionOwnerToken: get().selectionToken });
          return;
        }
        set({ isLoading: true, error: null, selectionGeneration, selectionOwnerToken: get().selectionToken, currentSegment: null, editingTarget: '', editingTargetPresent: false, isDirty: false, segmentContext: null, segmentContextRequest: null, segments: [], filteredSegments: [], currentSegmentIndex: 0, navigationHistory: [], navigationHistoryIndex: -1, segmentsWithQaIssues: new Set() });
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
            editingTargetPresent: filtered[0]?.target_present ?? false,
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

      recoverBatchOperations: async (projectId, binding, current) => {
        const attempt = ++batchRecoveryAttemptToken;
        const project = useProjectStore.getState();
        const projectSessionToken = project.getProjectSessionToken();
        const previousRecovery = get().batchRecovery;
        const fileId = project.currentFile?.id ?? null;
        const selectionToken = selectionRequestToken;
        const selectionGeneration = get().selectionGeneration;
        const selectionOwnerToken = get().selectionOwnerToken;
        const currentIdentity = get().currentSegment ? compositeKey(get().currentSegment!) : null;
        let retainedForGuard: RetainedRecovery[] | null = null;
        let retainedSlotsForGuard: {
          direct: PendingPropagationOperation | null;
          grid: PendingGridPropagationOperation | null;
          undo: PendingUndoOperation | null;
        } | null = null;
        let noticeSession: typeof retainedRecoveryNotices = null;
        let noticeBaseline = new Map<string, RecoveredBatchNotice>();
        let notices = new Map<string, RecoveredBatchNotice>();
        const clearedRetained = new Set<string>();
        const safeCurrent = (): boolean => {
          try { return current(); } catch { return false; }
        };
        if (!safeCurrent() || project.currentProject?.id !== projectId || project.isTransitioning ||
          (project.currentFile && project.currentFile.project_id !== projectId)) throw new StaleBatchRecovery();
        set({ batchRecovery: { phase: 'recovering', projectId, projectSessionToken },
          ...(get().lastPropagation && 'recovered' in get().lastPropagation! ? { lastPropagation: null } : {}) });
        const isCurrent = (): boolean => {
          const activeProject = useProjectStore.getState();
          const recovery = get().batchRecovery;
          return attempt === batchRecoveryAttemptToken && safeCurrent() && recovery.phase === 'recovering' &&
            recovery.projectId === projectId && recovery.projectSessionToken === projectSessionToken &&
            activeProject.currentProject?.id === projectId && !activeProject.isTransitioning &&
            activeProject.getProjectSessionToken() === projectSessionToken &&
            (activeProject.currentFile?.id ?? null) === fileId &&
            (!activeProject.currentFile || activeProject.currentFile.project_id === projectId) &&
            selectionToken === selectionRequestToken && get().selectionGeneration === selectionGeneration &&
            get().selectionOwnerToken === selectionOwnerToken;
        };
        const requireCurrent = (): void => {
          if (!isCurrent()) throw new StaleBatchRecovery();
        };
        const requireRetainedStable = (): void => {
          if (!retainedSlotsForGuard) return;
          const state = get();
          if (state.pendingPropagationOperation !== retainedSlotsForGuard.direct ||
            state.pendingGridPropagationOperation !== retainedSlotsForGuard.grid ||
            state.pendingUndoOperation !== retainedSlotsForGuard.undo ||
            retainedForGuard?.some(retained => !clearedRetained.has(retained.request.request.operation_id) &&
              !retainedStillExact(retained, state, projectId))) throw new BatchRecoveryFailure(
            'reconciliation', 'Retained batch state was replaced while recovery was running.');
        };
        const checkpoint = (): void => {
          requireCurrent();
          requireRetainedStable();
        };
        const checkpointCurrent = (): boolean => {
          checkpoint();
          return true;
        };
        const discover = async (): Promise<RecoveryState> => {
          checkpoint();
          let value: unknown;
          try {
            value = await batchEditApi.discoverBatchRecovery(projectId);
          } catch (error) {
            throw new BatchRecoveryFailure('unavailable', errorText(error));
          }
          checkpoint();
          const validated = validateBatchRecoveryState(value, projectId);
          if (!validated) throw new BatchRecoveryFailure('malformed', 'Batch recovery discovery returned malformed data.');
          const unsupported = validated.unacknowledged.find(operation => operation.state === 'unsupported');
          if (unsupported?.state === 'unsupported') throw new BatchRecoveryFailure(
            'unsupported', `Batch operation ${unsupported.operation_id} requires a compatible HouseCat version.`, {
              operationId: unsupported.operation_id,
              kind: unsupported.kind,
              requestSchema: unsupported.request_schema,
            });
          return validated;
        };
        const resume = async (operation: RecoverableBatchOperation & { state: 'pending' }): Promise<BatchEditResponse> => {
          checkpoint();
          let value: unknown;
          try {
            value = await batchEditApi.resumeBatchOperation({ operation_id: operation.operation_id, project_id: projectId }, binding);
          } catch (error) {
            throw new BatchRecoveryFailure('unavailable', errorText(error));
          }
          checkpoint();
          const response = validateRecoveryResponse(value, operation.operation_id, operation.request);
          if (!response) throw new BatchRecoveryFailure('malformed', `Batch operation ${operation.operation_id} returned a malformed resume response.`);
          return response;
        };
        // A schema-2 dispatch resumes through the version-dispatched command
        // and must answer under schema 2.
        const resumeV2 = async (operation: RecoverableBatchOperationV2 & { state: 'pending' }): Promise<BatchEditResponseV2> => {
          checkpoint();
          let value: unknown;
          try {
            value = await batchEditApi.resumeBatchOperationV2({ operation_id: operation.operation_id, project_id: projectId }, binding);
          } catch (error) {
            throw new BatchRecoveryFailure('unavailable', errorText(error));
          }
          checkpoint();
          const response = validateResumedResponseV2(value, operation.operation_id, operation.request);
          if (!response) throw new BatchRecoveryFailure('malformed', `Batch operation ${operation.operation_id} returned a malformed resume response.`);
          return response;
        };
        const replay = async (retained: RetainedRecovery): Promise<BatchEditResponse | BatchEditResponseV2> => {
          checkpoint();
          let value: unknown;
          try {
            // The exact retained bytes go back to the command they were
            // written for: schema 2 for the store's own dispatches, and for
            // an undo whichever schema its original was.
            value = retained.kind === 'direct'
              ? await batchEditApi.applySegmentBatchV2(retained.reference.request, binding)
              : retained.kind === 'grid'
                ? await batchEditApi.applyGridPropagationV2(retained.reference.request!, binding)
                : retained.schema === 2
                  ? await batchEditApi.undoSegmentBatchV2(retained.reference.request, binding)
                  : await batchEditApi.undoSegmentBatch(retained.reference.request, binding);
          } catch (error) {
            throw new BatchRecoveryFailure('unavailable', errorText(error));
          }
          checkpoint();
          const operationId = retained.request.request.operation_id;
          const response = retained.schema === 2
            ? validateRecoveryResponseV2(value, operationId, retained.request)
            : validateRecoveryResponse(value, operationId, retained.request);
          if (!response) throw new BatchRecoveryFailure('malformed', `Retained batch operation ${operationId} returned a malformed replay response.`);
          if (!validateExactRetainedResponse(response, retained)) throw new BatchRecoveryFailure(
            'malformed', `Retained batch operation ${operationId} did not return its exact expected receipt.`);
          if ('rejected' in response.outcome && response.outcome.rejected.code === 'operation_id_reused') throw new BatchRecoveryFailure(
            'reconciliation', `Retained batch operation ${operationId} does not match the durable request with that ID.`);
          return response;
        };
        const acknowledge = async (operationId: string): Promise<string> => {
          checkpoint();
          let value: unknown;
          try {
            value = await batchEditApi.acknowledgeBatchOperation({ operation_id: operationId, project_id: projectId }, binding);
          } catch (error) {
            throw new BatchRecoveryFailure('unavailable', errorText(error));
          }
          checkpoint();
          const timestamp = validateAcknowledgement(value, operationId);
          if (!timestamp) throw new BatchRecoveryFailure('malformed', `Batch operation ${operationId} returned a malformed acknowledgement.`);
          return timestamp;
        };

        try {
          if (!canonicalUuid(projectId) || binding.app_id !== 'housecat' || binding.project_id !== projectId ||
            typeof binding.session_id !== 'string' || binding.session_id.length === 0 ||
            typeof binding.window_id !== 'string' || binding.window_id.length === 0 ||
            !Number.isInteger(binding.generation) || binding.generation < 0 || binding.generation > 0xffff_ffff ||
            get().isLoading || get().isDirty || Boolean(get().committedConflict)) throw new BatchRecoveryFailure(
              'reconciliation', 'The accepted editor context is not safe for batch recovery.');
          const reuseNotices = (previousRecovery.phase === 'blocked' || previousRecovery.phase === 'ready') &&
            previousRecovery.projectId === projectId && previousRecovery.projectSessionToken === projectSessionToken &&
            retainedRecoveryNotices?.projectId === projectId &&
            retainedRecoveryNotices.projectSessionToken === projectSessionToken;
          noticeSession = {
            projectId,
            projectSessionToken,
            notices: new Map(reuseNotices ? retainedRecoveryNotices!.notices : []),
          };
          retainedRecoveryNotices = noticeSession;
          notices = new Map(noticeSession.notices);
          noticeBaseline = new Map(noticeSession.notices);
          await get().awaitProjectMutations(projectId);
          checkpoint();

          let retained: RetainedRecovery[] | null = null;
          let nextInitial: RecoveryState | null = null;
          // Each schema's list is searched under its own schema only.
          const findDiscovered = (state: RecoveryState, operationId: string) => {
            const v1 = state.unacknowledged.find(operation => operation.operation_id === operationId);
            if (v1) return { schema: 1 as const, operation: v1 };
            const v2 = state.unacknowledged_v2.find(operation => operation.operation_id === operationId);
            return v2 ? { schema: 2 as const, operation: v2 } : null;
          };
          const sameLatest = (left: RecoveryState, right: RecoveryState | { latest_propagation: RecoveredPropagation | null; latest_propagation_v2: RecoveredPropagationV2 | null }) =>
            sameCanonicalValue(left.latest_propagation, right.latest_propagation) &&
            sameCanonicalValue(left.latest_propagation_v2, right.latest_propagation_v2);
          for (let pass = 0; pass < 3; pass += 1) {
            const initial = nextInitial ?? await discover();
            nextInitial = null;
            if (!retained) {
              const capturedState = get();
              retainedSlotsForGuard = {
                direct: capturedState.pendingPropagationOperation,
                grid: capturedState.pendingGridPropagationOperation,
                undo: capturedState.pendingUndoOperation,
              };
              retained = captureRetainedRecovery(get(), projectId);
              retainedForGuard = retained;
              const retainedIds = retained.map(entry => entry.request.request.operation_id);
              if (new Set(retainedIds).size !== retainedIds.length) throw new BatchRecoveryFailure(
                'reconciliation', 'Retained batch operations contain a duplicate durable ID.');
              for (const local of retained) {
                const found = findDiscovered(initial, local.request.request.operation_id);
                if (found && (found.operation.state === 'unsupported' ||
                  !retainedMatchesRecovered(local, found.operation.request, found.schema))) throw new BatchRecoveryFailure(
                  'reconciliation', `Retained batch operation ${local.request.request.operation_id} does not match discovery.`);
              }
            }

            const terminals = new Map<string, RecoveryTerminal>();
            for (const operation of initial.unacknowledged) {
              if (operation.state === 'unsupported') throw new BatchRecoveryFailure('unsupported', 'Unsupported batch operation.');
              let response: BatchEditResponse = operation.state === 'pending' ? await resume(operation) : {
                operation_id: operation.operation_id,
                outcome: operation.outcome,
              };
              const local = retained.find(candidate => candidate.request.request.operation_id === operation.operation_id);
              if (local) {
                const exact = local.schema === 1 ? validateExactRetainedResponse(response, local) : null;
                if (!exact) throw new BatchRecoveryFailure(
                  'malformed', `Retained batch operation ${operation.operation_id} did not return its exact expected receipt.`);
                response = exact;
              }
              terminals.set(operation.operation_id, { schema: 1, request: operation.request, outcome: response.outcome });
              notices.set(operation.operation_id, {
                operationId: operation.operation_id,
                kind: operation.request.kind,
                outcome: response.outcome,
                acknowledgedAt: null,
              });
            }
            for (const operation of initial.unacknowledged_v2) {
              let response: BatchEditResponseV2 = operation.state === 'pending' ? await resumeV2(operation) : {
                operation_id: operation.operation_id,
                outcome: operation.outcome,
              };
              const local = retained.find(candidate => candidate.request.request.operation_id === operation.operation_id);
              if (local) {
                const exact = local.schema === 2 ? validateExactRetainedResponse(response, local) : null;
                if (!exact) throw new BatchRecoveryFailure(
                  'malformed', `Retained batch operation ${operation.operation_id} did not return its exact expected receipt.`);
                response = exact as BatchEditResponseV2;
              }
              terminals.set(operation.operation_id, { schema: 2, request: operation.request, outcome: response.outcome });
              notices.set(operation.operation_id, {
                operationId: operation.operation_id,
                kind: operation.request.kind,
                outcome: response.outcome,
                acknowledgedAt: null,
              });
            }
            for (const local of retained) {
              const operationId = local.request.request.operation_id;
              if (clearedRetained.has(operationId)) continue;
              if (terminals.has(operationId)) continue;
              const response = await replay(local);
              terminals.set(operationId, local.schema === 2
                ? { schema: 2, request: local.request, outcome: response.outcome as BatchEditOutcomeV2 }
                : { schema: 1, request: local.request, outcome: response.outcome as BatchEditOutcome });
              notices.set(operationId, {
                operationId,
                kind: local.kind,
                outcome: response.outcome,
                acknowledgedAt: null,
              });
            }

            checkpoint();
            await loadRecoveryRows(projectId, fileId, currentIdentity,
              { target: get().editingTarget, present: get().editingTargetPresent }, checkpointCurrent, set, get);
            checkpoint();
            for (const local of retained) {
              if (clearedRetained.has(local.request.request.operation_id)) continue;
              const terminal = terminals.get(local.request.request.operation_id);
              if (terminal && retainedMatchesRecovered(local, terminal.request, terminal.schema)) {
                if (!retainedSlotsForGuard) throw new BatchRecoveryFailure(
                  'reconciliation', 'Retained batch slot ownership was unavailable during recovery.');
                if (local.kind === 'direct') retainedSlotsForGuard.direct = null;
                else if (local.kind === 'grid') retainedSlotsForGuard.grid = null;
                else retainedSlotsForGuard.undo = null;
                clearExactRetained(local, set, get, projectId);
                clearedRetained.add(local.request.request.operation_id);
              }
            }

            let verification = await discover();
            for (const [operationId, terminal] of terminals) {
              const found = findDiscovered(verification, operationId);
              if (!found) continue;
              if (found.schema !== terminal.schema || found.operation.state !== 'completed' ||
                !sameCanonicalValue(found.operation.request, terminal.request) ||
                !sameCanonicalValue(found.operation.outcome, terminal.outcome)) throw new BatchRecoveryFailure(
                  'reconciliation', `Batch operation ${operationId} did not remain terminal during recovery.`);
            }
            if ([...verification.unacknowledged, ...verification.unacknowledged_v2].some(operation => !terminals.has(operation.operation_id))) {
              nextInitial = verification;
              continue;
            }
            let pairedLatest = { latest_propagation: initial.latest_propagation, latest_propagation_v2: initial.latest_propagation_v2 };
            if (!sameLatest(verification, pairedLatest)) {
              pairedLatest = { latest_propagation: verification.latest_propagation, latest_propagation_v2: verification.latest_propagation_v2 };
              await loadRecoveryRows(projectId, fileId, currentIdentity,
                { target: get().editingTarget, present: get().editingTargetPresent }, checkpointCurrent, set, get);
              verification = await discover();
              if (!sameLatest(verification, pairedLatest)) {
                nextInitial = verification;
                continue;
              }
            }

            if (!noticeSession || retainedRecoveryNotices !== noticeSession) throw new StaleBatchRecovery();
            for (const operationId of terminals.keys()) {
              const notice = notices.get(operationId);
              if (notice) noticeSession.notices.set(operationId, notice);
            }

            for (const operationId of terminals.keys()) {
              const acknowledgedAt = await acknowledge(operationId);
              const notice = notices.get(operationId);
              if (notice) {
                const acknowledged = { ...notice, acknowledgedAt };
                notices.set(operationId, acknowledged);
                noticeSession.notices.set(operationId, acknowledged);
              }
            }
            const finalState = await discover();
            if (finalState.unacknowledged.length > 0 || finalState.unacknowledged_v2.length > 0 ||
              !sameLatest(finalState, pairedLatest)) {
              nextInitial = finalState;
              continue;
            }

            checkpoint();
            // The ledger reports the newest propagation under exactly one schema.
            const latestSchema: RequestSchema = finalState.latest_propagation_v2 ? 2 : 1;
            const latest = finalState.latest_propagation ?? finalState.latest_propagation_v2;
            const propagation = latest?.undo_state.state === 'ready'
              ? recoveredResult(latest, projectSessionToken, attempt, latestSchema)
              : null;
            if (propagation) latestPropagationOperationToken = propagation.operationToken;
            else latestPropagationOperationToken = null;
            set({
              lastPropagation: propagation,
              batchRecovery: {
                phase: 'ready',
                projectId,
                projectSessionToken,
                notices: Array.from(noticeSession.notices.values()),
                latestUndo: latest ? { operationId: latest.operation_id, undoState: latest.undo_state } : null,
              },
            });
            return;
          }
          throw new BatchRecoveryFailure(
            'reconciliation', 'Batch recovery did not reach a stable ledger and row snapshot after three passes.');
        } catch (error) {
          if (error instanceof StaleBatchRecovery || !isCurrent()) {
            if (noticeSession && retainedRecoveryNotices === noticeSession) retainedRecoveryNotices = {
              projectId: noticeSession.projectId,
              projectSessionToken: noticeSession.projectSessionToken,
              notices: noticeBaseline,
            };
            throw error instanceof StaleBatchRecovery ? error : new StaleBatchRecovery();
          }
          const failure = error instanceof BatchRecoveryFailure
            ? error
            : new BatchRecoveryFailure('unavailable', errorText(error));
          set({ batchRecovery: {
            phase: 'blocked',
            projectId,
            projectSessionToken,
            reason: failure.reason,
            message: failure.message,
            ...(failure.operation ? { operation: failure.operation } : {}),
          } });
          throw failure;
        }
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
          const preserveDraft = Boolean(current && latest.isDirty &&
            (latest.editingTarget !== current.target || latest.editingTargetPresent !== current.target_present));
          set({
            segments,
            filteredSegments: filtered,
            currentSegment: current,
            editingTarget: preserveDraft ? latest.editingTarget : current?.target ?? '',
            editingTargetPresent: preserveDraft ? latest.editingTargetPresent : current?.target_present ?? false,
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
        const editingPresentBeforeSave = get().editingTargetPresent;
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
          if (!saved || !sameSegment(get().currentSegment, currentSegment) || get().selectionOwnerToken !== selectionOwnerBeforeSave ||
            get().editingTarget !== editingTargetBeforeSave || get().editingTargetPresent !== editingPresentBeforeSave) return null;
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
          editingTargetPresent: resolvedSegment.target_present,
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

      // Set editing target (called on every keystroke). Typing makes the
      // draft present, whatever the text: deleting everything leaves a
      // present-empty draft, not an untranslated one.
      setEditingTarget: (target) => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        if (currentSegment && !isActiveSegment(currentSegment)) return;
        set({
          editingTarget: target,
          editingTargetPresent: true,
          isDirty: draftDiffers(target, true, currentSegment),
        });
      },

      markTargetIntentionallyEmpty: () => {
        if (!canEditEditor()) return;
        const { currentSegment, editingTarget, editingTargetPresent } = get();
        if (currentSegment && !isActiveSegment(currentSegment)) return;
        get().pushHistory(editingTarget, '', { previous: editingTargetPresent, next: true });
        set({
          editingTarget: '',
          editingTargetPresent: true,
          isDirty: draftDiffers('', true, currentSegment),
        });
      },

      clearTargetToUntranslated: () => {
        if (!canEditEditor()) return;
        const { currentSegment, editingTarget, editingTargetPresent } = get();
        if (currentSegment && !isActiveSegment(currentSegment)) return;
        get().pushHistory(editingTarget, '', { previous: editingTargetPresent, next: false });
        set({
          editingTarget: '',
          editingTargetPresent: false,
          isDirty: draftDiffers('', false, currentSegment),
        });
      },

      // Save current segment
      saveSegment: () => {
        if (!canSaveEditor()) return Promise.resolve(false);
        const { currentSegment, editingTarget, editingTargetPresent, isDirty, selectionOwnerToken } = get();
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
        const savedPresent = editingTargetPresent;
        const savedOwnerToken = selectionOwnerToken;
        const savedMutationKey = mutationKey(savedSegment, 'target');
        const savedMutationVersion = reserveMutation(savedMutationKey);
        queuedTargetBaselines.set(savedMutationKey, savedTarget);

        const runSave = async (): Promise<boolean> => {
          try {
          const newStatus: SegmentStatus = 'draft';

          // The revision this draft was based on. Presenting it is what
          // makes a concurrent commit a conflict rather than a silent
          // overwrite of whatever landed in the meantime. The write carries
          // the complete pair: Set(text) when present, Unset when absent.
          const acknowledged = await segmentApi.updateTargetState(
            savedSegment.id,
            { target: savedTarget, present: savedPresent },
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
            target_present: acknowledged?.target_present ?? savedPresent,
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
          const draftUnchanged = latest.editingTarget === savedTarget && latest.editingTargetPresent === savedPresent;
          const ownsEditor = ownsSelection && draftUnchanged;
          // Always reconcile the durable response into canonical segment data,
          // even when navigation/filtering moved the editor elsewhere. The
          // current editor baseline is separate and is reclaimed only by the
          // exact unchanged logical selection lineage above.
          set((state) => ({
            isDirty: sameCurrent ? (ownsEditor ? false : !draftUnchanged) : state.isDirty,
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
            latest.editingTarget !== savedTarget || latest.editingTargetPresent !== savedPresent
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
        const intendedPresent = get().editingTargetPresent;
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
            get().editingTarget !== intendedTarget || get().editingTargetPresent !== intendedPresent) return;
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
          const draftUnchanged = latest.editingTarget === confirmedTarget && latest.editingTargetPresent === intendedPresent;
          const ownsEditor = publishesVersion && ownsCurrent && draftUnchanged;

          // Update local state
          set((state) => ({
            isDirty: publishesVersion && ownsCurrent
              ? (ownsEditor ? false : !draftUnchanged)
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
              ? { ...state.currentSegment, target: confirmedTarget, target_present: intendedPresent, ...confirmed }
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
            get().editingTarget !== intendedTarget || get().editingTargetPresent !== intendedPresent ||
            confirmMutationVersion === null ||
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
            editingTargetPresent: true,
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
          editingTargetPresent: true,
          isDirty: true,
        });
      },

      // Ask the target editor to insert text at its caret. Ownership is
      // pinned to the current selection token; if the selection moves before
      // the editor applies it, the request is dropped rather than leaking
      // into another segment's draft.
      requestTargetInsert: (text) => {
        if (!canEditEditor() || !text) return;
        const { currentSegment, selectionToken } = get();
        if (currentSegment && !isActiveSegment(currentSegment)) return;
        if (!currentSegment) return;
        set({ pendingTargetInsert: { text, selectionToken } });
      },

      consumeTargetInsert: () => {
        if (get().pendingTargetInsert) set({ pendingTargetInsert: null });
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
          editingTargetPresent: true,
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
          editingTargetPresent: true,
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
        // The status change carries the editor's draft pair when it stands on
        // a dirty row — a status is a statement about the text it is set
        // against — and otherwise keeps the target exactly as committed.
        const flushesDraft = Boolean(ownedSegment) && get().isDirty;
        const statusTarget = ownedSegment ? get().editingTarget : segment.target;
        const statusPresent = ownedSegment ? get().editingTargetPresent : segment.target_present;
        const statusOwnerToken = get().selectionOwnerToken;
        const statusMutationKey = mutationKey(segment, 'target');
        const statusMutationVersion = reserveMutation(statusMutationKey);
        if (flushesDraft) queuedTargetBaselines.set(statusMutationKey, statusTarget);

        try {
          const acknowledged = await enqueueMutation(statusMutationKey, () => {
            const revision = queuedRevision(statusMutationKey, segment.revision);
            return flushesDraft
              ? segmentApi.updateTargetState(segment.id, { target: statusTarget, present: statusPresent }, status, { notification: 'interactive' }, revision)
              : segmentApi.updateStatus(segment.id, status, { notification: 'interactive' }, revision);
          });
          if (acknowledged) acknowledgeRevision(statusMutationKey, segment.revision, acknowledged.revision);
          const written = {
            target: acknowledged?.target ?? statusTarget,
            target_present: acknowledged?.target_present ?? statusPresent,
            status: acknowledged?.status ?? status,
            ...(acknowledged ? { revision: acknowledged.revision } : {}),
          };
          const latest = get();
          const publishesVersion = publishMutation(statusMutationKey, statusMutationVersion);
          const ownsCurrent = Boolean(ownedSegment) && sameSegment(latest.currentSegment, ownedSegment);
          const draftUnchanged = latest.editingTarget === statusTarget && latest.editingTargetPresent === statusPresent;
          const ownsEditor = publishesVersion && ownsCurrent && draftUnchanged && latest.selectionOwnerToken === statusOwnerToken;
          set((state) => ({
            isDirty: publishesVersion && ownsCurrent ? (ownsEditor ? false : !draftUnchanged) : state.isDirty,
            segments: publishesVersion ? state.segments.map((s) =>
              sameSegment(s, segment) ? { ...s, ...written } : s
            ) : state.segments,
            filteredSegments: publishesVersion ? state.filteredSegments.map((s) =>
              sameSegment(s, segment) ? { ...s, ...written } : s
            ) : state.filteredSegments,
            currentSegment: publishesVersion && ownsCurrent && state.currentSegment
              ? { ...state.currentSegment, ...written }
              : state.currentSegment,
          }));
        } catch (error) {
          if (get().selectionOwnerToken !== statusOwnerToken ||
            !ownsMutation(statusMutationKey, statusMutationVersion) ||
            (ownedSegment && (!sameSegment(get().currentSegment, ownedSegment) ||
              get().editingTarget !== statusTarget || get().editingTargetPresent !== statusPresent))) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to update segment status',
            ...(error instanceof SegmentRevisionConflict && ownedSegment ? { committedConflict: CONFLICT_MESSAGE } : {}),
          });
        }
      },

      // Set filter status
      setFilterStatus: (status) => {
        const previousOwnerToken = get().selectionOwnerToken;
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, searchQuery, filterMatchType, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, editingTargetPresent, isDirty } = get();
        const filtered = applyFilters(segments, status, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, { target: editingTarget, present: editingTargetPresent }, isDirty);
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
        const { segments, filterStatus, searchQuery, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, editingTargetPresent, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, matchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, { target: editingTarget, present: editingTargetPresent }, isDirty);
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
        const { segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, editingTargetPresent, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, query);
        const selection = selectionForFilter(filtered, currentSegment, { target: editingTarget, present: editingTargetPresent }, isDirty);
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
        const { segments, filterStatus, filterMatchType, segmentsWithQaIssues, searchQuery, currentSegment, editingTarget, editingTargetPresent, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, enabled, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, { target: editingTarget, present: editingTargetPresent }, isDirty);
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
        
        // Find all segments with identical source text (excluding the source
        // segment itself). A present-empty recipient is deliberately empty and
        // is protected from propagation: it is not offered as a target.
        const normalizedSource = sourceSegment.source.toLowerCase().trim();
        return segments.filter(s =>
          !sameSegment(s, sourceSegment) &&
          s.project_id === sourceSegment.project_id &&
          (!activeFile || s.file_id === sourceSegment.file_id) &&
          s.source.toLowerCase().trim() === normalizedSource &&
          !s.locked && !isPresentEmpty(s)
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
              ? setTargetOf(pending.request.changes[0]?.patch.target) ?? predecessorDonorTarget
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
              responseValue = await batchEditApi.applySegmentBatchV2(pending.request, dispatchBinding);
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

            const response = validateDirectBatchResponseV2(responseValue, pending.request);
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

            const receipt: BatchEditReceiptV2 = response.outcome.applied.value;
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
              requestSchema: 2,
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
        // The undo follows the original's schema: a V2 receipt is reversed by
        // the V2 command and verified with presence; a V1 one keeps V1.
        const undoSchema = propagationSchema(lastPropagation);
        const pending: PendingUndoOperation = existingPending ?? {
          request: {
            operation_id: lastPropagation.undoOperationId ?? newOperationId(),
            project_id: lastPropagation.projectId,
            original_operation_id: lastPropagation.operationId,
          },
          requestSchema: undoSchema,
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
            const responseValue: unknown = pending.requestSchema === 2
              ? await batchEditApi.undoSegmentBatchV2(pending.request, dispatchBinding)
              : await batchEditApi.undoSegmentBatch(pending.request, dispatchBinding);
            const changedCount = 'propagated' in lastPropagation ? lastPropagation.propagated : lastPropagation.count;
            const response = pending.requestSchema === 2
              ? validateUndoBatchResponseV2(
                responseValue,
                pending.request,
                undoTargetIdentities,
                lastPropagation.changedTargetIdentities,
                changedCount,
                lastPropagation.receipt as BatchEditReceiptV2 | undefined,
              )
              : validateUndoBatchResponse(
                responseValue,
                pending.request,
                undoTargetIdentities,
                lastPropagation.changedTargetIdentities,
                changedCount,
                lastPropagation.receipt as BatchEditReceipt | undefined,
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
            const changesByComposite = new Map<string, SegmentChangeReceipt | SegmentChangeReceiptV2>(response.outcome.applied.value.changes.flatMap(change => {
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
              // A present-empty recipient is protected: kept, counted as skipped.
              if (target.locked || target.target || isPresentEmpty(target)) {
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

            const wireGroups: GridPropagationRequestV2['groups'] = [];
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
              const wireTargets: GridPropagationRequestV2['groups'][number]['targets'] = [];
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
            responseValue = await batchEditApi.applyGridPropagationV2(request, dispatchBinding);
          } catch (error) {
            const message = `${errorText(error)} The durable result is uncertain; retry the same propagation.`;
            if (get().pendingGridPropagationOperation?.operationToken === activePending.operationToken) {
              set({ pendingGridPropagationOperation: { ...activePending, request, phase: 'uncertain' },
                ...(ownsOriginalPublisher() ? { error: message } : {}) });
            }
            return result({ kind: 'uncertain', message }, request.operation_id, 0, activePending.targetIdentities.length);
          }

          const flattenedTargets = activePending.groups.flatMap(group => group.targets);
          const response = validateGridBatchResponseV2(responseValue, request, activePending.groups);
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

          const changesByComposite = new Map<string, SegmentChangeReceiptV2>();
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
          // An unchanged receipt entry is a recipient the backend kept, not one that failed.
          appliedResult.kept = response.outcome.applied.value.changes.filter(change => !change.changed).length;
          appliedResult.requestSchema = 2;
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
        const confirmedRevisions = new Map<string, number>();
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
            // Each confirmation presents the revision the row was read at (or
            // the one a queued save on it acknowledged), so a row that moved
            // under the bulk operation conflicts instead of being overwritten.
            const acknowledged = await enqueueMutation(mutationKey(segment, 'target'), () => segmentApi.confirm(segment.id, {
              notification: 'silent',
              operation: 'segment-batch-confirm',
              context: { segmentId: segment.id },
            }, queuedRevision(mutationKey(segment, 'target'), segment.revision)));
            if (acknowledged) {
              acknowledgeRevision(mutationKey(segment, 'target'), segment.revision, acknowledged.revision);
              confirmedRevisions.set(targetKey, acknowledged.revision);
            }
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
        const confirmedRow = (s: Segment): Segment => {
          const revision = confirmedRevisions.get(compositeKey(s));
          return { ...s, status: 'reviewed' as SegmentStatus, ...(revision === undefined ? {} : { revision }) };
        };
        const updatedSegments = latest.segments.map(s => {
          const key = compositeKey(s);
          const targetVersion = confirmMutationVersions.get(key);
          if (confirmedKeys.has(key) && targetVersion !== undefined && mutationVersionStillLatest(mutationKey(s, 'target'), targetVersion)) {
            return confirmedRow(s);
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
            ? confirmedRow(latest.currentSegment)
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
          // A present-empty row has no text but is translated state; clearing
          // to untranslated unsets it too.
          .filter(segment => segment.project_id === clearProjectId && (!clearFileId || segment.file_id === clearFileId) &&
            isActiveSegment(segment) && !segment.locked &&
            (segment.target.trim() !== '' || isPresentEmpty(segment) ||
              Boolean(queuedTargetBaselines.get(mutationKey(segment, 'target'))?.trim()) ||
              (sameSegment(segment, currentSegment) && isDirty && intendedTarget.trim() !== '')))
          .map(s => sameSegment(s, currentSegment) && isDirty ? { ...s, target: intendedTarget } : s);
        
        let cleared = 0;
        let failed = 0;
        let skipped = 0;
        const errors: string[] = [];
        const publisherErrors: string[] = [];
        const clearedKeys = new Set<string>();
        const clearedRevisions = new Map<string, number>();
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
            // Clearing is `Unset` on the schema-2 wire — for a present-empty
            // row as much as for a translated one — against the revision the
            // row was read at, or the one a queued save on it acknowledged.
            if (canonical?.target.trim() !== '' || (canonical && isPresentEmpty(canonical)) || clearAfterPendingSave) {
              const clearMutationKey = mutationKey(segment, 'target');
              const acknowledged = await enqueueMutation(clearMutationKey, () => segmentApi.updateTargetState(
                segment.id, { target: '', present: false }, EMPTY_TARGET_STATUS, {
                  notification: 'silent',
                  operation: 'segment-batch-clear',
                  context: { segmentId: segment.id },
                }, queuedRevision(clearMutationKey, canonical?.revision ?? segment.revision)));
              if (acknowledged) {
                acknowledgeRevision(clearMutationKey, canonical?.revision ?? segment.revision, acknowledged.revision);
                clearedRevisions.set(targetKey, acknowledged.revision);
              }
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
        const clearedRow = (s: Segment): Segment => {
          const revision = clearedRevisions.get(compositeKey(s));
          return { ...s, target: '', target_present: false, status: EMPTY_TARGET_STATUS, ...(revision === undefined ? {} : { revision }) };
        };
        const updatedSegments = latest.segments.map(s => {
          const key = compositeKey(s);
          const targetVersion = clearMutationVersions.get(key);
          if (clearedKeys.has(key) && targetVersion !== undefined && mutationVersionStillLatest(mutationKey(s, 'target'), targetVersion)) {
            return clearedRow(s);
          }
          return s;
        });

        const filtered = applyFilters(updatedSegments, latest.filterStatus, latest.filterMatchType, latest.filterQaIssues, latest.segmentsWithQaIssues, latest.searchQuery);

        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          isDirty: currentWasCleared ? (ownsEditor ? false : latest.editingTarget !== '' || latest.editingTargetPresent) : latest.isDirty,
          editingTarget: ownsEditor && currentWasCleared ? '' : latest.editingTarget,
          editingTargetPresent: ownsEditor && currentWasCleared ? false : latest.editingTargetPresent,
          currentSegment: currentWasCleared && latest.currentSegment
            ? clearedRow(latest.currentSegment)
            : latest.currentSegment,
        });
        
        return { cleared, skipped, failed };
      },

      // Push to undo history (called when editing)
      pushHistory: (previousValue, newValue, presence) => {
        const { currentSegment, undoStack, editingTargetPresent } = get();
        const previousPresent = presence?.previous ?? editingTargetPresent;
        const newPresent = presence?.next ?? true;
        if (!currentSegment || (previousValue === newValue && previousPresent === newPresent)) return;

        const entry: HistoryEntry = {
          projectId: currentSegment.project_id,
          fileId: currentSegment.file_id,
          segmentId: currentSegment.id,
          previousValue,
          newValue,
          previousPresent,
          newPresent,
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
          editingTargetPresent: lastEntry.previousPresent,
          isDirty: draftDiffers(lastEntry.previousValue, lastEntry.previousPresent, currentSegment),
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
          editingTargetPresent: lastEntry.newPresent,
          isDirty: draftDiffers(lastEntry.newValue, lastEntry.newPresent, currentSegment),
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
        const savedFromPresent = get().editingTargetPresent;
        if (isDirty) {
          const saved = await get().saveSegment();
          if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget || get().editingTargetPresent !== savedFromPresent) return;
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
          editingTargetPresent: segment.target_present,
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
        const savedFromPresent = get().editingTargetPresent;
        if (isDirty) {
          const saved = await get().saveSegment();
          if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget || get().editingTargetPresent !== savedFromPresent) return;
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
          editingTargetPresent: segment.target_present,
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
        const savedFromPresent = get().editingTargetPresent;
        const moveToBookmark = async (candidate: Segment) => {
          if (isDirty) {
            const saved = await get().saveSegment();
            if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget || get().editingTargetPresent !== savedFromPresent) return;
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
        const savedFromPresent = get().editingTargetPresent;
        const moveToBookmark = async (candidate: Segment) => {
          if (isDirty) {
            const saved = await get().saveSegment();
            if (!saved || !sameSegment(get().currentSegment, savedFromSegment) || get().selectionOwnerToken !== savedFromOwnerToken || get().editingTarget !== savedFromTarget || get().editingTargetPresent !== savedFromPresent) return;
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
  previousDraft: { target: string; present: boolean },
  wasDirty: boolean,
): Pick<EditorState, 'currentSegmentIndex' | 'currentSegment' | 'editingTarget' | 'editingTargetPresent' | 'isDirty'> {
  const retainedIndex = previous ? filtered.findIndex(segment => sameSegment(segment, previous)) : -1;
  if (retainedIndex >= 0 && previous) {
    return {
      currentSegmentIndex: retainedIndex,
      currentSegment: previous,
      editingTarget: previousDraft.target,
      editingTargetPresent: previousDraft.present,
      isDirty: wasDirty,
    };
  }
  const first = filtered[0] || null;
  return {
    currentSegmentIndex: 0,
    currentSegment: first,
    editingTarget: first?.target || '',
    editingTargetPresent: first?.target_present ?? false,
    isDirty: false,
  };
}

/** A deliberately empty target: present with no text. Protected from propagation. */
function isPresentEmpty(segment: Segment): boolean {
  return segment.target_present && segment.target === '';
}

/** Whether a draft pair differs from its committed row: text or presence. */
function draftDiffers(target: string, present: boolean, committed: Segment | null): boolean {
  return !committed || target !== committed.target || present !== committed.target_present;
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
