/**
 * Tauri API bindings for HouseCat
 *
 * This module provides type-safe wrappers around Tauri's invoke API
 * for communicating with the Rust backend.
 *
 * In browser mode, returns mock data for full UI testing without Tauri.
 */

import type {
  Project,
  ProjectFile,
  ProjectStats,
  DetailedProjectStats,
  PreTranslationSettings,
  PreTranslationResult,
  ImportResult,
  Segment,
  SegmentWithContext,
  SegmentStatus,
  SegmentNote,
  NoteType,
  FindReplaceSettings,
  FindReplaceResult,
  TranslationMemory,
  TranslationUnit,
  TmMatch,
  Glossary,
  GlossaryEntry,
  GlossarySourceForm,
  GlossaryTargetForm,
  GlossaryTermHit,
  SegmentTerminology,
  CommitInfo,
  CommitGraph,
  BranchInfo,
  VersionDiff,
  MergeResult,
  SegmentFileDiff,
  ExtensionAnalysis,
  UntrackedFile,
  SegmentChange,
  ChangeSummary,
  QaProfile,
  QaResult,
  BatchQaResult,
  AppSettings,
  TranslationResponse,
  GlossaryHint,
  CharacterCard,
  CharacterCardData,
  CharacterCardRevision,
  SaveCardResult,
  SpeakerMapping,
  StaleSegment,
  ReworkRequest,
  ReworkStatus,
  ReworkRequestPatch,
  CardSpec,
  VoiceContext,
  VoiceConsistencyResult,
} from '../types';
import type { ConfirmOutcome, EditRequest, EditRequestV2, EditResponse, EditResponseV2, SegmentSnapshotV2, TargetPresence } from '../types/operation';
import { emptyCardData } from '../types';

import {
  mockState,
  mockSegments,
  mockFiles,
  mockTMs,
  mockTmMatches,
  mockGlossaries,
  mockGlossaryEntries,
  mockCommits,
  mockBranches,
  mockCommitGraph,
  mockQaResult,
  mockBatchQaResult,
  mockQaProfile,
  mockSettings,
  mockProjectStats,
  mockDetailedStats,
  mockVersionDiff,
  mockCharacterCards,
  mockSpeakers,
} from './mockData';
import { backendErrorMessage } from './errors';
import { toast } from '../components/ui/Toast';
import { byteToUtf16Index, utf16Span } from './textSpans';

// =============================================================================
// Tauri Detection & Safe Invoke
// =============================================================================

/**
 * Check if we're running inside Tauri's native window
 */
const isTauri = (): boolean => {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
};

/**
 * Lazily imported invoke function (only loads when actually in Tauri)
 */
let tauriInvoke: typeof import('@tauri-apps/api/core').invoke | null = null;

/**
 * Invoke Tauri command (only used when in Tauri mode)
 */
export type NotificationPolicy = 'interactive' | 'silent';

export interface InvokeOptions {
  /** Whether a failed command should be surfaced to the user. */
  notification: NotificationPolicy;
  /** Stable operation name used for diagnostics and toast deduplication. */
  operation?: string;
  /** Non-sensitive context safe to include in diagnostics. */
  context?: Record<string, unknown>;
}

export type ApiInvokeOptions = Pick<InvokeOptions, 'notification' | 'operation' | 'context'>;

function newCorrelationId(): string {
  try {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
      return crypto.randomUUID();
    }
  } catch {
    // Fall through for older webviews.
  }
  return `hc-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

const DIAGNOSTIC_CONTEXT_KEYS = new Set([
  'projectId',
  'fileId',
  'segmentId',
  'tmId',
  'glossaryId',
  'cardId',
  'projectCount',
  'fileCount',
  'tmCount',
  'glossaryCount',
  'segmentCount',
]);

const DIAGNOSTIC_COMMAND_CODES = new Set([
  'create_project', 'get_project', 'list_projects', 'update_project', 'delete_project',
  'backup_project', 'restore_project', 'restore_project_portable', 'list_project_files',
  'get_project_stats', 'calculate_project_stats', 'pretranslate_project', 'get_segment',
  'list_segments_by_file', 'list_segments_by_project', 'update_segment_target',
  'apply_segment_edit', 'apply_segment_edit_v2',
  'confirm_segment', 'lock_segment', 'get_segment_with_context', 'add_segment_note',
  'get_segment_notes', 'find_in_project', 'replace_in_project', 'create_tm', 'get_tm',
  'list_tms', 'delete_tm', 'find_tm_matches', 'add_tu_to_tm', 'concordance_search',
  'create_glossary', 'get_glossary', 'list_glossaries', 'delete_glossary',
  'add_glossary_entry', 'list_glossary_entries', 'update_glossary_entry',
  'delete_glossary_entry', 'find_matching_terms', 'import_glossary',
  'export_glossary', 'list_character_cards',
  'get_character_card', 'create_character_card', 'save_character_card',
  'unlink_character_card', 'delete_character_card_globally', 'list_character_card_revisions',
  'import_character_card', 'export_character_card', 'read_character_avatar',
  'list_project_speakers', 'set_speaker_card', 'get_segment_character_card',
  'get_segment_voice_context', 'check_voice_consistency', 'list_stale_character_segments',
  'request_character_rework', 'list_rework_requests', 'update_rework_request', 'git_init',
  'git_is_repo', 'git_create_checkpoint', 'git_get_history', 'git_get_commit_graph',
  'git_list_branches', 'git_current_branch', 'git_create_branch', 'git_switch_branch',
  'git_merge_branch', 'git_delete_branch', 'git_rename_branch', 'git_merge_conflicts',
  'git_abort_merge', 'git_get_file_diff',
  'git_rollback_to', 'git_compare', 'git_has_changes',
  'git_analyze_extensions', 'git_track_extension_lfs', 'git_track_extension_text',
  'git_is_lfs_available', 'git_get_untracked_files', 'git_get_uncommitted_changes',
  'git_stage_segments', 'git_unstage_segments', 'git_get_staged_segments',
  'git_commit_translation_changes', 'import_file', 'reimport_file', 'restore_removed_segments', 'export_file', 'import_tmx',
  'import_bilingual_to_tm', 'export_tmx', 'translate_with_deepl', 'translate_with_openai',
  'translate_with_ollama', 'test_deepl_connection', 'test_openai_connection',
  'test_ollama_connection', 'detect_ollama_server', 'list_ollama_server_models',
  'generate_commit_message', 'run_qa_check', 'run_batch_qa', 'get_default_qa_profile',
  'get_settings', 'save_settings', 'get_data_directory', 'open_logs_directory',
  'start_watching_project', 'stop_watching_project', 'is_watching_project',
]);

const DIAGNOSTIC_OPERATION_CODES = new Set([
  'project-stats-refresh', 'project-detailed-stats-refresh', 'project-pretranslation',
  'glossary-match-refresh', 'file-import', 'file-reimport', 'project-files-refresh',
  'git-lfs-probe', 'git-extension-probe', 'segment-batch-save', 'tm-match-refresh',
  'qa-auto-check', 'character-revision-refresh', 'character-import-revision-refresh',
  'character-avatar-lookup', 'voice-context-lookup', 'ollama-detection',
  'auto-import-checkpoint', 'auto-import-scan', 'file-export', 'open-logs-directory',
  'segment-batch-clear', 'segment-batch-confirm', 'segment-batch-propagation',
  'segment-propagation', 'segment-propagation-undo',
  'startup-project-list', 'startup-settings-read',
  'character-stale-refresh', 'character-rework-refresh',
  'project-backup',
  'project-restore', 'project-restore-portable',
]);

function diagnosticCode(value: string, allowlist: Set<string>): string {
  return allowlist.has(value) ? value : 'unknown';
}

type DiagnosticCategory =
  | 'authentication'
  | 'rate_limit'
  | 'network'
  | 'configuration'
  | 'not_found'
  | 'validation'
  | 'backend';

function diagnosticCategory(error: unknown): DiagnosticCategory {
  const message = backendErrorMessage(error).toLowerCase();
  if (/auth|credential|api key|unauthori[sz]ed|forbidden/.test(message)) return 'authentication';
  if (/rate.?limit|too many requests|\b429\b/.test(message)) return 'rate_limit';
  if (/network|connect|timeout|offline|\beof\b/.test(message)) return 'network';
  if (/config|not configured|unsupported/.test(message)) return 'configuration';
  if (/not found|does not exist|missing/.test(message)) return 'not_found';
  if (/invalid|validation|malformed|required/.test(message)) return 'validation';
  return 'backend';
}

function opaqueDiagnosticIdentifier(value: string): string | undefined {
  if (value.length === 0 || value.length > 128 || !/^[A-Za-z0-9._:-]+$/.test(value)) {
    return undefined;
  }
  return value;
}

function diagnosticContext(context?: Record<string, unknown>): Record<string, unknown> {
  if (!context) return {};
  const safe: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(context)) {
    if (!DIAGNOSTIC_CONTEXT_KEYS.has(key)) continue;
    if (/Count$/.test(key)) {
      if (typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value <= 1_000_000) {
        safe[key] = value;
      }
      continue;
    }
    if (typeof value === 'string') {
      const identifier = opaqueDiagnosticIdentifier(value);
      if (identifier) safe[key] = identifier;
    }
  }
  return safe;
}

export async function invoke<T>(
  cmd: string,
  args: Record<string, unknown> | undefined,
  options: InvokeOptions
): Promise<T> {
  if (!tauriInvoke) {
    const tauri = await import('@tauri-apps/api/core');
    tauriInvoke = tauri.invoke;
  }
  const correlationId = newCorrelationId();
  const operation = options.operation ?? cmd;
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (error) {
    const message = backendErrorMessage(error);
    const category = diagnosticCategory(error);
    const diagnostic = {
      command: diagnosticCode(cmd, DIAGNOSTIC_COMMAND_CODES),
      operation: diagnosticCode(operation, DIAGNOSTIC_OPERATION_CODES),
      operationId: diagnosticCode(operation, DIAGNOSTIC_OPERATION_CODES),
      correlationId,
      normalizedError: 'backend_command_failed',
      errorCategory: category,
      context: diagnosticContext(options.context),
    };
    // Deliberately bypass this policy for the diagnostic write: routing it
    // through invoke would recurse when the backend is already failing.
    // Recording diagnostics is best-effort and must never turn one backend
    // failure into a second visible failure or an unhandled rejection.
    void tauriInvoke('record_backend_failure', { diagnostic }).catch(() => undefined);
    if (options.notification === 'interactive') {
      toast.error(message, {
        title: 'HouseCat command failed',
        duration: 8000,
        dedupeKey: options.operation ?? correlationId,
      });
    }
    throw new Error(message);
  }
}

/**
 * Check if running in browser mode (for UI components to show appropriate messages)
 */
export const isBrowserMode = (): boolean => !isTauri();

/**
 * Simulate network delay for realistic mock behavior.
 *
 * Every mock branch awaits this first, which makes it the single place where
 * mock data is gated: a release build has no browser-mode story, so serving
 * fabricated projects, segments or TM matches there would be a silent lie.
 */
const delay = (ms: number = 100): Promise<void> => {
  if (!import.meta.env.DEV) {
    return Promise.reject(
      new Error(
        'HouseCat could not reach its backend. Mock data is only available in development builds.'
      )
    );
  }
  return new Promise(resolve => setTimeout(resolve, ms));
};

// =============================================================================
// Project Commands
// =============================================================================

export const projectApi = {
  create: async (
    name: string,
    sourceLang: string,
    targetLang: string,
    path: string
  ): Promise<Project> => {
    if (isTauri()) {
      return invoke('create_project', { name, sourceLang, targetLang, path }, { notification: 'interactive' });
    }
    await delay(200);
    return mockState.createProject(name, sourceLang, targetLang, path);
  },

  get: async (id: string): Promise<Project | null> => {
    if (isTauri()) {
      return invoke('get_project', { id }, { notification: 'interactive' });
    }
    await delay();
    return mockState.getProject(id) || null;
  },

  list: async (): Promise<Project[]> => {
    if (isTauri()) {
      return invoke('list_projects', undefined, { notification: 'silent', operation: 'startup-project-list' });
    }
    await delay();
    return mockState.projects;
  },

  update: async (project: Project): Promise<void> => {
    if (isTauri()) {
      return invoke('update_project', { project }, { notification: 'interactive' });
    }
    await delay();
    const idx = mockState.projects.findIndex(p => p.id === project.id);
    if (idx >= 0) {
      mockState.projects[idx] = project;
    }
  },

  delete: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_project', { id }, { notification: 'interactive' });
    }
    await delay();
    mockState.projects = mockState.projects.filter(p => p.id !== id);
  },

  backup: async (projectId: string, destination: string): Promise<void> => {
    if (isTauri()) {
      return invoke('backup_project', { projectId, destination }, { notification: 'interactive', operation: 'project-backup', context: { projectId } });
    }
    await delay();
    throw new Error('Project backups require the desktop app');
  },

  restore: async (archive: string): Promise<string> => {
    if (isTauri()) {
      return invoke('restore_project', { archive }, { notification: 'interactive', operation: 'project-restore' });
    }
    await delay();
    throw new Error('Project restore requires the desktop app');
  },

  restorePortable: async (archive: string, destination: string): Promise<string> => {
    if (isTauri()) {
      return invoke('restore_project_portable', { archive, destination }, { notification: 'interactive', operation: 'project-restore-portable' });
    }
    await delay();
    throw new Error('Project restore requires the desktop app');
  },

  getStats: async (id: string): Promise<ProjectStats> => {
    if (isTauri()) {
      return invoke(
        'get_project_stats',
        { id },
        { notification: 'silent', operation: 'project-stats-refresh', context: { projectId: id } }
      );
    }
    await delay();
    const project = mockState.getProject(id);
    return project?.stats || mockProjectStats;
  },

  calculateDetailedStats: async (projectId: string): Promise<DetailedProjectStats> => {
    if (isTauri()) {
      return invoke(
        'calculate_project_stats',
        { projectId },
        { notification: 'silent', operation: 'project-detailed-stats-refresh', context: { projectId } }
      );
    }
    await delay(300);
    return mockDetailedStats;
  },

  pretranslate: async (
    projectId: string,
    tmIds: string[],
    settings: PreTranslationSettings
  ): Promise<PreTranslationResult> => {
    if (isTauri()) {
      return invoke(
        'pretranslate_project',
        { projectId, tmIds, settings },
        {
          notification: 'silent',
          operation: 'project-pretranslation',
          context: { projectId, tmCount: tmIds.length },
        }
      );
    }
    await delay(500);
    return {
      total_segments: 50,
      processed_segments: 35,
      exact_matches: 20,
      fuzzy_matches: 15,
      mt_translations: 0,
      skipped_segments: 0,
      errors: [],
    };
  },
};

// =============================================================================
// Segment Commands
// =============================================================================

/**
 * A revision-checked write lost: the committed segment moved on from the
 * revision the caller presented.
 *
 * A distinct type rather than a message because the caller has to treat it
 * differently from a transport failure — the draft is still wanted, and
 * retrying would overwrite whatever landed instead.
 */
export class SegmentRevisionConflict extends Error {
  constructor() {
    super(
      'Translation conflict: the committed segment changed. Your draft is preserved; ' +
      'copy it before discarding and reloading.'
    );
    this.name = 'SegmentRevisionConflict';
  }
}

/**
 * A schema-2 receipt must state presence; a snapshot that omits it is not a
 * V2 snapshot and is refused rather than defaulted from the text. The result
 * is the same partial-segment view V1 acknowledgements give callers, plus the
 * pair.
 */
function acknowledgedSnapshotV2(snapshot: SegmentSnapshotV2): Segment {
  if (typeof snapshot.target_present !== 'boolean' || typeof snapshot.target !== 'string' ||
    (!snapshot.target_present && snapshot.target !== '')) {
    throw new Error('The edit receipt did not state the target presence');
  }
  return snapshot as unknown as Segment;
}

export const segmentApi = {
  /**
   * A revision-checked edit: the caller presents the revision it read, and the
   * backend refuses the write if the segment has moved on. The outcome says
   * which happened rather than throwing, so a conflict is a value the editor
   * can hold a draft against.
   *
   * Browser mode has no operation log to check against, so it has no honest
   * answer here and says so instead of pretending the edit landed.
   */
  applyEdit: async (
    request: EditRequest,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<EditResponse> => {
    if (!Number.isSafeInteger(request.expected_revision)) {
      throw new Error('Edit revision must be a safe integer');
    }
    if (!isTauri()) {
      throw new Error('Revision-checked edits require the desktop application');
    }
    return invoke('apply_segment_edit', { request }, options);
  },

  /**
   * The schema-2 twin of `applyEdit`: the patch's `target` is an explicit
   * `TargetChangeV2` (`'keep'`, `{ set }`, `'unset'`) and the receipt's
   * snapshot carries `target_present`. Same revision and desktop rules.
   */
  applyEditV2: async (
    request: EditRequestV2,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<EditResponseV2> => {
    if (!Number.isSafeInteger(request.expected_revision)) {
      throw new Error('Edit revision must be a safe integer');
    }
    if (!isTauri()) {
      throw new Error('Revision-checked edits require the desktop application');
    }
    return invoke('apply_segment_edit_v2', { request }, options);
  },

  get: async (id: string): Promise<Segment | null> => {
    if (isTauri()) {
      return invoke('get_segment', { id }, { notification: 'interactive' });
    }
    await delay();
    return mockSegments.find(s => s.id === id) || null;
  },

  listByFile: async (fileId: string): Promise<Segment[]> => {
    if (isTauri()) {
      return invoke('list_segments_by_file', { fileId }, { notification: 'interactive' });
    }
    await delay();
    return mockSegments.filter(s => s.file_id === fileId);
  },

  listByProject: async (projectId: string): Promise<Segment[]> => {
    if (isTauri()) {
      return invoke('list_segments_by_project', { projectId }, { notification: 'interactive' });
    }
    await delay();
    return mockState.getSegments(projectId).length > 0
      ? mockState.getSegments(projectId)
      : mockSegments;
  },

  /**
   * Write a segment's target.
   *
   * With `expectedRevision` this goes through the revision-checked path and
   * throws SegmentRevisionConflict if the segment moved — what the editor
   * wants for the draft a translator is holding. Without one it is the plain
   * write, which is what a bulk operation over rows nobody is editing wants:
   * there is no draft to protect and no revision the caller has read.
   *
   * Returns the acknowledged segment for a checked write, so the caller can
   * carry the new revision forward; null when there was nothing to check
   * against.
   *
   * With `presence` as well, the write goes through the schema-2 command and
   * states the target explicitly: `Set(target)` when present, `Unset` when
   * absent. The acknowledged segment then carries `target_present` from the
   * receipt. Calls without `presence` keep the V1 command and bytes; the
   * editor store never makes one (see `updateTargetState`), they remain for
   * callers outside it.
   */
  updateTarget: async (
    id: string,
    target: string,
    status: SegmentStatus,
    options: ApiInvokeOptions = { notification: 'interactive' },
    expectedRevision?: number,
    presence?: TargetPresence
  ): Promise<Segment | null> => {
    if (isTauri() && expectedRevision !== undefined && presence !== undefined) {
      if (!Number.isSafeInteger(expectedRevision)) {
        throw new Error('Edit revision must be a safe integer');
      }
      const response = await invoke<EditResponseV2>('apply_segment_edit_v2', {
        request: {
          operation_id: crypto.randomUUID(),
          segment_id: id,
          expected_revision: expectedRevision,
          patch: { target: presence === 'present' ? { set: target } : 'unset', status: { set: status } },
        },
      }, options);
      if ('conflict' in response.outcome) throw new SegmentRevisionConflict();
      if ('rejected' in response.outcome) throw new Error(response.outcome.rejected.message);
      return acknowledgedSnapshotV2(response.outcome.applied.value.segment);
    }
    if (isTauri() && expectedRevision !== undefined) {
      if (!Number.isSafeInteger(expectedRevision)) {
        throw new Error('Edit revision must be a safe integer');
      }
      const response = await invoke<EditResponse>('apply_segment_edit', {
        request: {
          operation_id: crypto.randomUUID(),
          segment_id: id,
          expected_revision: expectedRevision,
          patch: { target: { set: target }, status: { set: status } },
        },
      }, options);
      if ('conflict' in response.outcome) throw new SegmentRevisionConflict();
      if ('rejected' in response.outcome) throw new Error(response.outcome.rejected.message);
      return response.outcome.applied.value.segment as unknown as Segment;
    }
    if (isTauri()) {
      return invoke('update_segment_target', { id, target, status }, options);
    }
    await delay(50);
    mockState.updateSegment(id, target, status);
    return null;
  },

  /**
   * Write the complete target state the editor holds.
   *
   * Every target is stated explicitly on the schema-2 wire against the
   * revision the caller read: `Set(text)`, `Set("")` when present and empty,
   * `Unset` when absent. The acknowledged segment carries `target_present`
   * from the receipt. Presence itself is state — it is never computed from
   * the text here or anywhere else.
   *
   * Returns the underlying promise directly: the editor's save queue counts
   * on the write starting synchronously and settling in one hop.
   */
  updateTargetState: (
    id: string,
    state: { target: string; present: boolean },
    status: SegmentStatus,
    options: ApiInvokeOptions = { notification: 'interactive' },
    expectedRevision: number
  ): Promise<Segment | null> => {
    return segmentApi.updateTarget(id, state.target, status, options, expectedRevision, state.present ? 'present' : 'absent');
  },

  /**
   * A status change that leaves the target exactly as it is: schema 2 with
   * `target: "keep"`, revision-checked. The row's text and presence are the
   * backend's to keep, so nothing about them travels.
   */
  updateStatus: async (
    id: string,
    status: SegmentStatus,
    options: ApiInvokeOptions = { notification: 'interactive' },
    expectedRevision: number
  ): Promise<Segment | null> => {
    if (isTauri()) {
      const response = await segmentApi.applyEditV2({
        operation_id: crypto.randomUUID(), segment_id: id,
        expected_revision: expectedRevision, patch: { target: 'keep', status: { set: status } },
      }, options);
      if ('conflict' in response.outcome) throw new SegmentRevisionConflict();
      if ('rejected' in response.outcome) throw new Error(response.outcome.rejected.message);
      return acknowledgedSnapshotV2(response.outcome.applied.value.segment);
    }
    await delay(50);
    const current = mockSegments.find(s => s.id === id);
    mockState.updateSegment(id, current?.target ?? '', status);
    return null;
  },

  /**
   * Confirm (mark reviewed) against the revision the caller read. The target
   * is kept, never restated: a confirmation is a status change.
   *
   * This routes to `confirm_segment`, never to `updateStatus`. It used to do
   * the opposite whenever it had an `expectedRevision` — which under Tauri is
   * always — so Ctrl+Enter reached `apply_segment_edit_v2` and the segment was
   * marked reviewed without the project memory ever learning what it said.
   * Confirm-to-TM was reachable from the desktop *command*, the CLI and MCP,
   * and not from the editor: the one place a translator actually confirms.
   *
   * `confirm_segment` is now itself an edit under the hood, so the operation
   * journal keeps its row and the memory gets its unit, in one transaction.
   */
  confirm: async (
    id: string,
    options: ApiInvokeOptions = { notification: 'interactive' },
    expectedRevision?: number
  ): Promise<Segment | void> => {
    if (isTauri()) {
      if (expectedRevision !== undefined && !Number.isSafeInteger(expectedRevision)) {
        throw new Error('Edit revision must be a safe integer');
      }
      const outcome = await invoke<ConfirmOutcome>(
        'confirm_segment',
        { id, expectedRevision: expectedRevision ?? null },
        options
      );
      if ('conflict' in outcome) throw new SegmentRevisionConflict();
      const receipt = outcome.confirmed;
      // The editor's save queue reads the acknowledged revision and nothing
      // else off this; the receipt is what the backend actually settled on.
      return { revision: receipt.revision, status: receipt.status } as unknown as Segment;
    }
    await delay(50);
    mockState.updateSegment(id, '', 'approved');
  },

  lock: async (id: string, locked: boolean): Promise<void> => {
    if (isTauri()) {
      return invoke('lock_segment', { id, locked }, { notification: 'interactive' });
    }
    await delay(50);
    const seg = mockSegments.find(s => s.id === id);
    if (seg) seg.locked = locked;
  },

  getWithContext: async (id: string, options: ApiInvokeOptions): Promise<SegmentWithContext> => {
    if (isTauri()) {
      return invoke('get_segment_with_context', { id }, options);
    }
    await delay();
    const idx = mockSegments.findIndex(s => s.id === id);
    const result: SegmentWithContext = {
      current: mockSegments[idx] || mockSegments[0]!,
    };
    const prev = mockSegments[idx - 1];
    const next = mockSegments[idx + 1];
    if (idx > 0 && prev) result.previous = prev;
    if (idx < mockSegments.length - 1 && next) result.next = next;
    return result;
  },

  addNote: async (
    segmentId: string,
    content: string,
    noteType: NoteType = 'comment'
  ): Promise<SegmentNote> => {
    if (isTauri()) {
      return invoke('add_segment_note', { segmentId, content, noteType }, { notification: 'interactive' });
    }
    await delay();
    return {
      id: Math.random().toString(36).substring(2),
      content,
      author: null,
      note_type: noteType,
      created_at: new Date().toISOString(),
    };
  },

  getNotes: async (segmentId: string): Promise<SegmentNote[]> => {
    if (isTauri()) {
      return invoke('get_segment_notes', { segmentId }, { notification: 'interactive' });
    }
    await delay();
    return [
      {
        id: 'note-1',
        content: 'Check terminology with client',
        author: null,
        note_type: 'comment',
        created_at: new Date().toISOString(),
      },
    ];
  },

  findInProject: async (
    projectId: string,
    settings: FindReplaceSettings
  ): Promise<FindReplaceResult> => {
    if (isTauri()) {
      return invoke('find_in_project', { projectId, settings }, { notification: 'interactive' });
    }
    await delay(200);
    return { matches: [], total_matches: 0, replaced_count: 0, segments_affected: 0 };
  },

  replaceInProject: async (
    projectId: string,
    settings: FindReplaceSettings
  ): Promise<FindReplaceResult> => {
    if (isTauri()) {
      return invoke('replace_in_project', { projectId, settings }, { notification: 'interactive' });
    }
    await delay(300);
    return { matches: [], total_matches: 0, replaced_count: 0, segments_affected: 0 };
  },
};

// =============================================================================
// Translation Memory Commands
// =============================================================================

export const tmApi = {
  create: async (
    name: string,
    sourceLang: string,
    targetLang: string,
    tmType: 'master' | 'project'
  ): Promise<TranslationMemory> => {
    if (isTauri()) {
      return invoke('create_tm', { name, sourceLang, targetLang, tmType }, { notification: 'interactive' });
    }
    await delay(200);
    const tm: TranslationMemory = {
      id: Math.random().toString(36).substring(2),
      name,
      source_lang: sourceLang,
      target_lang: targetLang,
      tm_type: tmType,
      entry_count: 0,
      created_at: new Date().toISOString(),
      modified_at: new Date().toISOString(),
    };
    mockTMs.push(tm);
    return tm;
  },

  get: async (id: string): Promise<TranslationMemory | null> => {
    if (isTauri()) {
      return invoke('get_tm', { id }, { notification: 'interactive' });
    }
    await delay();
    return mockTMs.find(tm => tm.id === id) || null;
  },

  list: async (): Promise<TranslationMemory[]> => {
    if (isTauri()) {
      return invoke('list_tms', undefined, { notification: 'interactive' });
    }
    await delay();
    return mockTMs;
  },

  delete: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_tm', { id }, { notification: 'interactive' });
    }
    await delay();
    const idx = mockTMs.findIndex(tm => tm.id === id);
    if (idx >= 0) mockTMs.splice(idx, 1);
  },

  findMatches: async (
    sourceText: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[],
    projectId: string,
    precedingSource: string | undefined,
    followingSource: string | undefined,
    fuzzyThreshold: number | undefined,
    options: ApiInvokeOptions,
    /**
     * The segment being looked up. The backend resolves its voice scope from
     * it when the project has voice matching enabled, which is the only way
     * a voice-aware match can reach the editor. Omitted, or with voice off,
     * the lookup behaves exactly as it did before.
     */
    segmentId?: string
  ): Promise<TmMatch[]> => {
    if (isTauri()) {
      return invoke('find_tm_matches', {
        request: { sourceText, sourceLang, targetLang, tmIds, projectId,
          precedingSource, followingSource, fuzzyThreshold, segmentId },
      }, options);
    }
    await delay(150);
    // Return mock matches that roughly match the source
    return mockTmMatches.filter(m =>
      sourceText.toLowerCase().includes('welcome') ||
      m.tu.source.toLowerCase().includes(sourceText.toLowerCase().substring(0, 5))
    );
  },

  addTu: async (
    tmId: string,
    source: string,
    target: string,
    sourceLang: string,
    targetLang: string,
    contextPrev?: string,
    contextNext?: string,
    sourceFile?: string
  ): Promise<TranslationUnit> => {
    if (isTauri()) {
      return invoke('add_tu_to_tm', {
        request: { tmId, source, target, sourceLang, targetLang,
          contextPrev, contextNext, sourceFile },
      }, { notification: 'interactive' });
    }
    await delay();
    const tu: TranslationUnit = {
      id: Math.random().toString(36).substring(2),
      tm_id: tmId,
      source,
      target,
      source_lang: sourceLang,
      target_lang: targetLang,
      source_normalized: source.toLowerCase(),
      source_hash: Math.random().toString(36).substring(2, 10),
      metadata: { properties: {}, ...(sourceFile ? { filename: sourceFile } : {}) },
      created_at: new Date().toISOString(),
      modified_at: new Date().toISOString(),
      use_count: 0,
    };
    if (contextPrev) tu.context_prev = contextPrev;
    if (contextNext) tu.context_next = contextNext;
    return tu;
  },

  concordanceSearch: async (
    query: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[],
    limit?: number
  ): Promise<TranslationUnit[]> => {
    if (isTauri()) {
      return invoke('concordance_search', {
        query,
        sourceLang,
        targetLang,
        tmIds,
        limit,
      }, { notification: 'interactive' });
    }
    await delay(200);
    return [];
  },

  importTmx: async (tmId: string, filePath: string): Promise<number> => {
    if (isTauri()) {
      return invoke('import_tmx', { tmId, filePath }, { notification: 'interactive' });
    }
    await delay(1000);
    return 150; // Mock: imported 150 entries
  },

  /** Import any supported bilingual file (spreadsheet, XLIFF, PO, ...) into a TM */
  importBilingual: async (tmId: string, filePath: string): Promise<number> => {
    if (isTauri()) {
      return invoke('import_bilingual_to_tm', { tmId, filePath }, { notification: 'interactive' });
    }
    await delay(1000);
    return 150; // Mock: imported 150 entries
  },

  exportTmx: async (tmId: string, outputPath: string): Promise<void> => {
    if (isTauri()) {
      return invoke('export_tmx', { tmId, outputPath }, { notification: 'interactive' });
    }
    await delay(500);
  },
};

// =============================================================================
// Glossary Commands
// =============================================================================

/**
 * The native glossary model intentionally keeps the richer Rust field names
 * instead of accepting the UI's compact shape. Keep this one adapter at the
 * IPC boundary so every native read, write, match refresh, and import shares
 * the same lossless field mapping.
 */
type NativeGlossaryEntry = {
  id: string;
  glossary_id: string;
  source_term: string;
  target_term: string;
  pos: string | null;
  status: GlossaryEntry['status'];
  source_definition: string | null;
  target_definition: string | null;
  source_example: string | null;
  target_example: string | null;
  forbidden_terms: string[];
  source_synonyms: string[];
  target_synonyms: string[];
  subject: string | null;
  notes: string | null;
  case_sensitive: boolean;
  exact_match: boolean;
  created_at: string;
  modified_at: string;
};

function fromNativeGlossaryEntry(entry: NativeGlossaryEntry): GlossaryEntry {
  return {
    id: entry.id,
    glossary_id: entry.glossary_id,
    source_term: entry.source_term,
    target_term: entry.target_term,
    ...(entry.pos === null || entry.pos === undefined ? {} : { pos: entry.pos }),
    ...(entry.source_definition === null || entry.source_definition === undefined
      ? {}
      : { definition: entry.source_definition }),
    ...(entry.target_definition === null || entry.target_definition === undefined
      ? {}
      : { target_definition: entry.target_definition }),
    ...(entry.source_example === null || entry.source_example === undefined
      ? {}
      : { source_example: entry.source_example }),
    ...(entry.target_example === null || entry.target_example === undefined
      ? {}
      : { target_example: entry.target_example }),
    forbidden_terms: [...(entry.forbidden_terms ?? [])],
    source_synonyms: [...(entry.source_synonyms ?? [])],
    target_synonyms: [...(entry.target_synonyms ?? [])],
    ...(entry.subject === null || entry.subject === undefined ? {} : { domain: entry.subject }),
    ...(entry.notes === null || entry.notes === undefined ? {} : { notes: entry.notes }),
    case_sensitive: entry.case_sensitive,
    match_type: entry.exact_match ? 'exact' : 'contains',
    status: entry.status,
    created_at: entry.created_at,
    modified_at: entry.modified_at,
  };
}

type NativeTermHit = {
  entry_id: string;
  form: GlossarySourceForm | GlossaryTargetForm;
  matched_text: string;
  span: { start: number; end: number };
};

type NativeSegmentTerminology = {
  snapshot_id: string;
  comparison_profile_id: string;
  source_locale: string;
  target_locale: string;
  source_hits: NativeTermHit[];
  target_hits: NativeTermHit[];
  entries: NativeGlossaryEntry[];
};

/**
 * Convert one recognition result at the IPC boundary: native byte spans become
 * UTF-16 offsets exactly once, and a hit whose span is not on a scalar
 * boundary is dropped rather than rendered in the wrong place.
 */
function fromNativeSegmentTerminology(
  native: NativeSegmentTerminology,
  source: string,
  target: string | undefined
): SegmentTerminology {
  const entries = (native.entries ?? []).map(fromNativeGlossaryEntry);
  const byId = new Map(entries.map(entry => [entry.id, entry]));
  const convert = (hits: NativeTermHit[], text: string): GlossaryTermHit[] => {
    const index = byteToUtf16Index(text);
    return hits.flatMap(hit => {
      const entry = byId.get(hit.entry_id);
      const span = utf16Span(hit.span, index);
      if (!entry || !span) return [];
      return [{
        entry,
        form: hit.form,
        matchedText: hit.matched_text,
        start: span.start,
        end: span.end,
      }];
    });
  };
  return {
    snapshotId: native.snapshot_id,
    comparisonProfileId: native.comparison_profile_id,
    entries,
    sourceHits: convert(native.source_hits ?? [], source),
    targetHits: target === undefined ? [] : convert(native.target_hits ?? [], target),
  };
}

function toNativeGlossaryEntry(entry: GlossaryEntry): NativeGlossaryEntry {
  return {
    id: entry.id,
    glossary_id: entry.glossary_id,
    source_term: entry.source_term,
    target_term: entry.target_term,
    pos: entry.pos ?? null,
    status: entry.status,
    source_definition: entry.definition ?? null,
    target_definition: entry.target_definition ?? null,
    source_example: entry.source_example ?? null,
    target_example: entry.target_example ?? null,
    forbidden_terms: [...(entry.forbidden_terms ?? [])],
    source_synonyms: [...(entry.source_synonyms ?? [])],
    target_synonyms: [...(entry.target_synonyms ?? [])],
    subject: entry.domain ?? null,
    notes: entry.notes ?? null,
    case_sensitive: entry.case_sensitive,
    exact_match: entry.match_type === 'exact',
    created_at: entry.created_at,
    modified_at: entry.modified_at,
  };
}

/**
 * Native import is currently implemented using the available CRUD commands,
 * so a later command can fail after earlier rows are already durable. The
 * committed prefix is carried with the error so callers can update their
 * local revision and revoke any result that depended on the old glossary.
 */
export class GlossaryImportError extends Error {
  readonly committedEntries: GlossaryEntry[];

  constructor(message: string, committedEntries: GlossaryEntry[]) {
    super(message);
    this.name = 'GlossaryImportError';
    this.committedEntries = committedEntries;
  }
}

export const glossaryApi = {
  create: async (
    name: string,
    sourceLang: string,
    targetLang: string
  ): Promise<Glossary> => {
    if (isTauri()) {
      return invoke('create_glossary', { name, sourceLang, targetLang }, { notification: 'interactive' });
    }
    await delay(200);
    const glossary: Glossary = {
      id: Math.random().toString(36).substring(2),
      name,
      source_lang: sourceLang,
      target_lang: targetLang,
      entry_count: 0,
      created_at: new Date().toISOString(),
      modified_at: new Date().toISOString(),
    };
    mockGlossaries.push(glossary);
    return glossary;
  },

  get: async (id: string): Promise<Glossary | null> => {
    if (isTauri()) {
      return invoke('get_glossary', { id }, { notification: 'interactive' });
    }
    await delay();
    return mockGlossaries.find(g => g.id === id) || null;
  },

  list: async (): Promise<Glossary[]> => {
    if (isTauri()) {
      return invoke('list_glossaries', undefined, { notification: 'interactive' });
    }
    await delay();
    return mockGlossaries;
  },

  delete: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_glossary', { id }, { notification: 'interactive' });
    }
    await delay();
    const idx = mockGlossaries.findIndex(g => g.id === id);
    if (idx >= 0) mockGlossaries.splice(idx, 1);
  },

  addEntry: async (
    glossaryId: string,
    sourceTerm: string,
    targetTerm: string
  ): Promise<GlossaryEntry> => {
    if (isTauri()) {
      const nativeEntry = await invoke<NativeGlossaryEntry>(
        'add_glossary_entry',
        { glossaryId, sourceTerm, targetTerm },
        { notification: 'interactive' }
      );
      return fromNativeGlossaryEntry(nativeEntry);
    }
    await delay();
    const entry: GlossaryEntry = {
      id: Math.random().toString(36).substring(2),
      glossary_id: glossaryId,
      source_term: sourceTerm,
      target_term: targetTerm,
      case_sensitive: false,
      match_type: 'exact',
      status: 'approved',
      created_at: new Date().toISOString(),
      modified_at: new Date().toISOString(),
    };
    mockGlossaryEntries.push(entry);
    return entry;
  },

  listEntries: async (glossaryId: string): Promise<GlossaryEntry[]> => {
    if (isTauri()) {
      const nativeEntries = await invoke<NativeGlossaryEntry[]>(
        'list_glossary_entries',
        { glossaryId },
        { notification: 'interactive' }
      );
      return nativeEntries.map(fromNativeGlossaryEntry);
    }
    await delay();
    return mockGlossaryEntries.filter(e => e.glossary_id === glossaryId);
  },

  updateEntry: async (entry: GlossaryEntry): Promise<void> => {
    if (isTauri()) {
      return invoke(
        'update_glossary_entry',
        { entry: toNativeGlossaryEntry(entry) },
        { notification: 'interactive' }
      );
    }
    await delay();
    const idx = mockGlossaryEntries.findIndex(e => e.id === entry.id);
    if (idx >= 0) mockGlossaryEntries[idx] = entry;
  },

  deleteEntry: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_glossary_entry', { id }, { notification: 'interactive' });
    }
    await delay();
    const idx = mockGlossaryEntries.findIndex(e => e.id === id);
    if (idx >= 0) mockGlossaryEntries.splice(idx, 1);
  },

  /**
   * Import entries through the same CRUD contract used by the native backend.
   * The current backend exposes entry CRUD rather than a bulk command, so the
   * native path persists each entry and then applies the complete requested
   * entry. The add command only accepts the source/target pair, so the update
   * is required even when the only non-default fields are status, matching,
   * or case sensitivity.
   */
  importEntries: async (entries: GlossaryEntry[]): Promise<GlossaryEntry[]> => {
    if (isTauri()) {
      const imported: GlossaryEntry[] = [];
      try {
        for (const entry of entries) {
          const added = await glossaryApi.addEntry(
            entry.glossary_id,
            entry.source_term,
            entry.target_term
          );
          const persisted: GlossaryEntry = {
            ...entry,
            id: added.id,
            glossary_id: added.glossary_id,
          };
          // The add command has already committed the base term. If the
          // complete semantic update fails, expose that returned native row
          // as durable rather than claiming the requested values were saved.
          imported.push(added);
          await glossaryApi.updateEntry(persisted);
          imported[imported.length - 1] = { ...added, ...persisted };
        }
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        throw new GlossaryImportError(message, imported);
      }
      return imported;
    }
    await delay();
    for (const entry of entries) {
      const idx = mockGlossaryEntries.findIndex(e => e.id === entry.id);
      if (idx >= 0) {
        mockGlossaryEntries[idx] = entry;
      } else {
        mockGlossaryEntries.push(entry);
      }
    }
    return entries;
  },

  /**
   * Recognize the project's approved terminology in a segment's text.
   *
   * There is exactly one matcher, and it is in Rust: this returns the native
   * recognizer's hits with their spans converted to UTF-16 once, here. No
   * component may re-scan the text.
   */
  recognizeTerms: async (
    projectId: string,
    text: string,
    target?: string
  ): Promise<SegmentTerminology> => {
    if (isTauri()) {
      const native = await invoke<NativeSegmentTerminology>(
        'find_matching_terms',
        { projectId, text, ...(target === undefined ? {} : { target }) },
        {
          notification: 'silent',
          operation: 'glossary-match-refresh',
          context: { projectId },
        }
      );
      return fromNativeSegmentTerminology(native, text, target);
    }
    await delay();
    // The browser mock has no recognizer. Returning nothing is the honest
    // answer: a JavaScript stand-in was the third implementation this slice
    // deleted, and a demo that highlights different terms from the product is
    // worse than one that highlights none.
    return {
      snapshotId: 'mock',
      comparisonProfileId: 'mock',
      entries: [],
      sourceHits: [],
      targetHits: [],
    };
  },

  /** Import a local TBX file into a glossary. Returns the entries inserted. */
  importTbx: async (glossaryId: string, filePath: string): Promise<number> => {
    if (isTauri()) {
      return invoke('import_glossary', { glossaryId, filePath }, { notification: 'interactive' });
    }
    await delay(1000);
    return 0; // Mock: no file access in the browser
  },

  /** Export a glossary to a local TBX file. */
  exportTbx: async (glossaryId: string, outputPath: string): Promise<void> => {
    if (isTauri()) {
      return invoke('export_glossary', { glossaryId, outputPath }, { notification: 'interactive' });
    }
    await delay(500);
  },
  /** The activated entries only, for panels that show terms without spans. */
  findMatchingTerms: async (
    projectId: string,
    text: string
  ): Promise<GlossaryEntry[]> =>
    (await glossaryApi.recognizeTerms(projectId, text)).entries,
};

// =============================================================================
// Git Commands
// =============================================================================

export const gitApi = {
  init: async (path: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_init', { path }, { notification: 'interactive' });
    }
    await delay(200);
  },

  isRepo: async (path: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('git_is_repo', { path }, { notification: 'interactive' });
    }
    await delay();
    return true;
  },

  createCheckpoint: async (
    path: string,
    message: string,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<string> => {
    if (isTauri()) {
      return invoke('git_create_checkpoint', { path, message }, options);
    }
    await delay(300);
    return Math.random().toString(36).substring(2, 10);
  },

  getHistory: async (path: string, maxCount?: number): Promise<CommitInfo[]> => {
    if (isTauri()) {
      return invoke('git_get_history', { path, maxCount }, { notification: 'interactive' });
    }
    await delay();
    return mockCommits.slice(0, maxCount || 10);
  },

  getCommitGraph: async (path: string, maxCount?: number): Promise<CommitGraph> => {
    if (isTauri()) {
      return invoke('git_get_commit_graph', { path, maxCount }, { notification: 'interactive' });
    }
    await delay();
    return mockCommitGraph;
  },

  listBranches: async (path: string): Promise<BranchInfo[]> => {
    if (isTauri()) {
      return invoke('git_list_branches', { path }, { notification: 'interactive' });
    }
    await delay();
    return mockBranches;
  },

  currentBranch: async (path: string): Promise<string> => {
    if (isTauri()) {
      return invoke('git_current_branch', { path }, { notification: 'interactive' });
    }
    await delay();
    return 'main';
  },

  createBranch: async (path: string, name: string, message: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_create_branch', { path, name, message }, { notification: 'interactive' });
    }
    await delay(200);
    mockBranches.push({
      name,
      is_current: false,
      commit_id: 'new123',
      commit_message: message,
      ahead: 0,
      behind: 0,
    });
  },

  switchBranch: async (path: string, name: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_switch_branch', { path, name }, { notification: 'interactive' });
    }
    await delay(200);
    mockBranches.forEach(b => b.is_current = b.name === name);
  },

  mergeBranch: async (path: string, branchName: string): Promise<MergeResult> => {
    if (isTauri()) {
      return invoke('git_merge_branch', { path, branchName }, { notification: 'interactive' });
    }
    await delay(300);
    return 'merged';
  },

  deleteBranch: async (path: string, name: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_delete_branch', { path, name }, { notification: 'interactive' });
    }
    await delay(200);
    const idx = mockBranches.findIndex(b => b.name === name);
    if (idx >= 0) mockBranches.splice(idx, 1);
  },

  renameBranch: async (path: string, oldName: string, newName: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_rename_branch', { path, oldName, newName }, { notification: 'interactive' });
    }
    await delay(200);
    const branch = mockBranches.find(b => b.name === oldName);
    if (branch) branch.name = newName;
  },

  /**
   * Repo-relative paths with unresolved merge conflicts. Empty when no merge
   * is in progress.
   */
  mergeConflicts: async (path: string): Promise<string[]> => {
    if (isTauri()) {
      return invoke('git_merge_conflicts', { path }, { notification: 'silent' });
    }
    await delay();
    return [];
  },

  abortMerge: async (path: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_abort_merge', { path }, { notification: 'interactive' });
    }
    await delay(200);
  },

  /**
   * Segment-level diff of a single file between two revisions. When `toRef`
   * is omitted the diff is `fromRef` (default HEAD) against the working tree.
   */
  getFileDiff: async (
    path: string,
    filePath: string,
    fromRef?: string,
    toRef?: string
  ): Promise<SegmentFileDiff> => {
    if (isTauri()) {
      return invoke(
        'git_get_file_diff',
        { path, filePath, fromRef: fromRef ?? null, toRef: toRef ?? null },
        { notification: 'interactive' }
      );
    }
    await delay(200);
    return { path: filePath, filename: filePath.split(/[\\/]/).pop() ?? filePath, segments: [], total_changes: 0, raw_diff: null };
  },

  rollbackTo: async (path: string, commitId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_rollback_to', { path, commitId }, { notification: 'interactive' });
    }
    await delay(300);
  },

  compare: async (path: string, fromRef: string, toRef: string): Promise<VersionDiff> => {
    if (isTauri()) {
      return invoke('git_compare', { path, fromRef, toRef }, { notification: 'interactive' });
    }
    await delay(200);
    return {
      ...mockVersionDiff,
      from_ref: fromRef,
      to_ref: toRef,
    };
  },

  hasChanges: async (path: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('git_has_changes', { path }, { notification: 'interactive' });
    }
    await delay();
    return true;
  },

  analyzeExtensions: async (
    path: string,
    options: ApiInvokeOptions
  ): Promise<ExtensionAnalysis[]> => {
    if (isTauri()) {
      return invoke('git_analyze_extensions', { path }, options);
    }
    await delay(200);
    // Mock data for browser mode
    return [
      {
        extension: 'docx',
        file_count: 3,
        total_size: 1500000,
        avg_size: 500000,
        recommend_lfs: true,
        reason: 'Binary file format',
      },
      {
        extension: 'png',
        file_count: 5,
        total_size: 2000000,
        avg_size: 400000,
        recommend_lfs: true,
        reason: 'Binary file format',
      },
    ];
  },

  trackExtensionLfs: async (path: string, extension: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_track_extension_lfs', { path, extension }, { notification: 'interactive' });
    }
    await delay();
  },

  trackExtensionText: async (path: string, extension: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_track_extension_text', { path, extension }, { notification: 'interactive' });
    }
    await delay();
  },

  isLfsAvailable: async (options: ApiInvokeOptions): Promise<boolean> => {
    if (isTauri()) {
      return invoke('git_is_lfs_available', undefined, options);
    }
    await delay();
    return true;
  },

  getUntrackedFiles: async (
    path: string,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<UntrackedFile[]> => {
    if (isTauri()) {
      return invoke('git_get_untracked_files', { path }, options);
    }
    await delay();
    return [];
  },

  // =========================================================================
  // Translation Commit Flow
  // =========================================================================

  /**
   * Get all uncommitted translation changes for a project
   * Compares DB state vs file state
   */
  getUncommittedChanges: async (projectId: string): Promise<ChangeSummary> => {
    if (isTauri()) {
      return invoke('git_get_uncommitted_changes', { projectId }, { notification: 'interactive' });
    }
    await delay(200);
    // Mock data
    return {
      changes: [
        {
          segment_id: 'mock-seg-1',
          file_id: 'mock-file-1',
          filename: 'messages.xliff',
          segment_index: 1,
          original_id: 'welcome_msg',
          source: 'Welcome to our application',
          old_target: '',
          new_target: 'Bienvenue dans notre application',
          staged: false,
        },
        {
          segment_id: 'mock-seg-2',
          file_id: 'mock-file-1',
          filename: 'messages.xliff',
          segment_index: 2,
          original_id: 'goodbye_msg',
          source: 'Goodbye!',
          old_target: 'Au revoir',
          new_target: 'Au revoir et à bientôt!',
          staged: true,
        },
      ],
      files_changed: 1,
      segments_changed: 2,
    };
  },

  /**
   * Stage segments for commit
   */
  stageSegments: async (segmentIds: string[]): Promise<number> => {
    if (isTauri()) {
      return invoke('git_stage_segments', { segmentIds }, { notification: 'interactive' });
    }
    await delay();
    return segmentIds.length;
  },

  /**
   * Unstage segments
   */
  unstageSegments: async (segmentIds: string[]): Promise<number> => {
    if (isTauri()) {
      return invoke('git_unstage_segments', { segmentIds }, { notification: 'interactive' });
    }
    await delay();
    return segmentIds.length;
  },

  /**
   * Get staged segments for a project
   */
  getStagedSegments: async (projectId: string): Promise<SegmentChange[]> => {
    if (isTauri()) {
      return invoke('git_get_staged_segments', { projectId }, { notification: 'interactive' });
    }
    await delay();
    return [];
  },

  /**
   * Commit staged translation changes
   * Exports staged segments to their files and creates a git commit
   */
  commitTranslationChanges: async (
    projectId: string,
    message: string
  ): Promise<string> => {
    if (isTauri()) {
      return invoke('git_commit_translation_changes', { projectId, message }, { notification: 'interactive' });
    }
    await delay(500);
    return 'mock-commit-' + Math.random().toString(36).substring(2, 10);
  },
};

// =============================================================================
// File Commands
// =============================================================================

export const fileApi = {
  import: async (projectId: string, filePath: string): Promise<ImportResult> => {
    if (isTauri()) {
      return invoke(
        'import_file',
        { projectId, filePath },
        { notification: 'silent', operation: 'file-import', context: { projectId } }
      );
    }
    await delay(500);
    const filename = filePath.split(/[/\\]/).pop() || 'imported.xml';
    return {
      file_id: Math.random().toString(36).substring(2),
      filename,
      segment_count: 25,
    };
  },

  /** Restore every segment reimports set aside from a file; resolves to how many came back. */
  restoreRemoved: async (fileId: string): Promise<number> => {
    if (isTauri()) {
      return invoke(
        'restore_removed_segments',
        { fileId },
        { notification: 'silent', operation: 'file-restore-removed', context: { fileId } }
      );
    }
    await delay(200);
    return 0;
  },

  reimport: async (fileId: string): Promise<ImportResult> => {
    if (isTauri()) {
      return invoke(
        'reimport_file',
        { fileId },
        { notification: 'silent', operation: 'file-reimport', context: { fileId } }
      );
    }
    await delay(500);
    return {
      file_id: fileId,
      filename: 'reimported.xml',
      segment_count: 25,
    };
  },

  export: async (
    fileId: string,
    outputPath: string,
    format: string,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('export_file', { fileId, outputPath, format }, options);
    }
    await delay(500);
  },

  importTmx: async (tmId: string, filePath: string): Promise<number> => {
    if (isTauri()) {
      return invoke('import_tmx', { tmId, filePath }, { notification: 'interactive' });
    }
    await delay(1000);
    return 150;
  },

  exportTmx: async (tmId: string, outputPath: string): Promise<void> => {
    if (isTauri()) {
      return invoke('export_tmx', { tmId, outputPath }, { notification: 'interactive' });
    }
    await delay(500);
  },

  list: async (projectId: string): Promise<ProjectFile[]> => {
    if (isTauri()) {
      return invoke(
        'list_project_files',
        { projectId },
        { notification: 'silent', operation: 'project-files-refresh', context: { projectId } }
      );
    }
    await delay();
    return mockFiles.filter(f => f.project_id === projectId);
  },
};

// =============================================================================
// MT Commands
// =============================================================================

export interface OpenAiTranslationInvokePayload extends Record<string, unknown> {
  apiKey: string;
  text: string;
  sourceLang: string;
  targetLang: string;
  model?: string;
  glossaryHints?: GlossaryHint[];
  characterContext?: string;
}

/** Keep the IPC spelling explicit: Rust's command boundary deserializes
 * camelCase, while provider structs use snake_case internally. */
export const buildOpenAiTranslationInvokePayload = (
  apiKey: string,
  text: string,
  sourceLang: string,
  targetLang: string,
  model?: string,
  glossaryHints?: GlossaryHint[],
  characterContext?: string,
): OpenAiTranslationInvokePayload => ({
  apiKey,
  text,
  sourceLang,
  targetLang,
  ...(model === undefined ? {} : { model }),
  ...(glossaryHints === undefined ? {} : { glossaryHints }),
  ...(characterContext === undefined ? {} : { characterContext }),
});

export const mtApi = {
  translateWithDeepL: async (
    apiKey: string,
    text: string,
    sourceLang: string,
    targetLang: string,
    formality?: string,
    characterContext?: string
  ): Promise<TranslationResponse> => {
    if (isTauri()) {
      return invoke('translate_with_deepl', {
        apiKey,
        text,
        sourceLang,
        targetLang,
        formality,
        characterContext,
      }, { notification: 'interactive' });
    }
    await delay(500);
    return {
      translated_text: `[DeepL Mock] ${text}`,
      detected_source_lang: sourceLang,
      provider: 'deepl',
    };
  },

  translateWithOpenAI: async (
    apiKey: string,
    text: string,
    sourceLang: string,
    targetLang: string,
    model?: string,
    glossaryHints?: GlossaryHint[],
    characterContext?: string
  ): Promise<TranslationResponse> => {
    if (isTauri()) {
      return invoke(
        'translate_with_openai',
        buildOpenAiTranslationInvokePayload(
          apiKey, text, sourceLang, targetLang, model, glossaryHints, characterContext
        ),
        { notification: 'interactive' }
      );
    }
    await delay(700);
    return {
      translated_text: `[OpenAI Mock] ${text}`,
      detected_source_lang: sourceLang,
      provider: 'openai',
    };
  },

  translateWithOllama: async (
    text: string,
    sourceLang: string,
    targetLang: string,
    endpoint?: string,
    model?: string,
    glossaryHints?: GlossaryHint[],
    characterContext?: string
  ): Promise<TranslationResponse> => {
    if (isTauri()) {
      return invoke('translate_with_ollama', {
        text,
        sourceLang,
        targetLang,
        endpoint,
        model,
        glossaryHints,
        characterContext,
      }, { notification: 'interactive' });
    }
    await delay(400);
    return {
      translated_text: `[Ollama Mock] ${text}`,
      detected_source_lang: sourceLang,
      provider: 'ollama',
    };
  },

  testDeepLConnection: async (apiKey: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('test_deepl_connection', { apiKey }, { notification: 'interactive' });
    }
    await delay(300);
    return apiKey.length > 0;
  },

  testOpenAIConnection: async (apiKey: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('test_openai_connection', { apiKey }, { notification: 'interactive' });
    }
    await delay(300);
    return apiKey.length > 0;
  },

  testOllamaConnection: async (endpoint?: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('test_ollama_connection', { endpoint }, { notification: 'interactive' });
    }
    await delay(300);
    return true;
  },

  detectOllama: async (options: ApiInvokeOptions): Promise<OllamaDetectionResult> => {
    if (isTauri()) {
      return invoke('detect_ollama_server', undefined, options);
    }
    // Mock: simulate Ollama running locally
    await delay(200);
    return {
      running: true,
      endpoint: 'http://localhost:11434',
      models: [
        { name: 'llama3.1:latest', model: 'llama3.1:latest', modified_at: '', size: 0, digest: '' },
        { name: 'mistral:latest', model: 'mistral:latest', modified_at: '', size: 0, digest: '' },
      ],
      version: '0.1.0',
    };
  },

  listOllamaModels: async (endpoint: string): Promise<OllamaModel[]> => {
    if (isTauri()) {
      return invoke('list_ollama_server_models', { endpoint }, { notification: 'interactive' });
    }
    await delay(200);
    return [
      { name: 'llama3.1:latest', model: 'llama3.1:latest', modified_at: '', size: 0, digest: '' },
    ];
  },

  generateCommitMessage: async (
    changesSummary: string,
    endpoint?: string,
    model?: string
  ): Promise<string> => {
    if (isTauri()) {
      return invoke('generate_commit_message', {
        changesSummary,
        endpoint,
        model,
      }, { notification: 'interactive' });
    }
    await delay(500);
    return 'Translate segments in project files';
  },
};

// Ollama detection types
export interface OllamaModel {
  name: string;
  model: string;
  modified_at: string;
  size: number;
  digest: string;
  details?: {
    format?: string;
    family?: string;
    parameter_size?: string;
    quantization_level?: string;
  };
}

export interface OllamaDetectionResult {
  running: boolean;
  endpoint: string;
  models: OllamaModel[];
  version?: string;
}

// =============================================================================
// QA Commands
// =============================================================================

export const qaApi = {
  runCheck: async (
    segmentId: string,
    profile: QaProfile | undefined,
    options: ApiInvokeOptions
  ): Promise<QaResult> => {
    if (isTauri()) {
      return invoke('run_qa_check', { segmentId, profile }, options);
    }
    await delay(100);
    return { ...mockQaResult, segment_id: segmentId };
  },

  runBatch: async (
    projectId: string,
    profile?: QaProfile
  ): Promise<BatchQaResult> => {
    if (isTauri()) {
      return invoke('run_batch_qa', { projectId, profile }, { notification: 'interactive' });
    }
    await delay(500);
    return mockBatchQaResult;
  },

  getDefaultProfile: async (): Promise<QaProfile> => {
    if (isTauri()) {
      return invoke('get_default_qa_profile', undefined, { notification: 'interactive' });
    }
    await delay();
    return mockQaProfile;
  },
};

// =============================================================================
// Settings Commands
// =============================================================================

export const settingsApi = {
  get: async (): Promise<AppSettings> => {
    if (isTauri()) {
      return invoke('get_settings', undefined, { notification: 'silent', operation: 'startup-settings-read' });
    }
    await delay();
    return mockSettings;
  },

  save: async (settings: AppSettings): Promise<void> => {
    if (isTauri()) {
      return invoke('save_settings', { settings }, { notification: 'interactive' });
    }
    await delay();
    Object.assign(mockSettings, settings);
  },

  getDataDirectory: async (): Promise<string> => {
    if (isTauri()) {
      return invoke('get_data_directory', undefined, { notification: 'interactive' });
    }
    await delay();
    return 'C:\\Users\\Demo\\AppData\\Local\\HouseCat';
  },
};

// =============================================================================
// File Watcher Commands
// =============================================================================

export const watcherApi = {
  startWatching: async (projectId: string, projectPath: string): Promise<void> => {
    if (isTauri()) {
      return invoke('start_watching_project', { projectId, projectPath }, { notification: 'interactive' });
    }
    // Browser mode: no-op
  },

  stopWatching: async (projectId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('stop_watching_project', { projectId }, { notification: 'interactive' });
    }
  },

  isWatching: async (projectId: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('is_watching_project', { projectId }, { notification: 'interactive' });
    }
    return false;
  },
};

// =============================================================================
// Character Card Commands
// =============================================================================

/**
 * Card edits are inert by design: `save` reports how many translated lines
 * predate the new revision, and only `requestRework` — an explicit user
 * action — queues any of them.
 */
export const characterApi = {
  list: async (projectId: string): Promise<CharacterCard[]> => {
    if (isTauri()) {
      return invoke('list_character_cards', { projectId }, { notification: 'interactive' });
    }
    await delay();
    return mockCharacterCards.filter(c => c.project_id === projectId);
  },

  get: async (cardId: string): Promise<CharacterCard | null> => {
    if (isTauri()) {
      return invoke('get_character_card', { cardId }, { notification: 'interactive' });
    }
    await delay();
    return mockCharacterCards.find(c => c.id === cardId) ?? null;
  },

  create: async (projectId: string, name: string): Promise<CharacterCard> => {
    if (isTauri()) {
      return invoke('create_character_card', { projectId, name }, { notification: 'interactive' });
    }
    await delay();
    const card: CharacterCard = {
      id: Math.random().toString(36).substring(2),
      project_id: projectId,
      data: emptyCardData(name),
      avatar_path: null,
      revision: 1,
      created_at: new Date().toISOString(),
      modified_at: new Date().toISOString(),
    };
    mockCharacterCards.push(card);
    return card;
  },

  save: async (
    cardId: string,
    data: CharacterCardData,
    avatarPath?: string | null,
    note?: string,
    projectId?: string
  ): Promise<SaveCardResult> => {
    if (isTauri()) {
      if (!projectId) throw new Error('An active project is required to save a character card');
      return invoke('save_character_card', {
        projectId,
        cardId,
        data,
        avatarPath: avatarPath ?? null,
        note: note ?? null,
      }, { notification: 'interactive' });
    }
    await delay();
    const card = mockCharacterCards.find(c => c.id === cardId);
    if (!card) throw new Error('Card not found');
    card.data = data;
    card.avatar_path = avatarPath ?? null;
    card.revision += 1;
    card.modified_at = new Date().toISOString();
    return { card, stale_segment_count: 3 };
  },

  unlink: async (projectId: string, cardId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('unlink_character_card', { projectId, cardId }, { notification: 'interactive' });
    }
    await delay();
    const card = mockCharacterCards.find(c => c.id === cardId);
    if (card?.project_id === projectId) {
      throw new Error('The owning project cannot unlink its character card');
    }
  },

  deleteGlobally: async (ownerProjectId: string, cardId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_character_card_globally', { ownerProjectId, cardId }, { notification: 'interactive' });
    }
    await delay();
    const idx = mockCharacterCards.findIndex(c => c.id === cardId);
    const card = idx >= 0 ? mockCharacterCards[idx] : undefined;
    if (!card) throw new Error('That character card does not exist');
    if (card.project_id !== ownerProjectId) {
      throw new Error('Only the owning project can delete a character card globally');
    }
    mockCharacterCards.splice(idx, 1);
  },

  listRevisions: async (
    cardId: string,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<CharacterCardRevision[]> => {
    if (isTauri()) {
      return invoke('list_character_card_revisions', { cardId }, options);
    }
    await delay();
    const card = mockCharacterCards.find(c => c.id === cardId);
    if (!card) return [];
    return Array.from({ length: card.revision }, (_, i) => ({
      card_id: cardId,
      revision: card.revision - i,
      data: card.data,
      note: null,
      created_at: card.modified_at,
    }));
  },

  import: async (projectId: string, path: string): Promise<CharacterCard> => {
    if (isTauri()) {
      return invoke('import_character_card', { projectId, path }, { notification: 'interactive' });
    }
    await delay();
    throw new Error('Importing character cards requires the desktop app');
  },

  export: async (cardId: string, path: string, spec: CardSpec = 'v3'): Promise<string> => {
    if (isTauri()) {
      return invoke('export_character_card', { cardId, path, spec }, { notification: 'interactive' });
    }
    await delay();
    throw new Error('Exporting character cards requires the desktop app');
  },

  /** Avatar as a data URL; the webview cannot load local paths directly. */
  readAvatar: async (cardId: string, options: ApiInvokeOptions): Promise<string | null> => {
    if (isTauri()) {
      return invoke('read_character_avatar', { cardId }, options);
    }
    await delay();
    return null;
  },

  listSpeakers: async (projectId: string): Promise<SpeakerMapping[]> => {
    if (isTauri()) {
      return invoke('list_project_speakers', { projectId }, { notification: 'interactive' });
    }
    await delay();
    return mockSpeakers.filter(s => s.project_id === projectId);
  },

  setSpeakerCard: async (
    projectId: string,
    speaker: string,
    cardId: string | null
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('set_speaker_card', { projectId, speaker, cardId }, { notification: 'interactive' });
    }
    await delay();
    const mapping = mockSpeakers.find(s => s.project_id === projectId && s.speaker === speaker);
    if (mapping) mapping.card_id = cardId;
  },

  getForSegment: async (segmentId: string): Promise<CharacterCard | null> => {
    if (isTauri()) {
      return invoke('get_segment_character_card', { segmentId }, { notification: 'interactive' });
    }
    await delay();
    return mockCharacterCards[0] ?? null;
  },

  /** Voice reference for a segment's speaker, or null when there is nothing to send. */
  getVoiceContext: async (
    segmentId: string,
    options: ApiInvokeOptions
  ): Promise<VoiceContext | null> => {
    if (isTauri()) {
      return invoke('get_segment_voice_context', { segmentId }, options);
    }
    await delay();
    const card = mockCharacterCards[0];
    if (!card) return null;
    return {
      card_id: card.id,
      character_name: card.data.name,
      card_revision: card.revision,
      brief: card.data.personality,
    };
  },

  checkVoiceConsistency: async (
    segmentId: string,
    source: string,
    target: string,
    endpoint?: string,
    model?: string
  ): Promise<VoiceConsistencyResult> => {
    if (isTauri()) {
      return invoke('check_voice_consistency', {
        segmentId,
        source,
        target,
        endpoint,
        model,
      }, { notification: 'interactive' });
    }
    await delay(600);
    const card = mockCharacterCards[0];
    return {
      verdict: 'in_voice',
      rationale: 'IN VOICE — mock verdict; run the desktop app for a real check.',
      character_name: card?.data.name ?? 'Unknown',
      card_revision: card?.revision ?? 1,
      checked_by: 'mock',
    };
  },

  listStaleSegments: async (
    cardId: string,
    projectId?: string,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<StaleSegment[]> => {
    if (isTauri()) {
      if (!projectId) throw new Error('An active project is required to list stale segments');
      return invoke('list_stale_character_segments', { projectId, cardId }, options);
    }
    await delay();
    return mockSegments.slice(0, 3).map((segment, idx) => ({
      segment_id: segment.id,
      index: idx,
      source: segment.source,
      target: segment.target,
      speaker: 'INES',
      modified_at: segment.modified_at,
    }));
  },

  requestRework: async (
    cardId: string,
    segmentIds: string[],
    note?: string,
    projectId?: string
  ): Promise<number> => {
    if (isTauri()) {
      if (!projectId) throw new Error('An active project is required to request character rework');
      return invoke('request_character_rework', {
        projectId,
        cardId,
        segmentIds,
        note: note ?? null,
      }, { notification: 'interactive' });
    }
    await delay();
    return segmentIds.length;
  },

  listReworkRequests: async (
    projectId: string,
    status?: ReworkStatus,
    options: ApiInvokeOptions = { notification: 'interactive' }
  ): Promise<ReworkRequest[]> => {
    if (isTauri()) {
      return invoke('list_rework_requests', { projectId, status: status ?? null }, options);
    }
    await delay();
    return [];
  },

  updateReworkRequest: async (
    requestId: string,
    patch: ReworkRequestPatch
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('update_rework_request', {
        requestId,
        status: patch.status ?? null,
        assignee: patch.assignee ?? null,
      }, { notification: 'interactive' });
    }
    await delay();
  },
};

// =============================================================================
// Unified API Export
// =============================================================================

export const api = {
  project: projectApi,
  segment: segmentApi,
  tm: tmApi,
  glossary: glossaryApi,
  git: gitApi,
  file: fileApi,
  mt: mtApi,
  qa: qaApi,
  settings: settingsApi,
  watcher: watcherApi,
  character: characterApi,
};

export default api;

export const secretsApi = {
  set: async (key: string, value: string): Promise<void> => {
    if (isTauri()) {
      // `key` names the credential ("deepl_api_key"); the value never reaches
      // diagnostics, which is the whole point of storing it out of band.
      return invoke('set_secret', { key, value }, {
        notification: 'interactive',
        operation: 'secrets.set',
        context: { key },
      });
    }
    if (value) {
      localStorage.setItem(`housecat_secret_${key}`, value);
    } else {
      localStorage.removeItem(`housecat_secret_${key}`);
    }
  },

  get: async (key: string): Promise<string | null> => {
    if (isTauri()) {
      return invoke('get_secret', { key }, {
        notification: 'interactive',
        operation: 'secrets.get',
        context: { key },
      });
    }
    return localStorage.getItem(`housecat_secret_${key}`);
  },
};
