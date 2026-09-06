import type { BatchQaResult, NativeBatchQaResult, NativeQaResult, QaResult } from '../types/qa';

/** Adapt Rust's QA wire format once, for both the panel and batch dialog. */
export function fromNativeQaResult(result: NativeQaResult): QaResult {
  return {
    segment_id: result.segment_id,
    passed: result.passed,
    issues: result.issues.map(issue => ({
      rule_type: issue.rule_id,
      severity: issue.severity === 'note' ? 'info' : issue.severity,
      message: issue.message,
      ...(issue.source_span ? { source_highlight: issue.source_span } : {}),
      ...(issue.target_span ? { target_highlight: issue.target_span } : {}),
      ...(issue.suggestion !== null ? { suggestion: issue.suggestion } : {}),
    })),
  };
}

export function fromNativeBatchQaResult(result: NativeBatchQaResult): BatchQaResult {
  const results = result.results.map(fromNativeQaResult);
  const issues = results.flatMap(segment => segment.issues);
  return {
    total_segments: result.total_segments,
    segments_with_issues: results.filter(segment => segment.issues.length > 0).length,
    total_errors: issues.filter(issue => issue.severity === 'error').length,
    total_warnings: issues.filter(issue => issue.severity === 'warning').length,
    total_info: issues.filter(issue => issue.severity === 'info').length,
    results,
  };
}
