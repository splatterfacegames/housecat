/**
 * Project Context Types
 *
 * Types for project-level context information used by translators and LLMs.
 */

/**
 * Project context information
 */
export interface ProjectContext {
  /** Project/game title */
  title: string;
  /** Brief description of the project */
  description: string;
  /** Genre (e.g., "RPG", "Visual Novel", "Action", "Comedy") */
  genre: string;
  /** Target audience description */
  targetAudience: string;
  /** Setting/world description (e.g., "Medieval fantasy", "Modern Japan", "Sci-fi") */
  setting: string;
  /** Tone and style guidelines */
  tone: string;
  /** Special terminology or in-world terms */
  terminologyNotes: string;
  /** Localization-specific guidelines */
  localizationNotes: string;
  /** Any additional context */
  additionalNotes: string;
  /** Last updated timestamp */
  updatedAt: string;
}

/**
 * Default empty project context
 */
export const DEFAULT_PROJECT_CONTEXT: ProjectContext = {
  title: '',
  description: '',
  genre: '',
  targetAudience: '',
  setting: '',
  tone: '',
  terminologyNotes: '',
  localizationNotes: '',
  additionalNotes: '',
  updatedAt: new Date().toISOString(),
};

/**
 * Genre suggestions for the dropdown
 */
export const GENRE_SUGGESTIONS = [
  'RPG',
  'Visual Novel',
  'Action',
  'Adventure',
  'Puzzle',
  'Simulation',
  'Strategy',
  'Horror',
  'Romance',
  'Comedy',
  'Drama',
  'Slice of Life',
  'Fantasy',
  'Sci-Fi',
  'Mystery',
  'Historical',
  'Sports',
  'Educational',
  'Other',
] as const;

/**
 * Target audience suggestions
 */
export const AUDIENCE_SUGGESTIONS = [
  'All Ages',
  'Everyone (E)',
  'Everyone 10+ (E10+)',
  'Teen (T)',
  'Mature 17+ (M)',
  'Adults Only (AO)',
  'General Audience',
  'Young Adult',
  'Adult',
] as const;
