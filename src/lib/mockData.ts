/**
 * Mock Data for Browser Mode
 *
 * Provides realistic mock data for testing the UI without Tauri backend.
 */

import type {
  Project,
  ProjectStats,
  DetailedProjectStats,
  ProjectSettings,
  Segment,
  SegmentStatus,
  SegmentMetadata,
  TranslationMemory,
  TranslationUnit,
  TmMatch,
  TuMetadata,
  Glossary,
  GlossaryEntry,
  CommitInfo,
  CommitGraph,
  GraphNode,
  BranchInfo,
  VersionDiff,
  QaResult,
  QaProfile,
  QaRule,
  BatchQaResult,
  AppSettings,
  CharacterCard,
  SpeakerMapping,
} from '../types';
import { emptyCardData } from '../types';

// =============================================================================
// Helper Functions
// =============================================================================

const generateId = () => Math.random().toString(36).substring(2, 15);
const now = () => new Date().toISOString();

// =============================================================================
// Default Project Settings
// =============================================================================

const defaultProjectSettings: ProjectSettings = {
  tm_ids: ['tm-1', 'tm-2'],
  glossary_ids: ['gloss-1'],
  mt_enabled: true,
  mt_provider: 'deepl',
  auto_propagate: true,
  match_threshold: 75,
};

// =============================================================================
// Default Segment Metadata
// =============================================================================

const defaultMetadata: SegmentMetadata = {
  original_id: null,
  context_group: null,
  resname: null,
  max_length: null,
  size_unit: null,
  state_qualifier: null,
  properties: {},
};

// =============================================================================
// Mock Projects
// =============================================================================

export const mockProjects: Project[] = [
  {
    id: 'proj-1',
    name: 'Android App Localization',
    source_lang: 'en',
    target_lang: 'de',
    path: 'C:\\Projects\\android-app',
    created_at: '2024-01-15T10:30:00Z',
    modified_at: '2024-03-20T14:45:00Z',
    stats: {
      total_segments: 150,
      translated_segments: 120,
      reviewed_segments: 50,
      approved_segments: 85,
      total_words: 2450,
      translated_words: 1960,
    },
    settings: defaultProjectSettings,
  },
  {
    id: 'proj-2',
    name: 'Website Translation',
    source_lang: 'en',
    target_lang: 'fr',
    path: 'C:\\Projects\\website',
    created_at: '2024-02-01T09:00:00Z',
    modified_at: '2024-03-18T16:20:00Z',
    stats: {
      total_segments: 75,
      translated_segments: 75,
      reviewed_segments: 40,
      approved_segments: 60,
      total_words: 1200,
      translated_words: 1200,
    },
    settings: defaultProjectSettings,
  },
  {
    id: 'proj-3',
    name: 'Software Manual',
    source_lang: 'en',
    target_lang: 'ja',
    path: 'C:\\Projects\\manual',
    created_at: '2024-03-01T11:15:00Z',
    modified_at: '2024-03-19T10:00:00Z',
    stats: {
      total_segments: 320,
      translated_segments: 180,
      reviewed_segments: 80,
      approved_segments: 100,
      total_words: 8500,
      translated_words: 4500,
    },
    settings: defaultProjectSettings,
  },
];

// =============================================================================
// Mock Segments
// =============================================================================

type SegmentSeed = Omit<
  Segment,
  'match_info' | 'modified_by' | 'metadata' | 'revision' | 'speaker_raw' | 'speaker_id' | 'speaker_source' | 'phase_id' | 'phase_source'
> & { metadata: Partial<SegmentMetadata> };

const rawMockSegments: SegmentSeed[] = [
  {
    id: 'seg-1',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 0,
    source: 'Welcome to the application',
    target: 'Willkommen in der Anwendung',
    target_present: true,
    status: 'approved' as SegmentStatus,
    locked: false,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'seg-2',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 1,
    source: 'Please enter your username and password',
    target: 'Bitte geben Sie Ihren Benutzernamen und Ihr Passwort ein',
    target_present: true,
    status: 'translated' as SegmentStatus,
    locked: false,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'seg-3',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 2,
    source: 'Login',
    target: 'Anmelden',
    target_present: true,
    status: 'approved' as SegmentStatus,
    locked: true,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'seg-4',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 3,
    source: 'Forgot your password?',
    target: 'Passwort vergessen?',
    target_present: true,
    status: 'draft' as SegmentStatus,
    locked: false,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'seg-5',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 4,
    source: 'Create a new account',
    target: '',
    target_present: false,
    status: 'draft' as SegmentStatus,
    locked: false,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'seg-6',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 5,
    source: 'Settings',
    target: 'Einstellungen',
    target_present: true,
    status: 'translated' as SegmentStatus,
    locked: false,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'seg-7',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 6,
    source: 'Help & Support',
    target: '',
    target_present: false,
    status: 'draft' as SegmentStatus,
    locked: false,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'seg-8',
    file_id: 'file-1',
    project_id: 'proj-1',
    segment_number: 7,
    source: 'Contact us for assistance',
    target: 'Kontaktieren Sie uns für Unterstützung',
    target_present: true,
    status: 'translated' as SegmentStatus,
    locked: false,
    staged: false,
    metadata: defaultMetadata,
    notes: [],
    created_at: now(),
    modified_at: now(),
  },
] ;

export const mockSegments: Segment[] = rawMockSegments.map(segment => ({
  ...segment,
  match_info: null,
  metadata: { ...defaultMetadata, ...segment.metadata },
  modified_by: null,
  // Unedited, and unattributed as every segment is until a speaker resolves.
  revision: 0,
  speaker_raw: null,
  speaker_id: null,
  speaker_source: null,
  phase_id: null,
  phase_source: null,
}));

// =============================================================================
// Mock Files
// =============================================================================

export const mockFiles = [
  {
    id: 'file-1',
    project_id: 'proj-1',
    filename: 'strings.xml',
    relative_path: 'res/values/strings.xml',
    format: 'xml' as const,
    imported_at: now(),
    modified_at: now(),
    stats: {
      total_segments: 8,
      translated_segments: 6,
      total_words: 45,
      translated_words: 38,
    },
  },
  {
    id: 'file-2',
    project_id: 'proj-1',
    filename: 'arrays.xml',
    relative_path: 'res/values/arrays.xml',
    format: 'xml' as const,
    imported_at: now(),
    modified_at: now(),
    stats: {
      total_segments: 12,
      translated_segments: 10,
      total_words: 65,
      translated_words: 55,
    },
  },
];

// =============================================================================
// Mock Translation Memories
// =============================================================================

const defaultTuMetadata: TuMetadata = {
  properties: {},
};

export const mockTMs: TranslationMemory[] = [
  {
    id: 'tm-1',
    name: 'Master TM (EN-DE)',
    source_lang: 'en',
    target_lang: 'de',
    tm_type: 'master',
    entry_count: 15420,
    created_at: '2023-01-01T00:00:00Z',
    modified_at: now(),
  },
  {
    id: 'tm-2',
    name: 'Android Project TM',
    source_lang: 'en',
    target_lang: 'de',
    tm_type: 'project',
    entry_count: 856,
    created_at: '2024-01-15T10:30:00Z',
    modified_at: now(),
  },
];

const mockTu1: TranslationUnit = {
  id: 'tu-1',
  tm_id: 'tm-1',
  source_lang: 'en',
  target_lang: 'de',
  source: 'Welcome to the application',
  target: 'Willkommen in der Anwendung',
  source_normalized: 'welcome to the application',
  source_hash: 'abc123',
  metadata: defaultTuMetadata,
  created_at: '2023-06-15T10:00:00Z',
  modified_at: '2023-06-15T10:00:00Z',
  use_count: 5,
};

const mockTu2: TranslationUnit = {
  id: 'tu-2',
  tm_id: 'tm-1',
  source_lang: 'en',
  target_lang: 'de',
  source: 'Welcome to our website',
  target: 'Willkommen auf unserer Website',
  source_normalized: 'welcome to our website',
  source_hash: 'def456',
  metadata: defaultTuMetadata,
  created_at: '2023-08-20T14:30:00Z',
  modified_at: '2023-08-20T14:30:00Z',
  use_count: 3,
};

const mockTu3: TranslationUnit = {
  id: 'tu-3',
  tm_id: 'tm-2',
  source_lang: 'en',
  target_lang: 'de',
  source: 'Welcome to the app',
  target: 'Willkommen in der App',
  source_normalized: 'welcome to the app',
  source_hash: 'ghi789',
  metadata: defaultTuMetadata,
  created_at: '2024-02-10T09:15:00Z',
  modified_at: '2024-02-10T09:15:00Z',
  use_count: 2,
};

export const mockTmMatches: TmMatch[] = [
  {
    tu: mockTu1,
    match_type: 'exact',
    match_percentage: 100,
    from_project_tm: false,
    tm_source: 'master',
  },
  {
    tu: mockTu2,
    match_type: 'fuzzy',
    match_percentage: 85,
    from_project_tm: false,
    tm_source: 'master',
  },
  {
    tu: mockTu3,
    match_type: 'fuzzy',
    match_percentage: 92,
    from_project_tm: true,
    tm_source: 'project',
  },
];

// =============================================================================
// Mock Glossaries
// =============================================================================

export const mockGlossaries: Glossary[] = [
  {
    id: 'gloss-1',
    name: 'Software Terms (EN-DE)',
    source_lang: 'en',
    target_lang: 'de',
    entry_count: 245,
    created_at: '2023-06-01T00:00:00Z',
    modified_at: now(),
  },
  {
    id: 'gloss-2',
    name: 'UI Terms',
    source_lang: 'en',
    target_lang: 'de',
    entry_count: 89,
    created_at: '2024-01-01T00:00:00Z',
    modified_at: now(),
  },
];

export const mockGlossaryEntries: GlossaryEntry[] = [
  {
    id: 'entry-1',
    glossary_id: 'gloss-1',
    source_term: 'application',
    target_term: 'Anwendung',
    definition: 'A software program',
    notes: 'Do not translate as "App" in formal contexts',
    case_sensitive: false,
    match_type: 'exact',
    status: 'approved',
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'entry-2',
    glossary_id: 'gloss-1',
    source_term: 'settings',
    target_term: 'Einstellungen',
    definition: 'Configuration options',
    case_sensitive: false,
    match_type: 'exact',
    status: 'approved',
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'entry-3',
    glossary_id: 'gloss-1',
    source_term: 'password',
    target_term: 'Passwort',
    case_sensitive: false,
    match_type: 'exact',
    status: 'approved',
    created_at: now(),
    modified_at: now(),
  },
];

// =============================================================================
// Mock Git History
// =============================================================================

export const mockCommits: CommitInfo[] = [
  {
    id: 'abc123def456',
    short_id: 'abc123d',
    message: 'Translated login screen',
    author: 'translator@example.com',
    timestamp: '2024-03-20T14:45:00Z',
    parent_ids: ['def456ghi789'],
  },
  {
    id: 'def456ghi789',
    short_id: 'def456g',
    message: 'Initial import of strings.xml',
    author: 'translator@example.com',
    timestamp: '2024-03-19T10:00:00Z',
    parent_ids: ['ghi789jkl012'],
  },
  {
    id: 'ghi789jkl012',
    short_id: 'ghi789j',
    message: 'Project created',
    author: 'translator@example.com',
    timestamp: '2024-03-18T09:00:00Z',
    parent_ids: [],
  },
];

export const mockBranches: BranchInfo[] = [
  {
    name: 'main',
    is_current: true,
    commit_id: 'abc123def456',
    commit_message: 'Translated login screen',
    ahead: 0,
    behind: 0,
  },
  {
    name: 'review-v2',
    is_current: false,
    commit_id: 'xyz789abc123',
    commit_message: 'Review changes',
    ahead: 2,
    behind: 1,
  },
];

export const mockGraphNodes: GraphNode[] = mockCommits.map((commit, idx) => {
  const node: GraphNode = {
    commit,
    column: 0,
    colors: ['var(--hc-primary)'],
    is_merge: false,
    connections: idx < mockCommits.length - 1 ? [{ from_column: 0, to_column: 0, color: 'var(--hc-primary)' }] : [],
  };
  if (idx === 0) node.branch_name = 'main';
  return node;
});

export const mockCommitGraph: CommitGraph = {
  commits: mockGraphNodes,
  branches: mockBranches,
  current_branch: 'main',
};

// =============================================================================
// Mock QA Results
// =============================================================================

export const mockQaResult: QaResult = {
  segment_id: 'seg-1',
  issues: [],
  passed: true,
  max_severity: null,
};

export const mockBatchQaResult: BatchQaResult = {
  total_segments: 150,
  segments_with_errors: 2,
  segments_with_warnings: 3,
  segments_passed: 147,
  results: [],
  category_summary: {},
};

const defaultQaRules: QaRule[] = [
  {
    id: 'empty_target',
    name: 'Empty Translation',
    category: 'completeness',
    severity: 'error',
    enabled: true,
    settings: {},
  },
  {
    id: 'ending_punctuation',
    name: 'Ending Punctuation Mismatch',
    category: 'punctuation',
    severity: 'warning',
    enabled: true,
    settings: {},
  },
  {
    id: 'number_mismatch',
    name: 'Number Mismatch',
    category: 'formatting',
    severity: 'warning',
    enabled: true,
    settings: {},
  },
  {
    id: 'leading_trailing_spaces',
    name: 'Leading/Trailing Spaces',
    category: 'consistency',
    severity: 'warning',
    enabled: true,
    settings: {},
  },
  {
    id: 'missing_tags',
    name: 'Missing Tags',
    category: 'tags',
    severity: 'error',
    enabled: true,
    settings: {},
  },
];

export const mockQaProfile: QaProfile = {
  name: 'Default Profile',
  rules: defaultQaRules,
  auto_check: true,
  block_on_error: true,
  block_on_warning: false,
};

// =============================================================================
// Mock Settings
// =============================================================================

export const mockSettings: AppSettings = {
  theme: 'system',
  language: 'en',
  auto_save: true,
  auto_save_interval: 30,
  show_source_preview: true,
  show_target_preview: true,
  font_size: 14,
  editor_font_family: 'monospace',
  show_whitespace: false,
  show_non_breaking_spaces: false,
  show_bidi_chars: false,
  show_paragraph_markers: false,
  source_font_size: 14,
  target_font_size: 14,
  source_font_family: 'monospace',
  target_font_family: 'monospace',
  go_to_next_untranslated_after_confirm: true,
  insert_source_on_empty: false,
  allow_translation_equal_source: true,
  ollama_endpoint: 'http://localhost:11434',
  openai_compatible_endpoint: '',
  openai_compatible_model: '',
};

// =============================================================================
// Mock Stats
// =============================================================================

export const mockProjectStats: ProjectStats = {
  total_segments: 150,
  translated_segments: 120,
  reviewed_segments: 50,
  approved_segments: 85,
  total_words: 2450,
  translated_words: 1960,
};

export const mockDetailedStats: DetailedProjectStats = {
  total_segments: 150,
  translated_segments: 120,
  reviewed_segments: 50,
  approved_segments: 85,
  locked_segments: 10,
  untranslated_segments: 30,
  total_source_words: 2450,
  translated_source_words: 1960,
  untranslated_source_words: 490,
  total_target_words: 2100,
  total_source_chars: 15000,
  total_target_chars: 14500,
  segment_progress: 80,
  word_progress: 80,
  exact_match_words: 500,
  fuzzy_match_words: 800,
  no_match_words: 660,
  mt_words: 0,
};

// =============================================================================
// Mock Version Diff
// =============================================================================

export const mockVersionDiff: VersionDiff = {
  from_ref: 'abc123',
  to_ref: 'def456',
  files: [],
  stats: {
    files_changed: 2,
    insertions: 15,
    deletions: 3,
  },
};

// =============================================================================
// In-Memory State for Browser Mode
// =============================================================================

class MockState {
  projects: Project[] = [...mockProjects];
  segments: Map<string, Segment[]> = new Map([['proj-1', [...mockSegments]]]);

  getProject(id: string): Project | undefined {
    return this.projects.find(p => p.id === id);
  }

  createProject(name: string, sourceLang: string, targetLang: string, path: string): Project {
    const project: Project = {
      id: generateId(),
      name,
      source_lang: sourceLang,
      target_lang: targetLang,
      path,
      created_at: now(),
      modified_at: now(),
      stats: {
        total_segments: 0,
        translated_segments: 0,
        reviewed_segments: 0,
        approved_segments: 0,
        total_words: 0,
        translated_words: 0,
      },
      settings: { ...defaultProjectSettings },
    };
    this.projects.push(project);
    this.segments.set(project.id, []);
    return project;
  }

  updateSegment(id: string, target: string, status: SegmentStatus): void {
    for (const [, segments] of this.segments) {
      const seg = segments.find(s => s.id === id);
      if (seg) {
        seg.target = target;
        seg.status = status;
        seg.modified_at = now();
        break;
      }
    }
  }

  getSegments(projectId: string): Segment[] {
    return this.segments.get(projectId) || [];
  }
}

export const mockState = new MockState();

// =============================================================================
// Mock Character Cards
// =============================================================================

export const mockCharacterCards: CharacterCard[] = [
  {
    id: 'card-1',
    project_id: 'proj-1',
    data: {
      ...emptyCardData('INES'),
      description: 'A harried museum guide who has given the same tour a thousand times.',
      personality: 'Dry, impatient, secretly fond of the exhibits.',
      scenario: 'Guiding a visitor through a museum minutes before closing.',
      mes_example: "{{char}}: We close in ten minutes. Ten. Not eleven.",
      tags: ['guide', 'deadpan'],
    },
    avatar_path: null,
    revision: 2,
    created_at: now(),
    modified_at: now(),
  },
  {
    id: 'card-2',
    project_id: 'proj-1',
    data: {
      ...emptyCardData('NARRATOR'),
      description: 'The voice describing the rooms and objects.',
      personality: 'Neutral, precise, never speaks in the first person.',
    },
    avatar_path: null,
    revision: 1,
    created_at: now(),
    modified_at: now(),
  },
];

export const mockSpeakers: SpeakerMapping[] = [
  { project_id: 'proj-1', speaker: 'NARRATOR', card_id: 'card-2', segment_count: 128 },
  { project_id: 'proj-1', speaker: 'INES', card_id: 'card-1', segment_count: 64 },
  { project_id: 'proj-1', speaker: 'GUARD', card_id: null, segment_count: 12 },
];
