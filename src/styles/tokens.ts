/**
 * Design Tokens
 * 
 * Centralized design system tokens for HouseCat.
 * These tokens mirror the CSS custom properties and can be used
 * programmatically in TypeScript components.
 */

// =============================================================================
// COLOR TOKENS
// =============================================================================

/**
 * Primary brand colors (Google Blue)
 */
export const colors = {
  // Primary - Google Blue
  primary: {
    DEFAULT: '#1A73E8',
    dark: '#1557B0',
    light: '#4285F4',
    container: '#D2E3FC',
    onPrimary: '#FFFFFF',
    onContainer: '#041E49',
  },

  // Secondary - Gold/Orange Accent
  secondary: {
    DEFAULT: '#E37400',
    dark: '#B45D00',
    light: '#FBBC04',
    container: '#FEF3E0',
    onSecondary: '#FFFFFF',
    onContainer: '#4A2800',
  },

  // Surface colors (backgrounds)
  surface: {
    DEFAULT: '#FFFFFF',
    dim: '#F1F3F4',
    containerLowest: '#FFFFFF',
    containerLow: '#F8F9FA',
    container: '#F1F3F4',
    containerHigh: '#E8EAED',
    containerHighest: '#DADCE0',
    onSurface: '#202124',
    onSurfaceVariant: '#5F6368',
  },

  // Outline colors (borders)
  outline: {
    DEFAULT: '#80868B',
    variant: '#DADCE0',
  },

  // Semantic colors
  error: {
    DEFAULT: '#D93025',
    light: '#EA4335',
    container: '#FCE8E6',
    onError: '#FFFFFF',
    onContainer: '#5C0011',
  },

  success: {
    DEFAULT: '#188038',
    light: '#34A853',
    container: '#E6F4EA',
    onSuccess: '#FFFFFF',
    onContainer: '#0A3520',
  },

  warning: {
    DEFAULT: '#F9AB00',
    light: '#FBBC04',
    container: '#FEF3E0',
    onWarning: '#000000',
    onContainer: '#4A2800',
  },

  info: {
    DEFAULT: '#1A73E8',
    light: '#4285F4',
    container: '#D2E3FC',
    onInfo: '#FFFFFF',
    onContainer: '#041E49',
  },
} as const;

/**
 * Segment status colors
 */
export const statusColors = {
  initial: '#80868B',      // Gray - untranslated
  draft: '#E37400',        // Orange - work in progress
  translated: '#188038',   // Green - translated
  reviewed: '#1A73E8',     // Blue - reviewed
  approved: '#188038',     // Green - approved
  locked: '#5F6368',       // Dark gray - locked
} as const;

/**
 * Match type colors
 */
export const matchColors = {
  exact: '#188038',        // 100% match
  context101: '#137333',   // 101% context match
  context102: '#0D5C2B',   // 102% context match
  fuzzyHigh: '#E37400',    // 90-99%
  fuzzyMid: '#B45D00',     // 80-89%
  fuzzyLow: '#8B4500',     // 70-79%
  mt: '#6750A4',           // Machine translation
  none: '#80868B',         // No match
} as const;

/**
 * TM source indicator colors
 */
export const tmSourceColors = {
  master: '#188038',       // Green - proprietary asset
  project: '#E37400',      // Orange - project/client TM
  client: '#E37400',       // Orange - client TM
  reference: '#5F6368',    // Gray - reference only
  mt: '#6750A4',           // Purple - machine translation
} as const;

// =============================================================================
// TYPOGRAPHY TOKENS
// =============================================================================

/**
 * Font families
 */
export const fontFamily = {
  sans: ['Inter', 'system-ui', '-apple-system', 'BlinkMacSystemFont', 'Segoe UI', 'Roboto', 'sans-serif'],
  mono: ['JetBrains Mono', 'Fira Code', 'SF Mono', 'Consolas', 'monospace'],
} as const;

/**
 * Font sizes with line heights
 */
export const fontSize = {
  '2xs': { size: '0.625rem', lineHeight: '0.75rem' },    // 10px
  xs: { size: '0.75rem', lineHeight: '1rem' },           // 12px
  sm: { size: '0.875rem', lineHeight: '1.25rem' },       // 14px
  base: { size: '1rem', lineHeight: '1.5rem' },          // 16px
  lg: { size: '1.125rem', lineHeight: '1.75rem' },       // 18px
  xl: { size: '1.25rem', lineHeight: '1.75rem' },        // 20px
  '2xl': { size: '1.5rem', lineHeight: '2rem' },         // 24px
  '3xl': { size: '1.875rem', lineHeight: '2.25rem' },    // 30px
} as const;

/**
 * Font weights
 */
export const fontWeight = {
  normal: 400,
  medium: 500,
  semibold: 600,
  bold: 700,
} as const;

// =============================================================================
// SPACING TOKENS
// =============================================================================

/**
 * Base spacing scale (in pixels, converted to rem in CSS)
 */
export const spacing = {
  0: '0',
  px: '1px',
  0.5: '0.125rem',   // 2px
  1: '0.25rem',      // 4px
  1.5: '0.375rem',   // 6px
  2: '0.5rem',       // 8px
  2.5: '0.625rem',   // 10px
  3: '0.75rem',      // 12px
  3.5: '0.875rem',   // 14px
  4: '1rem',         // 16px
  5: '1.25rem',      // 20px
  6: '1.5rem',       // 24px
  7: '1.75rem',      // 28px
  8: '2rem',         // 32px
  9: '2.25rem',      // 36px
  10: '2.5rem',      // 40px
  11: '2.75rem',     // 44px
  12: '3rem',        // 48px
  14: '3.5rem',      // 56px
  16: '4rem',        // 64px
  20: '5rem',        // 80px
  24: '6rem',        // 96px
  28: '7rem',        // 112px
  32: '8rem',        // 128px
  36: '9rem',        // 144px
  40: '10rem',       // 160px
  44: '11rem',       // 176px
  48: '12rem',       // 192px
  52: '13rem',       // 208px
  56: '14rem',       // 224px
  60: '15rem',       // 240px
  64: '16rem',       // 256px
  72: '18rem',       // 288px
  80: '20rem',       // 320px
  96: '24rem',       // 384px
} as const;

// =============================================================================
// BORDER TOKENS
// =============================================================================

/**
 * Border radius scale
 */
export const borderRadius = {
  none: '0',
  sm: '0.125rem',    // 2px
  DEFAULT: '0.25rem', // 4px
  md: '0.375rem',    // 6px
  lg: '0.5rem',      // 8px
  xl: '0.75rem',     // 12px
  '2xl': '1rem',     // 16px
  '3xl': '1.5rem',   // 24px
  full: '9999px',
} as const;

/**
 * Border width scale
 */
export const borderWidth = {
  0: '0',
  DEFAULT: '1px',
  2: '2px',
  4: '4px',
  8: '8px',
} as const;

// =============================================================================
// SHADOW TOKENS
// =============================================================================

/**
 * Box shadow scale
 */
export const boxShadow = {
  sm: '0 1px 2px 0 rgb(0 0 0 / 0.05)',
  DEFAULT: '0 1px 3px 0 rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1)',
  md: '0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)',
  lg: '0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1)',
  xl: '0 20px 25px -5px rgb(0 0 0 / 0.1), 0 8px 10px -6px rgb(0 0 0 / 0.1)',
  '2xl': '0 25px 50px -12px rgb(0 0 0 / 0.25)',
  inner: 'inset 0 2px 4px 0 rgb(0 0 0 / 0.05)',
  none: 'none',
} as const;

// =============================================================================
// ANIMATION TOKENS
// =============================================================================

/**
 * Transition duration scale
 */
export const transitionDuration = {
  75: '75ms',
  100: '100ms',
  150: '150ms',
  200: '200ms',
  300: '300ms',
  500: '500ms',
  700: '700ms',
  1000: '1000ms',
} as const;

/**
 * Easing functions
 */
export const transitionTimingFunction = {
  linear: 'linear',
  in: 'cubic-bezier(0.4, 0, 1, 1)',
  out: 'cubic-bezier(0, 0, 0.2, 1)',
  inOut: 'cubic-bezier(0.4, 0, 0.2, 1)',
} as const;

// =============================================================================
// Z-INDEX TOKENS
// =============================================================================

/**
 * Z-index scale
 */
export const zIndex = {
  0: 0,
  10: 10,
  20: 20,
  30: 30,
  40: 40,
  50: 50,
  dropdown: 100,
  sticky: 200,
  fixed: 300,
  modalBackdrop: 400,
  modal: 500,
  popover: 600,
  tooltip: 700,
  toast: 800,
} as const;

// =============================================================================
// COMPONENT-SPECIFIC TOKENS
// =============================================================================

/**
 * Panel dimensions
 */
export const panelDimensions = {
  sidebarWidth: '280px',
  sidebarCollapsedWidth: '64px',
  rightPanelWidth: '360px',
  headerHeight: '56px',
  statusBarHeight: '32px',
  segmentRowMinHeight: '64px',
} as const;

/**
 * Breakpoints
 */
export const breakpoints = {
  sm: '640px',
  md: '768px',
  lg: '1024px',
  xl: '1280px',
  '2xl': '1536px',
} as const;

// =============================================================================
// UTILITY FUNCTIONS
// =============================================================================

/**
 * Get status color by status name
 */
export function getStatusColor(status: keyof typeof statusColors): string {
  return statusColors[status] ?? statusColors.initial;
}

/**
 * Get match color by match percentage
 */
export function getMatchColor(percentage: number, matchType?: string): string {
  if (matchType === 'mt') return matchColors.mt;
  if (matchType === 'context_102' || percentage >= 102) return matchColors.context102;
  if (matchType === 'context_101' || percentage >= 101) return matchColors.context101;
  if (percentage >= 100) return matchColors.exact;
  if (percentage >= 90) return matchColors.fuzzyHigh;
  if (percentage >= 80) return matchColors.fuzzyMid;
  if (percentage >= 70) return matchColors.fuzzyLow;
  return matchColors.none;
}

/**
 * Get TM source color
 */
export function getTmSourceColor(source: keyof typeof tmSourceColors): string {
  return tmSourceColors[source] ?? tmSourceColors.master;
}

export default {
  colors,
  statusColors,
  matchColors,
  tmSourceColors,
  fontFamily,
  fontSize,
  fontWeight,
  spacing,
  borderRadius,
  borderWidth,
  boxShadow,
  transitionDuration,
  transitionTimingFunction,
  zIndex,
  panelDimensions,
  breakpoints,
  getStatusColor,
  getMatchColor,
  getTmSourceColor,
};
