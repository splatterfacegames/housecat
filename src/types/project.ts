// Project-related types

export interface Project {
  id: string;
  name: string;
  source_lang: string;
  target_lang: string;
  path: string;
  client_id?: string;
  created_at: string;
  modified_at: string;
  stats: ProjectStats;
  settings: ProjectSettings;
}

export interface ProjectStats {
  total_segments: number;
  translated_segments: number;
  reviewed_segments: number;
  approved_segments: number;
  total_words: number;
  translated_words: number;
}

export interface ProjectSettings {
  tm_ids: string[];
  glossary_ids: string[];
  mt_enabled: boolean;
  mt_provider?: string;
  qa_profile?: string;
  auto_propagate: boolean;
  match_threshold: number;
}

export interface ProjectFile {
  id: string;
  project_id: string;
  filename: string;
  format: FileFormat;
  relative_path: string;
  imported_at: string;
  modified_at: string;
  stats: FileStats;
}

export interface FileStats {
  total_segments: number;
  translated_segments: number;
  total_words: number;
  translated_words: number;
}

export type FileFormat =
  | 'xliff'
  | 'xliff2'
  | 'sdl_xliff'
  | 'tmx'
  | 'tbx'
  | 'docx'
  | 'xlsx'
  | 'pptx'
  | 'json'
  | 'yaml'
  | 'po'
  | 'srt'
  | 'vtt'
  | 'txt'
  | 'html'
  | 'xml'
  | 'markdown'
  | 'unknown';

export interface Client {
  id: string;
  name: string;
  email?: string;
  notes?: string;
  created_at: string;
}

export interface ImportResult {
  file_id: string;
  filename: string;
  segment_count: number;
  source_lang?: string;
  target_lang?: string;
}
