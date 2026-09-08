// QA (Quality Assurance) types
//
// These mirror `crates/housecat-core/src/models/qa.rs` — the backend serializes its structs
// verbatim over IPC, so field names and enum spellings must match exactly.

export interface QaProfile {
  name: string;
  rules: QaRule[];
  auto_check: boolean;
  block_on_error: boolean;
  block_on_warning: boolean;
}

export interface QaRule {
  id: string;
  name: string;
  category: QaCategory;
  severity: QaSeverity;
  enabled: boolean;
  settings: QaRuleSettings;
}

export interface QaRuleSettings {
  max_length?: number | null;
  min_length?: number | null;
  max_length_ratio?: number | null;
  pattern?: string | null;
  pattern_description?: string | null;
  check_number_format?: boolean | null;
  punctuation_pairs?: [string, string][] | null;
  ignore_patterns?: string[];
  case_sensitive?: boolean | null;
}

export type QaCategory =
  | 'consistency'
  | 'terminology'
  | 'formatting'
  | 'punctuation'
  | 'tags'
  | 'spelling'
  | 'length'
  | 'completeness'
  | 'custom_pattern';

export type QaSeverity = 'note' | 'warning' | 'error';

export interface QaResult {
  segment_id: string;
  issues: QaIssue[];
  passed: boolean;
  max_severity?: QaSeverity | null;
}

export interface QaIssue {
  rule_id: string;
  rule_name: string;
  category: QaCategory;
  severity: QaSeverity;
  message: string;
  source_span?: TextSpan | null;
  target_span?: TextSpan | null;
  suggestion?: string | null;
  auto_fixable: boolean;
}

export interface TextSpan {
  start: number;
  end: number;
}

export interface BatchQaResult {
  total_segments: number;
  segments_with_errors: number;
  segments_with_warnings: number;
  segments_passed: number;
  results: QaResult[];
  category_summary: Record<string, number>;
}
