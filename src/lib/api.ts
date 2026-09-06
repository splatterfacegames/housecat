/**
 * Tauri API bindings for HouseCat
 *
 * This module provides type-safe wrappers around Tauri's invoke API
 * for communicating with the Rust backend.
 *
 * In browser mode, returns mock data for full UI testing without Tauri.
 */

import { fromNativeQaResult, fromNativeBatchQaResult } from './qaWire';
import type { NativeQaResult, NativeBatchQaResult } from '../types/qa';
import type {
  Project,
  ProjectFile,
  ProjectStats,
  DetailedProjectStats,
  PreTranslationSettings,
  PreTranslationResult,
  ImportResult,
  BatchReimportResult,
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
  CommitInfo,
  CommitGraph,
  BranchInfo,
  VersionDiff,
  ExtensionAnalysis,
  UntrackedFile,
  SegmentChange,
  ChangeSummary,
  GitFileChange,
  TranslationFileDiff,
  HistoricalTranslation,
  ExtractedTranslations,
  ApplyTranslationsResult,
  QaProfile,
  QaResult,
  BatchQaResult,
  AppSettings,
  TranslationResponse,
  GlossaryHint,
  OpenAICompatModel,
  OpenAICompatDetectionResult,
} from '../types';
import type { EditRequest, EditResponse } from '../types/operation';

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
} from './mockData';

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
async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!tauriInvoke) {
    const tauri = await import('@tauri-apps/api/core');
    tauriInvoke = tauri.invoke;
  }
  return tauriInvoke<T>(cmd, args);
}

/**
 * Check if running in browser mode (for UI components to show appropriate messages)
 */
export const isBrowserMode = (): boolean => !isTauri();

/**
 * Simulate network delay for realistic mock behavior
 */
const delay = (ms: number = 100) => new Promise(resolve => setTimeout(resolve, ms));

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
      return invoke('create_project', { name, sourceLang, targetLang, path });
    }
    await delay(200);
    return mockState.createProject(name, sourceLang, targetLang, path);
  },

  get: async (id: string): Promise<Project | null> => {
    if (isTauri()) {
      return invoke('get_project', { id });
    }
    await delay();
    return mockState.getProject(id) || null;
  },

  list: async (): Promise<Project[]> => {
    if (isTauri()) {
      return invoke('list_projects');
    }
    await delay();
    return mockState.projects;
  },

  update: async (project: Project): Promise<void> => {
    if (isTauri()) {
      return invoke('update_project', { project });
    }
    await delay();
    const idx = mockState.projects.findIndex(p => p.id === project.id);
    if (idx >= 0) {
      mockState.projects[idx] = project;
    }
  },

  delete: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_project', { id });
    }
    await delay();
    mockState.projects = mockState.projects.filter(p => p.id !== id);
  },

  getStats: async (id: string): Promise<ProjectStats> => {
    if (isTauri()) {
      const stats = await invoke<DetailedProjectStats>('calculate_project_stats', { projectId: id });
      return {
        total_segments: stats.total_segments,
        translated_segments: stats.translated_segments,
        reviewed_segments: stats.reviewed_segments,
        approved_segments: stats.approved_segments,
        total_words: stats.total_source_words,
        translated_words: stats.translated_source_words,
      };
    }
    await delay();
    const project = mockState.getProject(id);
    return project?.stats || mockProjectStats;
  },

  calculateDetailedStats: async (projectId: string): Promise<DetailedProjectStats> => {
    if (isTauri()) {
      return invoke('calculate_project_stats', { projectId });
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
      return invoke('pretranslate_project', { projectId, tmIds, settings });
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

export const segmentApi = {
  applyEdit: async (request: EditRequest): Promise<EditResponse> => {
    if (!Number.isSafeInteger(request.expected_revision)) {
      throw new Error('Edit revision must be a safe integer');
    }
    if (!isTauri()) {
      throw new Error('Revision-checked edits require the desktop application');
    }
    return invoke('apply_segment_edit', { request });
  },

  get: async (id: string): Promise<Segment | null> => {
    if (isTauri()) {
      return invoke('get_segment', { id });
    }
    await delay();
    return mockSegments.find(s => s.id === id) || null;
  },

  listByFile: async (fileId: string): Promise<Segment[]> => {
    if (isTauri()) {
      return invoke('list_segments_by_file', { fileId });
    }
    await delay();
    return mockSegments.filter(s => s.file_id === fileId);
  },

  listByProject: async (projectId: string): Promise<Segment[]> => {
    if (isTauri()) {
      return invoke('list_segments_by_project', { projectId });
    }
    await delay();
    return mockState.getSegments(projectId).length > 0
      ? mockState.getSegments(projectId)
      : mockSegments;
  },

  updateTarget: async (
    id: string,
    target: string,
    status: SegmentStatus
  ): Promise<void> => {
    if (isTauri()) {
      return invoke('update_segment_target', { id, target, status });
    }
    await delay(50);
    mockState.updateSegment(id, target, status);
  },

  confirm: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('confirm_segment', { id });
    }
    await delay(50);
    mockState.updateSegment(id, '', 'approved');
  },

  lock: async (id: string, locked: boolean): Promise<void> => {
    if (isTauri()) {
      return invoke('lock_segment', { id, locked });
    }
    await delay(50);
    const seg = mockSegments.find(s => s.id === id);
    if (seg) seg.locked = locked;
  },

  getWithContext: async (id: string): Promise<SegmentWithContext> => {
    if (isTauri()) {
      return invoke('get_segment_with_context', { id });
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
      return invoke('add_segment_note', { segmentId, content, noteType });
    }
    await delay();
    return {
      id: Math.random().toString(36).substring(2),
      segment_id: segmentId,
      content,
      note_type: noteType,
      created_at: new Date().toISOString(),
    };
  },

  getNotes: async (segmentId: string): Promise<SegmentNote[]> => {
    if (isTauri()) {
      return invoke('get_segment_notes', { segmentId });
    }
    await delay();
    return [
      {
        id: 'note-1',
        segment_id: segmentId,
        content: 'Check terminology with client',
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
      return invoke('find_in_project', { projectId, settings });
    }
    await delay(200);
    return { matches: [], total_matches: 0, replaced_count: 0, segments_affected: 0 };
  },

  replaceInProject: async (
    projectId: string,
    settings: FindReplaceSettings
  ): Promise<FindReplaceResult> => {
    if (isTauri()) {
      return invoke('replace_in_project', { projectId, settings });
    }
    await delay(300);
    return { matches: [], total_matches: 0, replaced_count: 0, segments_affected: 0 };
  },
};

// =============================================================================
// Translation Memory Commands
// =============================================================================

// =============================================================================
// TM match normalization
// =============================================================================
//
// `housecat_core::models::TmMatch` carries no `rename_all` and uses its own
// field names: `score`, `original_score`, and match types spelled
// `context_double` / `context_single`. The frontend's `TmMatch` type — and the
// mock data the browser mode serves — use `match_percentage`,
// `original_percentage` and `context_102` / `context_101`. This maps one onto
// the other in the single place the Tauri payload arrives, so components see
// one shape.
//
// `exact_out_of_voice` needs this to render at all: its demoted score lives in
// `score` and the 100 it was demoted from lives in `original_score`.

/** The wire shape of a TM match, exactly as the Rust struct serializes. */
interface RawTmMatch extends Omit<Partial<TmMatch>, 'match_type'> {
  tu: TmMatch['tu'];
  /** Score after penalties, 0-102. */
  score?: number;
  /** Score before penalties, when one was applied. */
  original_score?: number;
  /** Raw discriminant; the Rust and TypeScript spellings differ. */
  match_type: string;
}

const RAW_MATCH_TYPES: Record<string, TmMatch['match_type']> = {
  context_double: 'context_102',
  context_single: 'context_101',
  contextdouble: 'context_102',
  contextsingle: 'context_101',
  exact: 'exact',
  exact_out_of_voice: 'exact_out_of_voice',
  fuzzy: 'fuzzy',
  mt: 'mt',
  machinetranslation: 'mt',
  none: 'none',
  nomatch: 'none',
};

function normalizeTmMatch(raw: RawTmMatch): TmMatch {
  const percentage = raw.match_percentage ?? raw.score ?? 0;
  const original = raw.original_percentage ?? raw.original_score;

  const match: TmMatch = {
    tu: raw.tu,
    match_type: RAW_MATCH_TYPES[raw.match_type] ?? 'fuzzy',
    match_percentage: percentage,
  };

  if (raw.diff !== undefined) match.diff = raw.diff;
  if (raw.from_project_tm !== undefined) match.from_project_tm = raw.from_project_tm;
  if (raw.tm_source !== undefined) match.tm_source = raw.tm_source;
  if (original !== undefined) match.original_percentage = original;
  if (raw.penalty_applied !== undefined) match.penalty_applied = raw.penalty_applied;

  return match;
}

export const tmApi = {
  create: async (
    name: string,
    sourceLang: string,
    targetLang: string,
    tmType: 'master' | 'project'
  ): Promise<TranslationMemory> => {
    if (isTauri()) {
      return invoke('create_tm', { name, sourceLang, targetLang, tmType });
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
      return invoke('get_tm', { id });
    }
    await delay();
    return mockTMs.find(tm => tm.id === id) || null;
  },

  list: async (): Promise<TranslationMemory[]> => {
    if (isTauri()) {
      return invoke('list_tms');
    }
    await delay();
    return mockTMs;
  },

  delete: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_tm', { id });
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
    precedingSource?: string,
    followingSource?: string,
    fuzzyThreshold?: number,
    segmentId?: string
  ): Promise<TmMatch[]> => {
    if (isTauri()) {
      const raw = await invoke<RawTmMatch[]>('find_tm_matches', {
        sourceText,
        sourceLang,
        targetLang,
        tmIds,
        projectId,
        precedingSource,
        followingSource,
        fuzzyThreshold,
        // Lets the engine judge whether a match is in this segment's voice.
        // Omitted, the lookup behaves exactly as it did before voice existed.
        segmentId,
      });
      return raw.map(normalizeTmMatch);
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
        tmId,
        source,
        target,
        sourceLang,
        targetLang,
        contextPrev,
        contextNext,
        sourceFile,
      });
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
      });
    }
    await delay(200);
    return [];
  },

  importTmx: async (tmId: string, filePath: string): Promise<number> => {
    if (isTauri()) {
      return invoke('import_tmx', { tmId, filePath });
    }
    await delay(1000);
    return 150; // Mock: imported 150 entries
  },

  exportTmx: async (tmId: string, outputPath: string): Promise<void> => {
    if (isTauri()) {
      return invoke('export_tmx', { tmId, outputPath });
    }
    await delay(500);
  },
};

// =============================================================================
// Glossary Commands
// =============================================================================

export const glossaryApi = {
  create: async (
    name: string,
    sourceLang: string,
    targetLang: string
  ): Promise<Glossary> => {
    if (isTauri()) {
      return invoke('create_glossary', { name, sourceLang, targetLang });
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
      return invoke('get_glossary', { id });
    }
    await delay();
    return mockGlossaries.find(g => g.id === id) || null;
  },

  list: async (): Promise<Glossary[]> => {
    if (isTauri()) {
      return invoke('list_glossaries');
    }
    await delay();
    return mockGlossaries;
  },

  delete: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_glossary', { id });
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
      return invoke('add_glossary_entry', { glossaryId, sourceTerm, targetTerm });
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
      return invoke('list_glossary_entries', { glossaryId });
    }
    await delay();
    return mockGlossaryEntries.filter(e => e.glossary_id === glossaryId);
  },

  updateEntry: async (entry: GlossaryEntry): Promise<void> => {
    if (isTauri()) {
      return invoke('update_glossary_entry', { entry });
    }
    await delay();
    const idx = mockGlossaryEntries.findIndex(e => e.id === entry.id);
    if (idx >= 0) mockGlossaryEntries[idx] = entry;
  },

  deleteEntry: async (id: string): Promise<void> => {
    if (isTauri()) {
      return invoke('delete_glossary_entry', { id });
    }
    await delay();
    const idx = mockGlossaryEntries.findIndex(e => e.id === id);
    if (idx >= 0) mockGlossaryEntries.splice(idx, 1);
  },

  findMatchingTerms: async (
    text: string,
    glossaryIds: string[]
  ): Promise<GlossaryEntry[]> => {
    if (isTauri()) {
      return invoke('find_matching_terms', { text, glossaryIds });
    }
    await delay();
    const textLower = text.toLowerCase();
    return mockGlossaryEntries.filter(e =>
      textLower.includes(e.source_term.toLowerCase())
    );
  },
};

// =============================================================================
// Git Commands
// =============================================================================

export const gitApi = {
  init: async (path: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_init', { path });
    }
    await delay(200);
  },

  isRepo: async (path: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('git_is_repo', { path });
    }
    await delay();
    return true;
  },

  getWorkingChanges: async (path: string): Promise<GitFileChange[]> => {
    if (isTauri()) {
      return invoke('git_get_working_changes', { path });
    }
    await delay(200);
    return [];
  },

  getFileDiff: async (repoPath: string, filePath: string): Promise<TranslationFileDiff> => {
    if (isTauri()) {
      return invoke('git_get_file_diff', { repoPath, filePath });
    }
    await delay(200);
    // Mock response for browser mode
    return {
      path: filePath,
      filename: filePath.split('/').pop() || filePath,
      segments: [],
      total_changes: 0,
    };
  },

  createCheckpoint: async (path: string, message: string): Promise<string> => {
    if (isTauri()) {
      return invoke('git_create_checkpoint', { path, message });
    }
    await delay(300);
    return Math.random().toString(36).substring(2, 10);
  },

  createCheckpointSelected: async (path: string, message: string, filePaths: string[]): Promise<string> => {
    if (isTauri()) {
      return invoke('git_create_checkpoint_selected', { path, message, filePaths });
    }
    await delay(300);
    return Math.random().toString(36).substring(2, 10);
  },

  getHistory: async (path: string, maxCount?: number): Promise<CommitInfo[]> => {
    if (isTauri()) {
      return invoke('git_get_history', { path, maxCount });
    }
    await delay();
    return mockCommits.slice(0, maxCount || 10);
  },

  getCommitGraph: async (path: string, maxCount?: number): Promise<CommitGraph> => {
    if (isTauri()) {
      return invoke('git_get_commit_graph', { path, maxCount });
    }
    await delay();
    return mockCommitGraph;
  },

  listBranches: async (path: string): Promise<BranchInfo[]> => {
    if (isTauri()) {
      return invoke('git_list_branches', { path });
    }
    await delay();
    return mockBranches;
  },

  currentBranch: async (path: string): Promise<string> => {
    if (isTauri()) {
      return invoke('git_current_branch', { path });
    }
    await delay();
    return 'main';
  },

  createBranch: async (path: string, name: string, message: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_create_branch', { path, name, message });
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
      return invoke('git_switch_branch', { path, name });
    }
    await delay(200);
    mockBranches.forEach(b => b.is_current = b.name === name);
  },

  mergeBranch: async (path: string, branchName: string): Promise<string> => {
    if (isTauri()) {
      return invoke('git_merge_branch', { path, branchName });
    }
    await delay(300);
    return 'merge123';
  },

  deleteBranch: async (path: string, name: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_delete_branch', { path, name });
    }
    await delay(200);
    const idx = mockBranches.findIndex(b => b.name === name);
    if (idx >= 0) mockBranches.splice(idx, 1);
  },

  rollbackTo: async (path: string, commitId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_rollback_to', { path, commitId });
    }
    await delay(300);
  },

  compare: async (path: string, fromRef: string, toRef: string): Promise<VersionDiff> => {
    if (isTauri()) {
      return invoke('git_compare', { path, fromRef, toRef });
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
      return invoke('git_has_changes', { path });
    }
    await delay();
    return true;
  },

  analyzeExtensions: async (path: string): Promise<ExtensionAnalysis[]> => {
    if (isTauri()) {
      return invoke('git_analyze_extensions', { path });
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
      return invoke('git_track_extension_lfs', { path, extension });
    }
    await delay();
  },

  trackExtensionText: async (path: string, extension: string): Promise<void> => {
    if (isTauri()) {
      return invoke('git_track_extension_text', { path, extension });
    }
    await delay();
  },

  isLfsAvailable: async (): Promise<boolean> => {
    if (isTauri()) {
      return invoke('git_is_lfs_available');
    }
    await delay();
    return true;
  },

  getUntrackedFiles: async (path: string): Promise<UntrackedFile[]> => {
    if (isTauri()) {
      return invoke('git_get_untracked_files', { path });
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
      return invoke('git_get_uncommitted_changes', { projectId });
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
      return invoke('git_stage_segments', { segmentIds });
    }
    await delay();
    return segmentIds.length;
  },

  /**
   * Unstage segments
   */
  unstageSegments: async (segmentIds: string[]): Promise<number> => {
    if (isTauri()) {
      return invoke('git_unstage_segments', { segmentIds });
    }
    await delay();
    return segmentIds.length;
  },

  /**
   * Get staged segments for a project
   */
  getStagedSegments: async (projectId: string): Promise<SegmentChange[]> => {
    if (isTauri()) {
      return invoke('git_get_staged_segments', { projectId });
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
      return invoke('git_commit_translation_changes', { projectId, message });
    }
    await delay(500);
    return 'mock-commit-' + Math.random().toString(36).substring(2, 10);
  },

  // =========================================================================
  // Translation Restore (from history)
  // =========================================================================

  /**
   * Extract translations from a file at a specific commit
   * Used for restoring translations when file format changes
   */
  extractTranslations: async (
    projectId: string,
    commitId: string,
    filePath: string
  ): Promise<ExtractedTranslations> => {
    if (isTauri()) {
      return invoke('git_extract_translations', { projectId, commitId, filePath });
    }
    await delay(300);
    return {
      commit_id: commitId,
      file_path: filePath,
      translations: [],
      total_segments: 0,
      translated_segments: 0,
    };
  },

  /**
   * Apply historical translations to current segments
   * Matches by source text to restore translations even when file format changed
   */
  applyHistoricalTranslations: async (
    fileId: string,
    translations: HistoricalTranslation[],
    overwriteExisting: boolean
  ): Promise<ApplyTranslationsResult> => {
    if (isTauri()) {
      return invoke('git_apply_historical_translations', {
        fileId,
        translations,
        overwriteExisting
      });
    }
    await delay(300);
    return {
      updated_count: 0,
      matched_count: 0,
      unmatched_count: translations.length,
      updates: [],
    };
  },

  /**
   * Revert a single segment's translation to its previous value
   */
  revertSegmentTranslation: async (
    projectId: string,
    filePath: string,
    source: string,
    oldTarget: string,
    currentTarget?: string
  ): Promise<boolean> => {
    if (isTauri()) {
      return invoke('git_revert_segment_translation', {
        projectId,
        filePath,
        source,
        oldTarget,
        currentTarget: currentTarget ?? null
      });
    }
    await delay(100);
    return true;
  },
};

// =============================================================================
// File Commands
// =============================================================================

export const fileApi = {
  import: async (projectId: string, filePath: string): Promise<ImportResult> => {
    if (isTauri()) {
      return invoke('import_file', { projectId, filePath });
    }
    await delay(500);
    const filename = filePath.split(/[/\\]/).pop() || 'imported.xml';
    return {
      file_id: Math.random().toString(36).substring(2),
      filename,
      segment_count: 25,
    };
  },

  reimport: async (fileId: string): Promise<ImportResult> => {
    if (isTauri()) {
      return invoke('reimport_file', { fileId });
    }
    await delay(500);
    return {
      file_id: fileId,
      filename: 'reimported.xml',
      segment_count: 25,
    };
  },

  batchReimport: async (fileIds: string[]): Promise<BatchReimportResult> => {
    if (isTauri()) {
      return invoke('batch_reimport_files', { fileIds });
    }
    await delay(500);
    return {
      successful: fileIds.map(id => ({
        file_id: id,
        filename: 'file.xml',
        segment_count: 25,
      })),
      failed: [],
      total: fileIds.length,
    };
  },

  export: async (fileId: string, outputPath: string, format: string): Promise<void> => {
    if (isTauri()) {
      return invoke('export_file', { fileId, outputPath, format });
    }
    await delay(500);
  },

  saveProjectFiles: async (projectId: string): Promise<number> => {
    if (isTauri()) {
      return invoke('save_project_files', { projectId });
    }
    await delay(500);
    return 1;
  },

  importTmx: async (tmId: string, filePath: string): Promise<number> => {
    if (isTauri()) {
      return invoke('import_tmx', { tmId, filePath });
    }
    await delay(1000);
    return 150;
  },

  exportTmx: async (tmId: string, outputPath: string): Promise<void> => {
    if (isTauri()) {
      return invoke('export_tmx', { tmId, outputPath });
    }
    await delay(500);
  },

  list: async (projectId: string): Promise<ProjectFile[]> => {
    if (isTauri()) {
      return invoke('list_project_files', { projectId });
    }
    await delay();
    return mockFiles.filter(f => f.project_id === projectId);
  },
};

// =============================================================================
// MT Commands
// =============================================================================

export const mtApi = {
  translateWithDeepL: async (
    apiKey: string,
    text: string,
    sourceLang: string,
    targetLang: string,
    formality?: string
  ): Promise<TranslationResponse> => {
    if (isTauri()) {
      return invoke('translate_with_deepl', {
        apiKey,
        text,
        sourceLang,
        targetLang,
        formality,
      });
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
    glossaryHints?: GlossaryHint[]
  ): Promise<TranslationResponse> => {
    if (isTauri()) {
      return invoke('translate_with_openai', {
        apiKey,
        text,
        sourceLang,
        targetLang,
        model,
        glossaryHints,
      });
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
    model?: string
  ): Promise<TranslationResponse> => {
    if (isTauri()) {
      return invoke('translate_with_ollama', {
        text,
        sourceLang,
        targetLang,
        endpoint,
        model,
      });
    }
    await delay(400);
    return {
      translated_text: `[Ollama Mock] ${text}`,
      detected_source_lang: sourceLang,
      provider: 'ollama',
    };
  },

  /**
   * Translate via any OpenAI-compatible server (LM Studio, vLLM, llama.cpp,
   * LiteLLM, OpenRouter, ...). endpoint is the API root incl. version path.
   */
  translateWithOpenAICompatible: async (
    endpoint: string,
    apiKey: string | undefined,
    model: string,
    text: string,
    sourceLang: string,
    targetLang: string,
    glossaryHints?: GlossaryHint[]
  ): Promise<TranslationResponse> => {
    if (isTauri()) {
      return invoke('translate_with_openai_compatible', {
        endpoint,
        apiKey: apiKey ?? null,
        model,
        text,
        sourceLang,
        targetLang,
        glossaryHints,
      });
    }
    await delay(400);
    return {
      translated_text: `[OpenAI-compatible Mock] ${text}`,
      detected_source_lang: sourceLang,
      provider: 'openai_compatible',
    };
  },

  /** Detect LM Studio on localhost:1234 and list its loaded models */
  detectLmStudio: async (): Promise<OpenAICompatDetectionResult> => {
    if (isTauri()) {
      return invoke('detect_lm_studio_server');
    }
    await delay(200);
    return {
      running: true,
      endpoint: 'http://localhost:1234/v1',
      models: [
        { id: 'qwen2.5-14b-instruct' },
        { id: 'gemma-3-12b-it' },
      ],
    };
  },

  /** List models from any OpenAI-compatible endpoint */
  listOpenAICompatibleModels: async (
    endpoint: string,
    apiKey?: string
  ): Promise<OpenAICompatModel[]> => {
    if (isTauri()) {
      return invoke('list_openai_compatible_models', {
        endpoint,
        apiKey: apiKey ?? null,
      });
    }
    await delay(200);
    return [{ id: 'mock-model' }];
  },

  testOpenAICompatibleConnection: async (
    endpoint: string,
    apiKey?: string
  ): Promise<boolean> => {
    if (isTauri()) {
      return invoke('test_openai_compatible_connection', {
        endpoint,
        apiKey: apiKey ?? null,
      });
    }
    await delay(300);
    return endpoint.length > 0;
  },

  testDeepLConnection: async (apiKey: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('test_deepl_connection', { apiKey });
    }
    await delay(300);
    return apiKey.length > 0;
  },

  testOpenAIConnection: async (apiKey: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('test_openai_connection', { apiKey });
    }
    await delay(300);
    return apiKey.length > 0;
  },

  testOllamaConnection: async (endpoint?: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('test_ollama_connection', { endpoint });
    }
    await delay(300);
    return true;
  },

  detectOllama: async (): Promise<OllamaDetectionResult> => {
    if (isTauri()) {
      return invoke('detect_ollama_server');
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
      return invoke('list_ollama_server_models', { endpoint });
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
      });
    }
    await delay(500);
    return 'Translate segments in project files';
  },

  generateCommitMessageOpenAICompatible: async (
    changesSummary: string,
    endpoint: string,
    model: string,
    apiKey?: string
  ): Promise<string> => {
    if (isTauri()) {
      return invoke('generate_commit_message_openai_compatible', {
        changesSummary,
        endpoint,
        model,
        apiKey: apiKey ?? null,
      });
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
    profile?: QaProfile
  ): Promise<QaResult> => {
    if (isTauri()) {
      return fromNativeQaResult(await invoke<NativeQaResult>('run_qa_check', { segmentId, profile }));
    }
    await delay(100);
    return { ...mockQaResult, segment_id: segmentId };
  },

  runBatch: async (
    projectId: string,
    profile?: QaProfile
  ): Promise<BatchQaResult> => {
    if (isTauri()) {
      return fromNativeBatchQaResult(await invoke<NativeBatchQaResult>('run_batch_qa', { projectId, profile }));
    }
    await delay(500);
    return mockBatchQaResult;
  },

  getDefaultProfile: async (): Promise<QaProfile> => {
    if (isTauri()) {
      return invoke('get_default_qa_profile');
    }
    await delay();
    return mockQaProfile;
  },
};

// =============================================================================
// Settings Commands
// =============================================================================

/**
 * Secret storage backed by the OS credential store (Windows Credential
 * Manager / macOS Keychain / libsecret). Falls back to localStorage in
 * browser mode.
 */
export const secretsApi = {
  set: async (key: string, value: string): Promise<void> => {
    if (isTauri()) {
      return invoke('set_secret', { key, value });
    }
    if (value) {
      localStorage.setItem(`housecat_secret_${key}`, value);
    } else {
      localStorage.removeItem(`housecat_secret_${key}`);
    }
  },

  get: async (key: string): Promise<string | null> => {
    if (isTauri()) {
      return invoke('get_secret', { key });
    }
    return localStorage.getItem(`housecat_secret_${key}`);
  },
};

export const settingsApi = {
  get: async (): Promise<AppSettings> => {
    if (isTauri()) {
      return invoke('get_settings');
    }
    await delay();
    return mockSettings;
  },

  /** Create a manual database backup; returns the backup file path */
  backupDatabase: async (): Promise<string> => {
    if (isTauri()) {
      return invoke('backup_database');
    }
    await delay(400);
    return 'C:\\mock\\backups\\housecat-20260610-120000.db';
  },

  /** List existing backups as [filename, sizeBytes], newest first */
  listDatabaseBackups: async (): Promise<[string, number][]> => {
    if (isTauri()) {
      return invoke('list_database_backups');
    }
    await delay(200);
    return [['housecat-20260610-120000.db', 1024 * 1024]];
  },

  save: async (settings: AppSettings): Promise<void> => {
    if (isTauri()) {
      return invoke('save_settings', { settings });
    }
    await delay();
    Object.assign(mockSettings, settings);
  },

  getDataDirectory: async (): Promise<string> => {
    if (isTauri()) {
      return invoke('get_data_directory');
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
      return invoke('start_watching_project', { projectId, projectPath });
    }
    // Browser mode: no-op
  },

  stopWatching: async (projectId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('stop_watching_project', { projectId });
    }
  },

  isWatching: async (projectId: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('is_watching_project', { projectId });
    }
    return false;
  },

  // Git directory watcher (for external git changes)
  startWatchingGit: async (projectId: string, projectPath: string): Promise<void> => {
    if (isTauri()) {
      return invoke('start_watching_git', { projectId, projectPath });
    }
    // Browser mode: no-op
  },

  stopWatchingGit: async (projectId: string): Promise<void> => {
    if (isTauri()) {
      return invoke('stop_watching_git', { projectId });
    }
  },

  isWatchingGit: async (projectId: string): Promise<boolean> => {
    if (isTauri()) {
      return invoke('is_watching_git', { projectId });
    }
    return false;
  },
};

// =============================================================================
// Revision API (re-exported from revisionApi.ts)
// =============================================================================

export { revisionApi } from './revisionApi';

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
};

export default api;
