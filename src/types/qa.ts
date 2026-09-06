// QA (Quality Assurance) types

export interface QaProfile {
  name: string;
  rules: QaRule[];
}

export interface QaRule {
  rule_type: QaRuleType;
  enabled: boolean;
  severity: QaSeverity;
  options?: Record<string, unknown>;
}

export type QaRuleType =
  | 'empty_target'
  | 'empty_source'
  | 'target_same_as_source'
  | 'leading_whitespace'
  | 'trailing_whitespace'
  | 'double_spaces'
  | 'punctuation_mismatch'
  | 'number_mismatch'
  | 'tag_mismatch'
  | 'tag_order'
  | 'length_check'
  | 'glossary_compliance'
  | 'repeated_words'
  | 'capitalization'
  | 'spelling'
  | 'consistency';

export type QaSeverity = 'error' | 'warning' | 'info';

export interface QaResult {
  segment_id: string;
  issues: QaIssue[];
  passed: boolean;
}

export interface QaIssue {
  /** Rule IDs are extensible strings in the native QA engine. */
  rule_type: string;
  severity: QaSeverity;
  message: string;
  source_highlight?: TextRange;
  target_highlight?: TextRange;
  suggestion?: string;
}

/** Serialized Rust QA results (crates/housecat-core/src/models/qa.rs). */
export interface NativeQaIssue {
  rule_id: string;
  rule_name: string;
  category: string;
  severity: 'error' | 'warning' | 'note';
  message: string;
  source_span: TextRange | null;
  target_span: TextRange | null;
  suggestion: string | null;
  auto_fixable: boolean;
}

export interface NativeQaResult {
  segment_id: string;
  issues: NativeQaIssue[];
  passed: boolean;
  max_severity: NativeQaIssue['severity'] | null;
}

export interface NativeBatchQaResult {
  total_segments: number;
  segments_with_errors: number;
  segments_with_warnings: number;
  segments_passed: number;
  category_summary: Record<string, number>;
  results: NativeQaResult[];
}

export interface TextRange {
  start: number;
  end: number;
}

export interface BatchQaResult {
  total_segments: number;
  segments_with_issues: number;
  total_errors: number;
  total_warnings: number;
  total_info: number;
  results: QaResult[];
}
