import type { Segment, SegmentStatus } from '../types/segment';

/**
 * A segment counts as untranslated while it has no target text. The backend has
 * no dedicated "untranslated" status; such segments stay in `draft`.
 */
export function isUntranslated(segment: Pick<Segment, 'target'>): boolean {
  return !segment.target || segment.target.trim() === '';
}

/** Status to store for a target that was just emptied. */
export const EMPTY_TARGET_STATUS: SegmentStatus = 'draft';
