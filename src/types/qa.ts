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
  rule_type: QaRuleType;
  severity: QaSeverity;
  message: string;
  source_highlight?: TextRange;
  target_highlight?: TextRange;
  suggestion?: string;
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
