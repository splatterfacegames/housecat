// Git/Version Control types

export interface CommitInfo {
  id: string;
  short_id: string;
  message: string;
  author: string;
  timestamp: string;
  parent_ids: string[];
}

export interface BranchInfo {
  name: string;
  is_current: boolean;
  commit_id: string;
  commit_message: string;
  ahead: number;
  behind: number;
}

export interface CommitGraph {
  commits: GraphNode[];
  branches: BranchInfo[];
  current_branch: string;
}

export interface GraphNode {
  commit: CommitInfo;
  column: number;
  colors: string[];
  branch_name?: string;
  is_merge: boolean;
  connections: Connection[];
}

export interface Connection {
  from_column: number;
  to_column: number;
  color: string;
}

export interface VersionDiff {
  from_ref: string;
  to_ref: string;
  files: FileDiff[];
  stats: DiffStats;
}

export interface FileDiff {
  filename: string;
  status: FileStatus;
  additions: number;
  deletions: number;
  hunks: DiffHunk[];
}

export type FileStatus = 'added' | 'modified' | 'deleted' | 'renamed';

export interface DiffHunk {
  old_start: number;
  old_lines: number;
  new_start: number;
  new_lines: number;
  lines: DiffLine[];
}

export interface DiffLine {
  line_type: LineType;
  content: string;
  old_line_number?: number;
  new_line_number?: number;
}

export type LineType = 'context' | 'addition' | 'deletion';

export interface DiffStats {
  files_changed: number;
  insertions: number;
  deletions: number;
}

export type MergeResult = 
  | 'up_to_date'
  | 'fast_forward'
  | 'merged'
  | 'conflict';
