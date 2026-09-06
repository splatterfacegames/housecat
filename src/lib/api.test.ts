import { afterEach, describe, expect, it, vi } from 'vitest';
import { projectApi, segmentApi, qaApi } from './api';
import type { EditRequest, OperationMatchInfo, OperationNoteType } from '../types/operation';
import editWire from '../../tests/fixtures/edit-wire.json';

const tauriInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriInvoke }));

describe('IPC bindings', () => {
  it('adapts native QA issue names, note severity, and nullable highlight spans', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    tauriInvoke.mockResolvedValue({ segment_id: 's2', passed: true, max_severity: 'note', issues: [{ rule_id: 'custom_rule', rule_name: 'Custom rule', category: 'formatting', severity: 'note', message: 'Check this', source_span: null, target_span: { start: 0, end: 2 }, suggestion: null, auto_fixable: false }] });
    expect(await qaApi.runCheck('s2')).toEqual({ segment_id: 's2', passed: true, issues: [{ rule_type: 'custom_rule', severity: 'info', message: 'Check this', target_highlight: { start: 0, end: 2 } }] });
  });
  it('derives UI batch totals from native issues rather than incompatible native segment counters', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    const issue = { rule_id: 'empty_target', rule_name: 'Empty Translation', category: 'completeness', severity: 'error', message: 'Empty', source_span: null, target_span: null, suggestion: null, auto_fixable: false };
    tauriInvoke.mockResolvedValue({ total_segments: 3, segments_with_errors: 1, segments_with_warnings: 0, segments_passed: 2, category_summary: {}, results: [{ segment_id: 's2', passed: false, max_severity: 'error', issues: [issue, { ...issue, rule_id: 'whitespace', severity: 'warning' }, { ...issue, rule_id: 'hint', severity: 'note' }] }] });
    const result = await qaApi.runBatch('p1');
    expect(result).toEqual(expect.objectContaining({ total_segments: 3, segments_with_issues: 1, total_errors: 1, total_warnings: 1, total_info: 1 }));
    expect(result.results[0]?.issues.map(value => value.rule_type)).toEqual(['empty_target', 'whitespace', 'hint']);
  });
  it('uses the shared Rust wire fixture for match and note operations', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    // JSON imports widen strings; constrain the enum values explicitly while
    // checking every other fixture field against the actual request type.
    const request: EditRequest = { ...editWire, patch: {
      match_info: { set: { ...editWire.patch.match_info.set, match_type: 'contextsingle' } },
      append_note: { ...editWire.patch.append_note, note_type: 'context' },
    } };
    expect(request).toEqual(editWire);
    await segmentApi.applyEdit(request);
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit', { request: editWire });
    // Legacy display aliases must never be accepted as operation wire values.
    // @ts-expect-error Rust serializes this match type as contextsingle.
    const legacyMatch: OperationMatchInfo['match_type'] = 'context_101';
    // @ts-expect-error Rust note types include context, not qa.
    const legacyNote: OperationNoteType = 'qa';
    expect(legacyMatch).toBe('context_101');
    expect(legacyNote).toBe('qa');
  });
  afterEach(() => {
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    tauriInvoke.mockReset();
  });

  it('passes the caller edit identity and revision to IPC without hiding conflicts', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    const request = { operation_id: 'f396fb66-54cf-4b75-9cbf-cdcda5147f49', segment_id: '79f11e6f-b4ee-4487-96b0-bbf11c30fbea', expected_revision: 7, patch: { target: { set: 'Translation' } } };
    const response = { operation_id: request.operation_id, outcome: { conflict: { entity_ids: [request.segment_id] } } };
    tauriInvoke.mockResolvedValue(response);
    await expect(segmentApi.applyEdit(request)).resolves.toEqual(response);
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit', { request });
  });

  it('refuses a revision that JavaScript cannot represent exactly', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    await expect(segmentApi.applyEdit({ operation_id: 'operation', segment_id: 'segment', expected_revision: Number.MAX_SAFE_INTEGER + 1, patch: { target: { set: 'Text' } } })).rejects.toThrow('safe integer');
    expect(tauriInvoke).not.toHaveBeenCalled();
  });

  it('calculates current segment stats instead of reading the persisted project snapshot', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    tauriInvoke.mockResolvedValue({
      total_segments: 5,
      translated_segments: 3,
      reviewed_segments: 2,
      approved_segments: 1,
      locked_segments: 0,
      untranslated_segments: 2,
      total_source_words: 20,
      translated_source_words: 13,
      untranslated_source_words: 7,
      total_target_words: 15,
      total_source_chars: 100,
      total_target_chars: 80,
      segment_progress: 60,
      word_progress: 65,
      exact_match_words: 0,
      fuzzy_match_words: 0,
      no_match_words: 20,
      mt_words: 0,
    });

    await expect(projectApi.getStats('project-1')).resolves.toEqual({
      total_segments: 5,
      translated_segments: 3,
      reviewed_segments: 2,
      approved_segments: 1,
      total_words: 20,
      translated_words: 13,
    });
    expect(tauriInvoke).toHaveBeenCalledWith('calculate_project_stats', {
      projectId: 'project-1',
    });
  });
});
