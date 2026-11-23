import { afterEach, describe, expect, it, vi } from 'vitest';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { segmentApi } from './api';
import type { EditRequestV2, SegmentPatchV2, TargetChangeV2 } from '../types/operation';

const tauriInvoke = vi.hoisted(() => vi.fn());

vi.mock('@tauri-apps/api/core', () => ({ invoke: tauriInvoke }));

/**
 * B4a (L02-08) writes `tests/fixtures/edit-wire-v2.json` from the Rust side.
 * It is not on this branch's base, so the consumer below is written against
 * the contract shape and runs only once the fixture lands. The `describe.skipIf`
 * keeps this visible as a pending test rather than silently green.
 */
const FIXTURE_PATH = resolve(__dirname, '../../tests/fixtures/edit-wire-v2.json');
const fixturePresent = existsSync(FIXTURE_PATH);

const TARGET_FORMS = new Set(['keep', 'unset']);

const isTargetChangeV2 = (value: unknown): value is TargetChangeV2 =>
  (typeof value === 'string' && TARGET_FORMS.has(value)) ||
  (typeof value === 'object' && value !== null && !Array.isArray(value) &&
    Object.keys(value).length === 1 && typeof (value as { set?: unknown }).set === 'string');

const hasOnlyKeys = (value: unknown, allowed: string[]): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value) &&
  Object.keys(value).every(key => allowed.includes(key));

const parseEditRequestV2 = (value: unknown): EditRequestV2 => {
  if (!hasOnlyKeys(value, ['operation_id', 'segment_id', 'expected_revision', 'patch', 'draft_key'])) throw new Error('Rust EditSegmentRequestV2 shape drifted');
  if (typeof value.operation_id !== 'string' || typeof value.segment_id !== 'string' || !Number.isSafeInteger(value.expected_revision)) throw new Error('Rust EditSegmentRequestV2 shape drifted');
  if ('actor_id' in value) throw new Error('desktop wire must not carry actor_id');
  const patch = value.patch;
  if (!hasOnlyKeys(patch, ['target', 'status', 'notes', 'locked', 'match_info', 'voice', 'append_note'])) throw new Error('Rust SegmentPatchV2 shape drifted');
  if ('target' in patch && !isTargetChangeV2(patch.target)) throw new Error('target is not a TargetChangeV2');
  return value as unknown as EditRequestV2;
};

describe.skipIf(!fixturePresent)('Rust V2 edit wire contract', () => {
  afterEach(() => {
    tauriInvoke.mockReset();
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  // The Rust side (commands/edit.rs) writes the fixture as a bundle: the
  // Set("") request, an Unset request, and the exact applied response, so
  // both directions of the wire are pinned by one file.
  const bundle = () => JSON.parse(readFileSync(FIXTURE_PATH, 'utf8')) as {
    request: unknown; unset_request: unknown; response: unknown;
  };

  it('decodes the shared V2 fixture to EditRequestV2 exactly and sends it unchanged', async () => {
    const { request: editWire, response } = bundle();
    const request = parseEditRequestV2(editWire);
    const patch: SegmentPatchV2 = request.patch;
    expect(patch.target === undefined || isTargetChangeV2(patch.target)).toBe(true);
    expect(patch.target).toEqual({ set: '' });
    (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    tauriInvoke.mockResolvedValue(response);
    const received = await segmentApi.applyEditV2(request);
    expect(tauriInvoke).toHaveBeenCalledWith('apply_segment_edit_v2', { request: editWire });
    // The applied snapshot carries presence explicitly: present-empty.
    expect(received).toEqual(response);
    const applied = (received as { outcome: { applied: { value: { segment: { target: string; target_present: boolean } } } } }).outcome.applied.value.segment;
    expect(applied.target).toBe('');
    expect(applied.target_present).toBe(true);
  });

  it('decodes the shared Unset request exactly', () => {
    const { unset_request } = bundle();
    const request = parseEditRequestV2(unset_request);
    expect(request.patch.target).toBe('unset');
  });
});

describe.skipIf(fixturePresent)('Rust V2 edit wire contract (fixture pending)', () => {
  it.todo('decodes tests/fixtures/edit-wire-v2.json to EditRequestV2 exactly — fixture is written by L02-08 (B4a)');
});
