import { afterEach, describe, expect, it, vi } from 'vitest';
import { segmentApi, SegmentRevisionConflict } from './api';
import type { EditRequest } from '../types/operation';
import editWire from '../../tests/fixtures/edit-wire.json';

const tauriInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriInvoke }));

describe('IPC bindings', () => {
  afterEach(() => {
    tauriInvoke.mockReset();
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it('sends the shared Rust wire fixture unchanged', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    tauriInvoke.mockResolvedValue({ operation_id: editWire.operation_id, outcome: { applied: null } });
    // A JSON import widens its string literals, so the enum values are
    // restated; every other field is checked against the real request type,
    // and the equality below then proves the restatement changed nothing.
    const request: EditRequest = {
      ...editWire,
      patch: {
        match_info: { set: { ...editWire.patch.match_info.set, match_type: 'context_101' } },
        append_note: { ...editWire.patch.append_note, note_type: 'context' },
      },
    };
    expect(request).toEqual(editWire);
    await segmentApi.applyEdit(request);
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit', { request: editWire });
  });

  it('refuses a revision it cannot compare exactly', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    await expect(
      segmentApi.applyEdit({ ...(editWire as unknown as EditRequest), expected_revision: 2 ** 53 })
    ).rejects.toThrow('safe integer');
    expect(tauriInvoke).not.toHaveBeenCalled();
  });

  it('confirms through the confirm command against the supplied revision', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    // L04-06 item 6: a confirmation reaches `confirm_segment`, not
    // `apply_segment_edit_v2`. Routing it to the edit command is what made
    // Ctrl+Enter mark a segment reviewed while the project memory learned
    // nothing; `confirm_segment` is itself a schema-2 edit now, with the TM
    // write as its transaction participant.
    tauriInvoke.mockResolvedValue({
      confirmed: {
        operation_id: 'op', segment_id: 's1', revision: 8, status: 'reviewed',
        status_changed: true, tm: null, learned: false, not_learned: 'no_eligible_project_tm',
      },
    });
    await expect(segmentApi.confirm('s1', undefined, 7)).resolves.toEqual({ revision: 8, status: 'reviewed' });
    expect(tauriInvoke).toHaveBeenCalledWith('confirm_segment', { id: 's1', expectedRevision: 7 });
  });

  it('reports a stale confirm as a revision conflict, not an error string', async () => {
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    tauriInvoke.mockResolvedValue({ conflict: { expected: 7, actual: 9 } });
    await expect(segmentApi.confirm('s1', undefined, 7)).rejects.toBeInstanceOf(SegmentRevisionConflict);
  });

  it('refuses a revision-checked edit outside the desktop application', async () => {
    await expect(segmentApi.applyEdit(editWire as unknown as EditRequest)).rejects.toThrow(
      'desktop application'
    );
    expect(tauriInvoke).not.toHaveBeenCalled();
  });
});
