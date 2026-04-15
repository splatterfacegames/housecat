/**
 * Tauri API bindings for HouseCat
 *
 * This module provides type-safe wrappers around Tauri's invoke API
 * for communicating with the Rust backend.
 *
 * Includes browser-safe fallbacks for UI development without Tauri.
 */

import type {
  Project,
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
  CommitInfo,
  CommitGraph,
  BranchInfo,
  VersionDiff,
  QaProfile,
  QaResult,
  BatchQaResult,
  AppSettings,
  TranslationResponse,
  GlossaryHint,
} from '../types';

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
 * Browser-safe invoke wrapper
 * - In Tauri: calls the real backend
 * - In browser: throws a helpful error
 */
async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    console.warn(`[Browser Mode] Tauri command "${cmd}" not available`);
    throw new Error(
      `This feature requires the desktop app. ` +
      `Run "npm run tauri:dev" to use full functionality.`
    );
  }

  // Lazy load the Tauri invoke function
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

// =============================================================================
// Project Commands
// =============================================================================

export const projectApi = {
  create: (
    name: string,
    sourceLang: string,
    targetLang: string,
    path: string
  ): Promise<Project> =>
    invoke('create_project', {
      name,
      sourceLang,
      targetLang,
      path,
    }),

  get: (id: string): Promise<Project | null> =>
    invoke('get_project', { id }),

  list: (): Promise<Project[]> =>
    invoke('list_projects'),

  update: (project: Project): Promise<void> =>
    invoke('update_project', { project }),

  delete: (id: string): Promise<void> =>
    invoke('delete_project', { id }),

  getStats: (id: string): Promise<ProjectStats> =>
    invoke('get_project_stats', { id }),

  calculateDetailedStats: (projectId: string): Promise<DetailedProjectStats> =>
    invoke('calculate_project_stats', { projectId }),

  pretranslate: (
    projectId: string,
    tmIds: string[],
    settings: PreTranslationSettings
  ): Promise<PreTranslationResult> =>
    invoke('pretranslate_project', { projectId, tmIds, settings }),
};

// =============================================================================
// Segment Commands
// =============================================================================

export const segmentApi = {
  get: (id: string): Promise<Segment | null> =>
    invoke('get_segment', { id }),

  listByFile: (fileId: string): Promise<Segment[]> =>
    invoke('list_segments_by_file', { fileId }),

  listByProject: (projectId: string): Promise<Segment[]> =>
    invoke('list_segments_by_project', { projectId }),

  updateTarget: (
    id: string,
    target: string,
    status: SegmentStatus
  ): Promise<void> =>
    invoke('update_segment_target', { id, target, status }),

  confirm: (id: string): Promise<void> =>
    invoke('confirm_segment', { id }),

  lock: (id: string, locked: boolean): Promise<void> =>
    invoke('lock_segment', { id, locked }),

  getWithContext: (id: string): Promise<SegmentWithContext> =>
    invoke('get_segment_with_context', { id }),

  addNote: (
    segmentId: string,
    content: string,
    noteType: NoteType = 'comment'
  ): Promise<SegmentNote> =>
    invoke('add_segment_note', { segmentId, content, noteType }),

  getNotes: (segmentId: string): Promise<SegmentNote[]> =>
    invoke('get_segment_notes', { segmentId }),

  findInProject: (
    projectId: string,
    settings: FindReplaceSettings
  ): Promise<FindReplaceResult> =>
    invoke('find_in_project', { projectId, settings }),

  replaceInProject: (
    projectId: string,
    settings: FindReplaceSettings
  ): Promise<FindReplaceResult> =>
    invoke('replace_in_project', { projectId, settings }),
};

// =============================================================================
// Translation Memory Commands
// =============================================================================

export const tmApi = {
  create: (
    name: string,
    sourceLang: string,
    targetLang: string,
    tmType: 'master' | 'project'
  ): Promise<TranslationMemory> =>
    invoke('create_tm', { name, sourceLang, targetLang, tmType }),

  get: (id: string): Promise<TranslationMemory | null> =>
    invoke('get_tm', { id }),

  list: (): Promise<TranslationMemory[]> =>
    invoke('list_tms'),

  delete: (id: string): Promise<void> =>
    invoke('delete_tm', { id }),

  findMatches: (
    sourceText: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[],
    projectId: string,
    precedingSource?: string,
    followingSource?: string,
    fuzzyThreshold?: number
  ): Promise<TmMatch[]> =>
    invoke('find_tm_matches', {
      sourceText,
      sourceLang,
      targetLang,
      tmIds,
      projectId,
      precedingSource,
      followingSource,
      fuzzyThreshold,
    }),

  addTu: (
    tmId: string,
    source: string,
    target: string,
    sourceLang: string,
    targetLang: string,
    contextPrev?: string,
    contextNext?: string
  ): Promise<TranslationUnit> =>
    invoke('add_tu_to_tm', {
      tmId,
      source,
      target,
      sourceLang,
      targetLang,
      contextPrev,
      contextNext,
    }),

  concordanceSearch: (
    query: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[],
    limit?: number
  ): Promise<TranslationUnit[]> =>
    invoke('concordance_search', {
      query,
      sourceLang,
      targetLang,
      tmIds,
      limit,
    }),

  importTmx: (tmId: string, filePath: string): Promise<number> =>
    invoke('import_tmx', { tmId, filePath }),

  exportTmx: (tmId: string, outputPath: string): Promise<void> =>
    invoke('export_tmx', { tmId, outputPath }),
};

// =============================================================================
// Glossary Commands
// =============================================================================

export const glossaryApi = {
  create: (
    name: string,
    sourceLang: string,
    targetLang: string
  ): Promise<Glossary> =>
    invoke('create_glossary', { name, sourceLang, targetLang }),

  get: (id: string): Promise<Glossary | null> =>
    invoke('get_glossary', { id }),

  list: (): Promise<Glossary[]> =>
    invoke('list_glossaries'),

  delete: (id: string): Promise<void> =>
    invoke('delete_glossary', { id }),

  addEntry: (
    glossaryId: string,
    sourceTerm: string,
    targetTerm: string
  ): Promise<GlossaryEntry> =>
    invoke('add_glossary_entry', { glossaryId, sourceTerm, targetTerm }),

  listEntries: (glossaryId: string): Promise<GlossaryEntry[]> =>
    invoke('list_glossary_entries', { glossaryId }),

  updateEntry: (entry: GlossaryEntry): Promise<void> =>
    invoke('update_glossary_entry', { entry }),

  deleteEntry: (id: string): Promise<void> =>
    invoke('delete_glossary_entry', { id }),

  findMatchingTerms: (
    text: string,
    glossaryIds: string[]
  ): Promise<GlossaryEntry[]> =>
    invoke('find_matching_terms', { text, glossaryIds }),
};

// =============================================================================
// Git Commands
// =============================================================================

export const gitApi = {
  init: (path: string): Promise<void> =>
    invoke('git_init', { path }),

  isRepo: (path: string): Promise<boolean> =>
    invoke('git_is_repo', { path }),

  createCheckpoint: (path: string, message: string): Promise<string> =>
    invoke('git_create_checkpoint', { path, message }),

  getHistory: (path: string, maxCount?: number): Promise<CommitInfo[]> =>
    invoke('git_get_history', { path, maxCount }),

  getCommitGraph: (path: string, maxCount?: number): Promise<CommitGraph> =>
    invoke('git_get_commit_graph', { path, maxCount }),

  listBranches: (path: string): Promise<BranchInfo[]> =>
    invoke('git_list_branches', { path }),

  currentBranch: (path: string): Promise<string> =>
    invoke('git_current_branch', { path }),

  createBranch: (path: string, name: string, message: string): Promise<void> =>
    invoke('git_create_branch', { path, name, message }),

  switchBranch: (path: string, name: string): Promise<void> =>
    invoke('git_switch_branch', { path, name }),

  mergeBranch: (path: string, branchName: string): Promise<string> =>
    invoke('git_merge_branch', { path, branchName }),

  deleteBranch: (path: string, name: string): Promise<void> =>
    invoke('git_delete_branch', { path, name }),

  rollbackTo: (path: string, commitId: string): Promise<void> =>
    invoke('git_rollback_to', { path, commitId }),

  compare: (path: string, fromRef: string, toRef: string): Promise<VersionDiff> =>
    invoke('git_compare', { path, fromRef, toRef }),

  hasChanges: (path: string): Promise<boolean> =>
    invoke('git_has_changes', { path }),
};

// =============================================================================
// File Commands
// =============================================================================

export const fileApi = {
  import: (projectId: string, filePath: string): Promise<ImportResult> =>
    invoke('import_file', { projectId, filePath }),

  export: (fileId: string, outputPath: string, format: string): Promise<void> =>
    invoke('export_file', { fileId, outputPath, format }),

  importTmx: (tmId: string, filePath: string): Promise<number> =>
    invoke('import_tmx', { tmId, filePath }),

  exportTmx: (tmId: string, outputPath: string): Promise<void> =>
    invoke('export_tmx', { tmId, outputPath }),
};

// =============================================================================
// MT Commands
// =============================================================================

export const mtApi = {
  translateWithDeepL: (
    apiKey: string,
    text: string,
    sourceLang: string,
    targetLang: string,
    formality?: string
  ): Promise<TranslationResponse> =>
    invoke('translate_with_deepl', {
      apiKey,
      text,
      sourceLang,
      targetLang,
      formality,
    }),

  translateWithOpenAI: (
    apiKey: string,
    text: string,
    sourceLang: string,
    targetLang: string,
    model?: string,
    glossaryHints?: GlossaryHint[]
  ): Promise<TranslationResponse> =>
    invoke('translate_with_openai', {
      apiKey,
      text,
      sourceLang,
      targetLang,
      model,
      glossaryHints,
    }),

  translateWithOllama: (
    text: string,
    sourceLang: string,
    targetLang: string,
    endpoint?: string,
    model?: string
  ): Promise<TranslationResponse> =>
    invoke('translate_with_ollama', {
      text,
      sourceLang,
      targetLang,
      endpoint,
      model,
    }),

  testDeepLConnection: (apiKey: string): Promise<boolean> =>
    invoke('test_deepl_connection', { apiKey }),

  testOpenAIConnection: (apiKey: string): Promise<boolean> =>
    invoke('test_openai_connection', { apiKey }),

  testOllamaConnection: (endpoint?: string): Promise<boolean> =>
    invoke('test_ollama_connection', { endpoint }),
};

// =============================================================================
// QA Commands
// =============================================================================

export const qaApi = {
  runCheck: (
    segmentId: string,
    profile?: QaProfile
  ): Promise<QaResult> =>
    invoke('run_qa_check', { segmentId, profile }),

  runBatch: (
    projectId: string,
    profile?: QaProfile
  ): Promise<BatchQaResult> =>
    invoke('run_batch_qa', { projectId, profile }),

  getDefaultProfile: (): Promise<QaProfile> =>
    invoke('get_default_qa_profile'),
};

// =============================================================================
// Settings Commands
// =============================================================================

export const settingsApi = {
  get: (): Promise<AppSettings> =>
    invoke('get_settings'),

  save: (settings: AppSettings): Promise<void> =>
    invoke('save_settings', { settings }),

  getDataDirectory: (): Promise<string> =>
    invoke('get_data_directory'),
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
};

export default api;
