// Git/Version Control types

/**
 * Information about a single commit
 */
export interface CommitInfo {
  id: string;
  short_id: string;
  message: string;
  author: string;
  timestamp: string; // RFC3339 format
  parent_ids: string[];
}

/**
 * Branch information for visualization
 */
export interface BranchInfo {
  name: string;
  is_current: boolean;
  commit_id: string;
  commit_message: string;
  ahead: number;
  behind: number;
}

/**
 * Commit graph for GitKraken-style visualization
 */
export interface CommitGraph {
  commits: GraphNode[];
  branches: BranchInfo[];
  current_branch: string;
}

/**
 * Node in commit graph with visualization data
 */
export interface GraphNode {
  commit: CommitInfo;
  column: number;
  colors: string[];
  branch_name?: string;
  is_merge: boolean;
  connections: Connection[];
}

/**
 * Connection between commits for drawing lines in the graph
 */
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

/**
 * Segment-level diff of one file between two refs (or the working tree),
 * from `git_get_file_diff`. Distinct from {@link FileDiff}: that type is a
 * line-diff entry inside a VersionDiff, this one carries bilingual segments.
 */
export interface SegmentFileDiff {
  path: string;
  filename: string;
  segments: SegmentDiffEntry[];
  total_changes: number;
  /** Unified text diff for formats without a bilingual parser. */
  raw_diff?: string | null;
}

export interface SegmentDiffEntry {
  index: number;
  original_id?: string;
  source: string;
  old_target: string;
  new_target: string;
  change_type: 'modified' | 'added' | 'deleted';
}

/**
 * Analysis of an untracked file extension
 */
export interface ExtensionAnalysis {
  extension: string;
  file_count: number;
  total_size: number;
  avg_size: number;
  recommend_lfs: boolean;
  reason: string;
}

/**
 * An untracked file detected in the git repository
 */
export interface UntrackedFile {
  /** Full absolute path */
  path: string;
  /** Path relative to repo root */
  relative_path: string;
  /** Filename only */
  filename: string;
  /** Detected file format */
  format: string;
  /** File size in bytes */
  size: number;
}

// =============================================================================
// Translation Commit Flow Types
// =============================================================================

/**
 * A segment change with diff information (for commit flow)
 */
export interface SegmentChange {
  /** Segment UUID */
  segment_id: string;
  /** File UUID */
  file_id: string;
  /** Filename for display */
  filename: string;
  /** Segment index within file */
  segment_index: number;
  /** Original ID from source file (e.g., XLIFF unit id) */
  original_id?: string;
  /** Source text */
  source: string;
  /** Target text in the file (before change) */
  old_target: string;
  /** Target text in the DB (after change) */
  new_target: string;
  /** Whether this change is staged for commit */
  staged: boolean;
}

/**
 * Summary of uncommitted translation changes
 */
export interface ChangeSummary {
  /** List of all changes */
  changes: SegmentChange[];
  /** Number of files with changes */
  files_changed: number;
  /** Number of segments with changes */
  segments_changed: number;
}
