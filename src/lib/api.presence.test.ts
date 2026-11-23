import { afterEach, describe, expect, it, vi } from 'vitest';
import { segmentApi } from './api';
import type { EditRequestV2, SegmentSnapshotV2 } from '../types/operation';

const tauriInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriInvoke }));

const desktop = () => { (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}; };

const snapshot = (target: string, target_present: boolean, revision = 8): SegmentSnapshotV2 => ({
  segment_id: 's1', revision, target, target_present, status: 'draft', locked: false, staged: false,
  notes: [], match_info: null,
  voice: { speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null },
  modified_by: 'desktop:local',
});

describe('target presence IPC bindings', () => {
  afterEach(() => {
    tauriInvoke.mockReset();
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it('routes a present target through the V2 command as Set(text)', async () => {
    desktop();
    tauriInvoke.mockResolvedValue({ operation_id: 'op', outcome: { applied: { operation_id: 'op', value: { changed: true, segment: snapshot('hello', true) } } } });
    const acknowledged = await segmentApi.updateTarget('s1', 'hello', 'draft', { notification: 'interactive' }, 7, 'present');
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit_v2', { request: {
      operation_id: expect.any(String), segment_id: 's1', expected_revision: 7,
      patch: { target: { set: 'hello' }, status: { set: 'draft' } },
    } });
    expect(acknowledged).toMatchObject({ target: 'hello', target_present: true, revision: 8 });
  });

  it('routes a present empty target through the V2 command as Set("")', async () => {
    desktop();
    tauriInvoke.mockResolvedValue({ operation_id: 'op', outcome: { applied: { operation_id: 'op', value: { changed: true, segment: snapshot('', true) } } } });
    const acknowledged = await segmentApi.updateTarget('s1', '', 'draft', { notification: 'interactive' }, 7, 'present');
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit_v2', { request: {
      operation_id: expect.any(String), segment_id: 's1', expected_revision: 7,
      patch: { target: { set: '' }, status: { set: 'draft' } },
    } });
    expect(acknowledged).toMatchObject({ target: '', target_present: true });
  });

  it('routes an absent target through the V2 command as Unset', async () => {
    desktop();
    tauriInvoke.mockResolvedValue({ operation_id: 'op', outcome: { applied: { operation_id: 'op', value: { changed: true, segment: snapshot('', false) } } } });
    const acknowledged = await segmentApi.updateTarget('s1', '', 'draft', { notification: 'interactive' }, 7, 'absent');
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit_v2', { request: {
      operation_id: expect.any(String), segment_id: 's1', expected_revision: 7,
      patch: { target: 'unset', status: { set: 'draft' } },
    } });
    expect(acknowledged).toMatchObject({ target: '', target_present: false });
  });

  it('keeps the V1 command and bytes when no presence is supplied', async () => {
    desktop();
    tauriInvoke.mockResolvedValue({ operation_id: 'op', outcome: { applied: { operation_id: 'op', value: { changed: true, segment: { segment_id: 's1', revision: 8, target: 'hello', status: 'draft' } } } } });
    await segmentApi.updateTarget('s1', 'hello', 'draft', { notification: 'interactive' }, 7);
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit', { request: {
      operation_id: expect.any(String), segment_id: 's1', expected_revision: 7,
      patch: { target: { set: 'hello' }, status: { set: 'draft' } },
    } });
    tauriInvoke.mockClear();
    tauriInvoke.mockResolvedValue(undefined);
    await segmentApi.updateTarget('s1', 'hello', 'draft', { notification: 'interactive' });
    expect(tauriInvoke).toHaveBeenCalledWith('update_segment_target', { id: 's1', target: 'hello', status: 'draft' });
  });

  it('refuses a V2 receipt whose snapshot omits presence instead of defaulting it', async () => {
    desktop();
    const { target_present: _dropped, ...legacy } = snapshot('hello', true);
    tauriInvoke.mockResolvedValue({ operation_id: 'op', outcome: { applied: { operation_id: 'op', value: { changed: true, segment: legacy } } } });
    await expect(segmentApi.updateTarget('s1', 'hello', 'draft', { notification: 'interactive' }, 7, 'present'))
      .rejects.toThrow('presence');
  });

  it('presents a V2 conflict as a SegmentRevisionConflict', async () => {
    desktop();
    tauriInvoke.mockResolvedValue({ operation_id: 'op', outcome: { conflict: { entity_ids: ['s1'] } } });
    await expect(segmentApi.updateTarget('s1', '', 'draft', { notification: 'interactive' }, 7, 'present'))
      .rejects.toMatchObject({ name: 'SegmentRevisionConflict' });
  });

  it('sends an applyEditV2 request unchanged and refuses unsafe revisions or the browser', async () => {
    const request: EditRequestV2 = {
      operation_id: '11111111-1111-4111-8111-111111111111', segment_id: 's1', expected_revision: 3,
      patch: { target: 'unset', status: { set: 'draft' } },
    };
    await expect(segmentApi.applyEditV2(request)).rejects.toThrow('desktop application');
    desktop();
    await expect(segmentApi.applyEditV2({ ...request, expected_revision: 2 ** 53 })).rejects.toThrow('safe integer');
    expect(tauriInvoke).not.toHaveBeenCalled();
    tauriInvoke.mockResolvedValue({ operation_id: request.operation_id, outcome: { rejected: { code: 'x', message: 'y' } } });
    await expect(segmentApi.applyEditV2(request)).resolves.toEqual({ operation_id: request.operation_id, outcome: { rejected: { code: 'x', message: 'y' } } });
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit_v2', { request });
  });

  describe('updateTargetState', () => {
    it('states every empty target explicitly over V2: Set("") when present, Unset when absent', async () => {
      const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
      await segmentApi.updateTargetState('s1', { target: '', present: true }, 'draft', { notification: 'interactive' }, 2);
      await segmentApi.updateTargetState('s1', { target: '', present: false }, 'draft', { notification: 'interactive' }, 2);
      expect(update.mock.calls).toEqual([
        ['s1', '', 'draft', { notification: 'interactive' }, 2, 'present'],
        ['s1', '', 'draft', { notification: 'interactive' }, 2, 'absent'],
      ]);
    });

    it('states a target with text over V2 as Set(text) and passes the acknowledged pair through', async () => {
      // Re-targeted under root authority (L02-10): this pinned the
      // byte-identical V1 write for text. Every save is schema 2 now; the
      // acknowledgement carries the pair from the receipt.
      const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ target: 'hello', target_present: true, revision: 3 } as never);
      const acknowledged = await segmentApi.updateTargetState('s1', { target: 'hello', present: true }, 'draft', { notification: 'interactive' }, 2);
      expect(update.mock.calls).toEqual([['s1', 'hello', 'draft', { notification: 'interactive' }, 2, 'present']]);
      expect(acknowledged).toEqual({ target: 'hello', target_present: true, revision: 3 });
    });
  });

  describe('updateStatus', () => {
    it('changes only the status over V2 with the target kept, against the supplied revision', async () => {
      desktop();
      tauriInvoke.mockResolvedValue({ operation_id: 'op', outcome: { applied: { operation_id: 'op', value: { changed: true, segment: { ...snapshot('', true), status: 'reviewed' } } } } });
      const acknowledged = await segmentApi.updateStatus('s1', 'reviewed', { notification: 'interactive' }, 7);
      expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit_v2', { request: {
        operation_id: expect.any(String), segment_id: 's1', expected_revision: 7,
        patch: { target: 'keep', status: { set: 'reviewed' } },
      } });
      expect(acknowledged).toMatchObject({ target: '', target_present: true, status: 'reviewed', revision: 8 });
    });

    it('presents a conflict as a SegmentRevisionConflict and refuses a receipt without presence', async () => {
      desktop();
      tauriInvoke.mockResolvedValueOnce({ operation_id: 'op', outcome: { conflict: { entity_ids: ['s1'] } } });
      await expect(segmentApi.updateStatus('s1', 'reviewed', { notification: 'interactive' }, 7))
        .rejects.toMatchObject({ name: 'SegmentRevisionConflict' });
      const { target_present: _dropped, ...legacy } = snapshot('hello', true);
      tauriInvoke.mockResolvedValueOnce({ operation_id: 'op', outcome: { applied: { operation_id: 'op', value: { changed: true, segment: legacy } } } });
      await expect(segmentApi.updateStatus('s1', 'reviewed', { notification: 'interactive' }, 7)).rejects.toThrow('presence');
    });
  });
});
