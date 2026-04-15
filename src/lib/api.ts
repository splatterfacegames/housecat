/**
 * HTTP API Client for HouseCat Web
 *
 * Replaces Tauri IPC with HTTP calls to Express backend.
 */

import type {
  Project,
  ProjectStats,
  ImportResult,
  Segment,
  SegmentWithContext,
  SegmentStatus,
  TranslationMemory,
  TranslationUnit,
  TmMatch,
  Glossary,
  GlossaryEntry,
  AppSettings,
} from '../types';

const API_BASE = 'http://localhost:3001/api';

// Auth state
let authToken: string | null = localStorage.getItem('housecat_token');

export function setAuthToken(token: string | null) {
  authToken = token;
  if (token) {
    localStorage.setItem('housecat_token', token);
  } else {
    localStorage.removeItem('housecat_token');
  }
}

export function getAuthToken(): string | null {
  return authToken;
}

// HTTP helpers
async function request<T>(
  endpoint: string,
  options: RequestInit = {}
): Promise<T> {
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    ...(options.headers as Record<string, string>),
  };

  if (authToken) {
    headers['Authorization'] = `Bearer ${authToken}`;
  }

  const response = await fetch(`${API_BASE}${endpoint}`, {
    ...options,
    headers,
  });

  if (!response.ok) {
    const error = await response.json().catch(() => ({ error: 'Request failed' }));
    throw new Error(error.error || `HTTP ${response.status}`);
  }

  return response.json();
}

// =============================================================================
// Auth API
// =============================================================================

export const authApi = {
  register: async (
    email: string,
    password: string,
    name?: string
  ): Promise<{ token: string; user: { id: string; email: string; name?: string } }> => {
    const result = await request<{ token: string; user: any }>('/auth/register', {
      method: 'POST',
      body: JSON.stringify({ email, password, name }),
    });
    setAuthToken(result.token);
    return result;
  },

  login: async (
    email: string,
    password: string
  ): Promise<{ token: string; user: { id: string; email: string; name?: string } }> => {
    const result = await request<{ token: string; user: any }>('/auth/login', {
      method: 'POST',
      body: JSON.stringify({ email, password }),
    });
    setAuthToken(result.token);
    return result;
  },

  logout: () => {
    setAuthToken(null);
  },

  getCurrentUser: (): Promise<{ id: string; email: string; name?: string }> =>
    request('/auth/me'),
};

// =============================================================================
// Project Commands
// =============================================================================

export const projectApi = {
  create: (
    name: string,
    sourceLang: string,
    targetLang: string,
    path?: string
  ): Promise<Project> =>
    request('/projects', {
      method: 'POST',
      body: JSON.stringify({
        name,
        source_lang: sourceLang,
        target_lang: targetLang,
        path,
      }),
    }),

  get: (id: string): Promise<Project | null> =>
    request(`/projects/${id}`).catch(() => null),

  list: (): Promise<Project[]> =>
    request('/projects'),

  update: (project: Partial<Project> & { id: string }): Promise<Project> =>
    request(`/projects/${project.id}`, {
      method: 'PUT',
      body: JSON.stringify(project),
    }),

  delete: (id: string): Promise<void> =>
    request(`/projects/${id}`, { method: 'DELETE' }),

  getStats: (id: string): Promise<ProjectStats> =>
    request(`/projects/${id}`).then((p: any) => p.stats),

  importFile: (
    projectId: string,
    content: string,
    filename: string,
    format?: string
  ): Promise<ImportResult> =>
    request(`/projects/${projectId}/import`, {
      method: 'POST',
      body: JSON.stringify({ content, filename, format }),
    }),

  getFiles: (projectId: string): Promise<any[]> =>
    request(`/projects/${projectId}/files`),
};

// =============================================================================
// Segment Commands
// =============================================================================

export const segmentApi = {
  get: (id: string): Promise<Segment | null> =>
    request(`/segments/${id}`).catch(() => null),

  listByFile: (fileId: string): Promise<Segment[]> =>
    request(`/segments/file/${fileId}`),

  listByProject: (projectId: string): Promise<Segment[]> =>
    request(`/segments/project/${projectId}`),

  updateTarget: (
    id: string,
    target: string,
    status: SegmentStatus
  ): Promise<Segment> =>
    request(`/segments/${id}/target`, {
      method: 'PUT',
      body: JSON.stringify({ target, status }),
    }),

  confirm: (id: string): Promise<void> =>
    request(`/segments/${id}/confirm`, { method: 'POST' }),

  lock: (id: string, locked: boolean): Promise<void> =>
    request(`/segments/${id}/lock`, {
      method: 'PUT',
      body: JSON.stringify({ locked }),
    }),

  getWithContext: (id: string): Promise<SegmentWithContext> =>
    request(`/segments/${id}/context`),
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
    request('/tm', {
      method: 'POST',
      body: JSON.stringify({
        name,
        source_lang: sourceLang,
        target_lang: targetLang,
        tm_type: tmType,
      }),
    }),

  get: (id: string): Promise<TranslationMemory | null> =>
    request(`/tm/${id}`).catch(() => null),

  list: (): Promise<TranslationMemory[]> =>
    request('/tm'),

  delete: (id: string): Promise<void> =>
    request(`/tm/${id}`, { method: 'DELETE' }),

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
    request('/tm/matches', {
      method: 'POST',
      body: JSON.stringify({
        source_text: sourceText,
        source_lang: sourceLang,
        target_lang: targetLang,
        tm_ids: tmIds,
        project_id: projectId,
        preceding_source: precedingSource,
        following_source: followingSource,
        fuzzy_threshold: fuzzyThreshold,
      }),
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
    request(`/tm/${tmId}/units`, {
      method: 'POST',
      body: JSON.stringify({
        source,
        target,
        source_lang: sourceLang,
        target_lang: targetLang,
        context_prev: contextPrev,
        context_next: contextNext,
      }),
    }),

  concordanceSearch: (
    query: string,
    sourceLang: string,
    targetLang: string,
    tmIds: string[],
    limit?: number
  ): Promise<TranslationUnit[]> =>
    request('/tm/concordance', {
      method: 'POST',
      body: JSON.stringify({
        query,
        source_lang: sourceLang,
        target_lang: targetLang,
        tm_ids: tmIds,
        limit,
      }),
    }),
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
    request('/glossaries', {
      method: 'POST',
      body: JSON.stringify({
        name,
        source_lang: sourceLang,
        target_lang: targetLang,
      }),
    }),

  get: (id: string): Promise<Glossary | null> =>
    request(`/glossaries/${id}`).catch(() => null),

  list: (): Promise<Glossary[]> =>
    request('/glossaries'),

  delete: (id: string): Promise<void> =>
    request(`/glossaries/${id}`, { method: 'DELETE' }),

  addEntry: (
    glossaryId: string,
    sourceTerm: string,
    targetTerm: string
  ): Promise<GlossaryEntry> =>
    request(`/glossaries/${glossaryId}/entries`, {
      method: 'POST',
      body: JSON.stringify({
        source_term: sourceTerm,
        target_term: targetTerm,
      }),
    }),

  listEntries: (glossaryId: string): Promise<GlossaryEntry[]> =>
    request(`/glossaries/${glossaryId}/entries`),

  updateEntry: (entry: GlossaryEntry): Promise<GlossaryEntry> =>
    request(`/glossaries/entries/${entry.id}`, {
      method: 'PUT',
      body: JSON.stringify(entry),
    }),

  deleteEntry: (id: string): Promise<void> =>
    request(`/glossaries/entries/${id}`, { method: 'DELETE' }),

  findMatchingTerms: (
    text: string,
    glossaryIds: string[]
  ): Promise<GlossaryEntry[]> =>
    request('/glossaries/match', {
      method: 'POST',
      body: JSON.stringify({
        text,
        glossary_ids: glossaryIds,
      }),
    }),
};

// =============================================================================
// Settings Commands (stubbed for web - stored in localStorage)
// =============================================================================

const DEFAULT_SETTINGS: AppSettings = {
  theme: 'system',
  language: 'en',
  font_size: 14,
  auto_save: true,
  auto_save_interval: 30,
  default_source_lang: 'en',
  default_target_lang: 'ja',
  keyboard_shortcuts: {},
  mt_settings: {
    enabled: false,
  },
};

export const settingsApi = {
  get: (): Promise<AppSettings> => {
    const stored = localStorage.getItem('housecat_settings');
    return Promise.resolve(stored ? JSON.parse(stored) : DEFAULT_SETTINGS);
  },

  save: (settings: AppSettings): Promise<void> => {
    localStorage.setItem('housecat_settings', JSON.stringify(settings));
    return Promise.resolve();
  },

  getDataDirectory: (): Promise<string> =>
    Promise.resolve('/data'),
};

// =============================================================================
// Stubbed APIs (Not needed for web or to be implemented later)
// =============================================================================

export const gitApi = {
  init: () => Promise.resolve(),
  isRepo: () => Promise.resolve(false),
  createCheckpoint: () => Promise.resolve(''),
  getHistory: () => Promise.resolve([]),
  getCommitGraph: () => Promise.resolve({ commits: [], branches: [] }),
  listBranches: () => Promise.resolve([]),
  currentBranch: () => Promise.resolve('main'),
  createBranch: () => Promise.resolve(),
  switchBranch: () => Promise.resolve(),
  mergeBranch: () => Promise.resolve(''),
  deleteBranch: () => Promise.resolve(),
  rollbackTo: () => Promise.resolve(),
  compare: () => Promise.resolve({ changes: [] }),
  hasChanges: () => Promise.resolve(false),
};

export const fileApi = {
  import: (projectId: string, filePath: string): Promise<ImportResult> =>
    Promise.reject(new Error('Use projectApi.importFile for web')),
  export: () => Promise.resolve(),
  importTmx: () => Promise.resolve(0),
  exportTmx: () => Promise.resolve(),
};

export const mtApi = {
  translateWithDeepL: () => Promise.resolve({ text: '', provider: 'deepl' }),
  translateWithOpenAI: () => Promise.resolve({ text: '', provider: 'openai' }),
  translateWithOllama: () => Promise.resolve({ text: '', provider: 'ollama' }),
  testDeepLConnection: () => Promise.resolve(false),
  testOpenAIConnection: () => Promise.resolve(false),
  testOllamaConnection: () => Promise.resolve(false),
};

export const qaApi = {
  runCheck: () => Promise.resolve({ issues: [], passed: true }),
  runBatch: () => Promise.resolve({ results: [], total_issues: 0 }),
  getDefaultProfile: () => Promise.resolve({
    id: 'default',
    name: 'Default',
    checks: [],
  }),
};

// =============================================================================
// Unified API Export
// =============================================================================

export const api = {
  auth: authApi,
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
