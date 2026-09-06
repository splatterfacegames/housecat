import type { Segment, SegmentStatus } from '../types/segment';

/**
 * The backend has no stored "untranslated" status. Empty target text is the
 * source of truth even when an older row carries a later workflow status.
 */
export function isUntranslated(segment: Pick<Segment, 'target'>): boolean {
  return !segment.target || segment.target.trim() === '';
}

/** Status accepted by the backend when a target is cleared. */
export const EMPTY_TARGET_STATUS: SegmentStatus = 'draft';
