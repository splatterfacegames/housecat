// Shared by the grid header and its rows. Compact ID cells put the label above
// two 32px controls; the status control also needs 32px. A 48px match cell fits
// 102% or an MT icon and label without reducing their font or icon sizes.
export const SEGMENT_GRID_COLUMNS = {
  compact: { id: 84, status: 32, match: 48, textPadding: 12 },
  wide: { id: 112, status: 48, match: 80, textPadding: 16 },
} as const;

export const COMPACT_SEGMENT_GRID_WIDTH = 700;
