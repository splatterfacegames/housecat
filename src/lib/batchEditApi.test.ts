import { beforeEach, describe, expect, it, vi } from 'vitest';
import wireFixture from '../../tests/fixtures/batch-edit-wire.json';
import type { BatchSegmentEditRequest } from '../types/batchOperation';
import { batchEditApi } from './batchEditApi';

const environment = vi.hoisted(() => ({ native: true }));
const invoke = vi.hoisted(() => vi.fn());
vi.mock('./tauri', () => ({ isTauri: () => environment.native }));
vi.mock('./api', () => ({ invoke }));

describe('batch edit API', () => {
  beforeEach(() => {
    environment.native = true;
    invoke.mockReset();
    invoke.mockResolvedValue({
      operation_id: wireFixture.operation_id,
      outcome: { applied: { operation_id: wireFixture.operation_id, value: { changes: [] } } },
    });
  });

  it('sends the shared canonical request through the silent native command', async () => {
    const request = wireFixture as BatchSegmentEditRequest;
    await batchEditApi.applySegmentBatch(request);
    expect(invoke).toHaveBeenCalledWith('apply_segment_batch', { request: wireFixture }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: wireFixture.project_id },
    });
  });

  it('sends undo without accepting actor attribution from callers', async () => {
    const request = {
      operation_id: '50000000-0000-4000-8000-000000000005',
      project_id: wireFixture.project_id,
      original_operation_id: wireFixture.operation_id,
    };
    await batchEditApi.undoSegmentBatch(request);
    expect(invoke).toHaveBeenCalledWith('undo_segment_batch', { request }, {
      notification: 'silent',
      operation: 'segment-propagation-undo',
      context: { projectId: wireFixture.project_id },
    });
  });

  it('rejects unsafe revisions and browser calls before invoking native code', async () => {
    const unsafe = structuredClone(wireFixture) as BatchSegmentEditRequest;
    unsafe.changes[0]!.expected_revision = Number.MAX_SAFE_INTEGER + 1;
    await expect(batchEditApi.applySegmentBatch(unsafe)).rejects.toThrow('safe integers');
    environment.native = false;
    await expect(batchEditApi.applySegmentBatch(wireFixture as BatchSegmentEditRequest))
      .rejects.toThrow('desktop application');
    await expect(batchEditApi.undoSegmentBatch({
      operation_id: '50000000-0000-4000-8000-000000000005',
      project_id: wireFixture.project_id,
      original_operation_id: wireFixture.operation_id,
    })).rejects.toThrow('desktop application');
    expect(invoke).not.toHaveBeenCalled();
  });
});
