import { beforeEach, describe, expect, it, vi } from 'vitest';
import gridWireFixture from '../../tests/fixtures/grid-batch-wire.json';
import type { NativeWindowHostBinding } from '../types/batchOperation';
import type { BatchSegmentEditRequestV2, GridPropagationRequestV2, UndoSegmentBatchRequestV2 } from '../types/operation';
import { batchEditApi } from './batchEditApi';

const environment = vi.hoisted(() => ({ native: true }));
const invoke = vi.hoisted(() => vi.fn());
vi.mock('./tauri', () => ({ isTauri: () => environment.native }));
vi.mock('./api', () => ({ invoke }));

const PROJECT = '20000000-0000-4000-8000-000000000002';
const OPERATION = '10000000-0000-4000-8000-000000000001';

function binding(projectId = PROJECT): NativeWindowHostBinding {
  return { ...structuredClone(gridWireFixture.binding), app_id: 'housecat', project_id: projectId };
}

function directRequest(): BatchSegmentEditRequestV2 {
  return {
    operation_id: OPERATION,
    project_id: PROJECT,
    intent: { kind: 'propagation', source_segment_id: '30000000-0000-4000-8000-000000000003', source_expected_revision: 4, scope_file_id: null },
    changes: [
      { segment_id: '40000000-0000-4000-8000-000000000004', expected_revision: 7, patch: { target: { set: 'Shared translation' }, status: { set: 'draft' } } },
      { segment_id: '40000000-0000-4000-8000-000000000005', expected_revision: 1, patch: { target: 'unset', status: { set: 'draft' } } },
      { segment_id: '40000000-0000-4000-8000-000000000006', expected_revision: 2, patch: { target: 'keep', status: { set: 'draft' } } },
    ],
  };
}

describe('batch edit API (schema 2)', () => {
  beforeEach(() => {
    environment.native = true;
    invoke.mockReset();
    invoke.mockResolvedValue({ operation_id: OPERATION, outcome: { applied: { operation_id: OPERATION, value: { changes: [] } } } });
  });

  it('sends the V2 direct batch with every TargetChangeV2 form to the V2 command', async () => {
    const request = directRequest();
    await batchEditApi.applySegmentBatchV2(request, binding());
    expect(invoke).toHaveBeenCalledWith('apply_segment_batch_v2', { request, binding: binding() }, {
      notification: 'silent', operation: 'segment-propagation', context: { projectId: PROJECT },
    });
    expect(JSON.parse(JSON.stringify(request)).changes.map((change: { patch: { target: unknown } }) => change.patch.target))
      .toEqual([{ set: 'Shared translation' }, 'unset', 'keep']);
  });

  it('sends the V2 grid request unchanged to the V2 command', async () => {
    const request = structuredClone(gridWireFixture.request) as GridPropagationRequestV2;
    const hostBinding = structuredClone(gridWireFixture.binding);
    await batchEditApi.applyGridPropagationV2(request, hostBinding);
    expect(invoke).toHaveBeenCalledWith('apply_grid_propagation_batch_v2', { request, binding: hostBinding }, {
      notification: 'silent', operation: 'segment-propagation', context: { projectId: request.project_id },
    });
  });

  it('sends V2 undo and resume without accepting actor attribution', async () => {
    const undo: UndoSegmentBatchRequestV2 = { operation_id: '50000000-0000-4000-8000-000000000005', project_id: PROJECT, original_operation_id: OPERATION };
    await batchEditApi.undoSegmentBatchV2(undo, binding());
    expect(invoke).toHaveBeenCalledWith('undo_segment_batch_v2', { request: undo, binding: binding() }, {
      notification: 'silent', operation: 'segment-propagation-undo', context: { projectId: PROJECT },
    });
    // The exact Rust wire: DesktopResumeBatchResponseV2 { operation_id, outcome: ResumedBatchOutcome },
    // where serde tags ResumedBatchOutcome as { schema, outcome } — nested, not flattened.
    invoke.mockResolvedValue({ operation_id: OPERATION, outcome: { schema: 'v2', outcome: { applied: { operation_id: OPERATION, value: { changes: [] } } } } });
    const resumed = await batchEditApi.resumeBatchOperationV2({ operation_id: OPERATION, project_id: PROJECT }, binding());
    expect(invoke).toHaveBeenCalledWith('resume_batch_operation_v2', { request: { operation_id: OPERATION, project_id: PROJECT }, binding: binding() }, {
      notification: 'silent', operation: 'segment-propagation-recovery', context: { projectId: PROJECT },
    });
    expect(resumed).toEqual({ operation_id: OPERATION, schema: 'v2', outcome: { applied: { operation_id: OPERATION, value: { changes: [] } } } });
  });

  it('refuses a resume response that is not the tagged Rust shape', async () => {
    for (const wire of [
      { operation_id: OPERATION, schema: 'v2', outcome: {} },            // flattened — not what Rust sends
      { operation_id: OPERATION, outcome: { schema: 'v3', outcome: {} } }, // unknown schema
      { operation_id: OPERATION, outcome: { schema: 'v2' } },              // missing inner outcome
      { outcome: { schema: 'v2', outcome: {} } },                          // missing operation_id
    ]) {
      invoke.mockResolvedValueOnce(wire);
      await expect(batchEditApi.resumeBatchOperationV2({ operation_id: OPERATION, project_id: PROJECT }, binding()))
        .rejects.toThrow('Malformed resume response');
    }
  });

  it('gates the V2 routes on the desktop and the native binding exactly like V1', async () => {
    const request = directRequest();
    await expect(batchEditApi.applySegmentBatchV2(request, binding('another'))).rejects.toThrow('binding project must match');
    await expect(batchEditApi.applySegmentBatchV2({ ...request, changes: [{ ...request.changes[0]!, expected_revision: -1 }] }, binding()))
      .rejects.toThrow('nonnegative safe integers');
    environment.native = false;
    await expect(batchEditApi.applySegmentBatchV2(request, binding())).rejects.toThrow('desktop application');
    await expect(batchEditApi.undoSegmentBatchV2({ operation_id: OPERATION, project_id: PROJECT, original_operation_id: OPERATION }, binding()))
      .rejects.toThrow('desktop application');
    await expect(batchEditApi.resumeBatchOperationV2({ operation_id: OPERATION, project_id: PROJECT }, binding()))
      .rejects.toThrow('desktop application');
    expect(invoke).not.toHaveBeenCalled();
  });
});
