import { afterEach, describe, expect, it, vi } from 'vitest';
import { projectApi, segmentApi } from './api';
import type { EditRequest, OperationMatchInfo, OperationNoteType } from '../types/operation';
import editWire from '../../tests/fixtures/edit-wire.json';

const tauriInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriInvoke }));

describe('IPC bindings', () => {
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
