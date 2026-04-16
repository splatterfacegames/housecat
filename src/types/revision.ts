/**
 * Revision History Types
 *
 * Types for tracking segment revision history and diffs.
 */

/** Source type indicating how a revision was created */
export type RevisionSourceType = 'human' | 'mt' | 'tm' | 'refinement' | 'propagation';

/** A single revision entry for a segment */
export interface SegmentRevision {
  /** Unique revision ID */
  id: string;
  /** ID of the segment this revision belongs to */
  segmentId: string;
  /** Version number (1, 2, 3, ...) */
  version: number;
  /** The target text at this revision */
  targetText: string;
  /** How this revision was created */
  sourceType: RevisionSourceType;
  /** Character card ID if MT was used with a character card */
  characterCardId?: string;
  /** Character card name for display */
  characterCardName?: string;
  /** Prompt ID if a specific prompt was used */
  promptId?: string;
  /** Optional notes about this revision */
  notes?: string;
  /** When this revision was created */
  createdAt: string;
  /** Who created this revision (user or system) */
  createdBy?: string;
}

/** Diff result comparing two revisions */
export interface RevisionDiff {
  /** Text segments that were added */
  additions: string[];
  /** Text segments that were deleted */
  deletions: string[];
  /** Unified diff format string */
  unified: string;
}
