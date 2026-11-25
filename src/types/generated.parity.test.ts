/**
 * Parity between the ts-rs-generated wire types (`./generated`) and the
 * hand-written types the app consumes. The generated side is authoritative
 * for what the backend serializes:
 *
 * - `WireFits<gen.X, X>` fails typecheck when the frontend type declares a
 *   field or enum value Rust never emits (the defect class this guards).
 * - `Equal<keyof gen.X, keyof X>` fails when either side gains or loses a key.
 * - `recordKeys`/`unionMembers` re-check the same surface at test-run time so
 *   `npm test` catches a regenerated binding even without `tsc`.
 *
 * Regenerate after changing a Rust model: `npm run types:generate`.
 */
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import type * as gen from './generated';
import type { BatchQaResult, QaCategory, QaIssue, QaResult, QaSeverity, TextSpan } from './qa';
import type { AppSettings } from './settings';
import type {
  AttributionSource,
  MatchInfo,
  MatchType,
  NoteType,
  PhaseSource,
  Segment,
  SegmentMetadata,
  SegmentNote,
  SegmentStatus,
} from './segment';

type Assert<T extends true> = T;
/** Structural equality in both directions (exact for string unions). */
type Equal<A, B> = [A] extends [B] ? ([B] extends [A] ? true : never) : never;
type EqualKeys<A, B> = Equal<keyof A, keyof B>;
/** Every value the wire can produce is representable by the hand-written type. */
type WireFits<Wire, Local> = [Wire] extends [Local] ? true : never;

// --- Segment family --------------------------------------------------------
export type _Segment = Assert<WireFits<gen.Segment, Segment>>;
export type _SegmentKeys = Assert<EqualKeys<gen.Segment, Segment>>;
export type _SegmentMetadata = Assert<WireFits<gen.SegmentMetadata, SegmentMetadata>>;
export type _SegmentMetadataKeys = Assert<EqualKeys<gen.SegmentMetadata, SegmentMetadata>>;
export type _SegmentNote = Assert<WireFits<gen.SegmentNote, SegmentNote>>;
export type _SegmentNoteKeys = Assert<EqualKeys<gen.SegmentNote, SegmentNote>>;
export type _MatchInfo = Assert<WireFits<gen.MatchInfo, MatchInfo>>;
export type _MatchInfoKeys = Assert<EqualKeys<gen.MatchInfo, MatchInfo>>;
export type _SegmentStatus = Assert<Equal<gen.SegmentStatus, SegmentStatus>>;
export type _MatchType = Assert<Equal<gen.MatchType, MatchType>>;
export type _NoteType = Assert<Equal<gen.NoteType, NoteType>>;
export type _AttributionSource = Assert<Equal<gen.AttributionSource, AttributionSource>>;
export type _PhaseSource = Assert<Equal<gen.PhaseSource, PhaseSource>>;

// --- QA report family ------------------------------------------------------
export type _QaResult = Assert<WireFits<gen.QaResult, QaResult>>;
export type _QaResultKeys = Assert<EqualKeys<gen.QaResult, QaResult>>;
export type _QaIssue = Assert<WireFits<gen.QaIssue, QaIssue>>;
export type _QaIssueKeys = Assert<EqualKeys<gen.QaIssue, QaIssue>>;
export type _TextSpan = Assert<WireFits<gen.TextSpan, TextSpan>>;
export type _TextSpanKeys = Assert<EqualKeys<gen.TextSpan, TextSpan>>;
export type _BatchQaResult = Assert<WireFits<gen.BatchQaResult, BatchQaResult>>;
export type _BatchQaResultKeys = Assert<EqualKeys<gen.BatchQaResult, BatchQaResult>>;
export type _QaCategory = Assert<Equal<gen.QaCategory, QaCategory>>;
export type _QaSeverity = Assert<Equal<gen.QaSeverity, QaSeverity>>;

// --- AppSettings -----------------------------------------------------------
// `theme` is intentionally narrowed to `Theme`: the settings payload is only
// ever written by this UI, so the wire's `string` is constrained on save.
export type _AppSettingsKeys = Assert<EqualKeys<gen.AppSettings, AppSettings>>;
export type _AppSettingsFits = Assert<WireFits<Omit<gen.AppSettings, 'theme'>, Omit<AppSettings, 'theme'>>>;
export type _AppSettingsThemeNarrowed = Assert<WireFits<AppSettings['theme'], gen.AppSettings['theme']>>;

// --- Runtime mirror of the type-level checks -------------------------------
const GENERATED_DIR = path.resolve(__dirname, 'generated');

const scrub = (source: string): string =>
  source
    .replace(/\/\*[\s\S]*?\*\//g, ' ')
    .replace(/\/\/[^\n]*/g, ' ')
    .replace(/^import[^\n]*$/gm, ' ');

/** Top-level keys of a generated `type X = { ... }` record binding. */
const recordKeys = (name: string): string[] => {
  const body = scrub(readFileSync(path.join(GENERATED_DIR, `${name}.ts`), 'utf8'));
  const open = body.indexOf('{');
  const keys: string[] = [];
  let depth = 0;
  for (let i = open; i >= 0 && i < body.length; i += 1) {
    const ch = body[i];
    if (ch === '{') {
      depth += 1;
    } else if (ch === '}') {
      if (--depth === 0) break;
    } else if (depth === 1) {
      const key = body.slice(i).match(/^([A-Za-z_$][\w$]*)\s*:/);
      if (key) {
        keys.push(key[1]!);
        i += key[0].length - 1;
      }
    }
  }
  return keys.sort();
};

/** Members of a generated `type X = "a" | "b"` union binding. */
const unionMembers = (name: string): string[] =>
  [...scrub(readFileSync(path.join(GENERATED_DIR, `${name}.ts`), 'utf8')).matchAll(/"([^"]+)"/g)]
    .map(member => member[1]!)
    .sort();

const expectedRecordKeys: Record<string, string[]> = {
  AppSettings: [
    'allow_translation_equal_source', 'auto_save', 'auto_save_interval', 'editor_font_family',
    'font_size', 'go_to_next_untranslated_after_confirm', 'insert_source_on_empty', 'language',
    'ollama_endpoint', 'openai_compatible_endpoint', 'openai_compatible_model', 'show_bidi_chars', 'show_non_breaking_spaces', 'show_paragraph_markers', 'show_source_preview',
    'show_target_preview', 'show_whitespace', 'source_font_family', 'source_font_size',
    'target_font_family', 'target_font_size', 'theme',
  ],
  BatchQaResult: [
    'category_summary', 'results', 'segments_passed', 'segments_with_errors',
    'segments_with_warnings', 'total_segments',
  ],
  MatchInfo: ['from_client_tm', 'match_percentage', 'match_type', 'original_source', 'tm_id', 'tu_id'],
  QaIssue: [
    'auto_fixable', 'category', 'message', 'rule_id', 'rule_name', 'severity', 'source_span',
    'suggestion', 'target_span',
  ],
  QaResult: ['issues', 'max_severity', 'passed', 'segment_id'],
  Segment: [
    'created_at', 'file_id', 'id', 'locked', 'match_info', 'metadata', 'modified_at', 'modified_by',
    'notes', 'phase_id', 'phase_source', 'project_id', 'revision', 'segment_number', 'source',
    'speaker_id', 'speaker_raw', 'speaker_source', 'staged', 'status', 'target', 'target_present',
  ],
  SegmentMetadata: [
    'context_group', 'max_length', 'original_id', 'properties', 'resname', 'size_unit',
    'state_qualifier',
  ],
  SegmentNote: ['author', 'content', 'created_at', 'id', 'note_type'],
  TextSpan: ['end', 'start'],
};

const expectedUnionMembers: Record<string, string[]> = {
  AttributionSource: ['alias', 'manual', 'parser'],
  MatchType: ['context_101', 'context_102', 'exact', 'exact_out_of_voice', 'fuzzy', 'mt', 'none'],
  NoteType: ['comment', 'context', 'instruction', 'warning'],
  PhaseSource: ['boundary', 'default', 'manual'],
  QaCategory: [
    'completeness', 'consistency', 'custom_pattern', 'formatting', 'length', 'punctuation',
    'spelling', 'tags', 'terminology',
  ],
  QaSeverity: ['error', 'note', 'warning'],
  SegmentStatus: ['approved', 'draft', 'rejected', 'reviewed', 'translated'],
};

describe('generated Rust wire types', () => {
  it.each(Object.entries(expectedRecordKeys))('%s emits exactly the keys the frontend consumes', (name, keys) => {
    expect(recordKeys(name)).toEqual(keys);
  });

  it.each(Object.entries(expectedUnionMembers))('%s emits exactly the members the frontend consumes', (name, members) => {
    expect(unionMembers(name)).toEqual(members);
  });
});
