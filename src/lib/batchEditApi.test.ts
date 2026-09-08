import { beforeEach, describe, expect, it, vi } from 'vitest';
import wireFixture from '../../tests/fixtures/batch-edit-wire.json';
import gridWireFixture from '../../tests/fixtures/grid-batch-wire.json';
import type {
  AcknowledgeBatchOperationRequest,
  BatchOperationAcknowledgement,
  BatchRecoveryState,
  BatchSegmentEditRequest,
  GridPropagationRequest,
  NativeWindowHostBinding,
  RecoverableBatchOperation,
  RecoveredUndoState,
  ResumeBatchOperationRequest,
} from '../types/batchOperation';
import { batchEditApi } from './batchEditApi';

const environment = vi.hoisted(() => ({ native: true }));
const invoke = vi.hoisted(() => vi.fn());
vi.mock('./tauri', () => ({ isTauri: () => environment.native }));
vi.mock('./api', () => ({ invoke }));

function gridRequest(): GridPropagationRequest {
  return structuredClone(gridWireFixture.request) as GridPropagationRequest;
}

function gridBinding(): NativeWindowHostBinding {
  return structuredClone(gridWireFixture.binding);
}

function bindingFor(projectId: string): NativeWindowHostBinding {
  const binding = gridBinding();
  binding.app_id = 'housecat';
  binding.project_id = projectId;
  return binding;
}

function undoRequest() {
  return {
    operation_id: '50000000-0000-4000-8000-000000000005',
    project_id: wireFixture.project_id,
    original_operation_id: wireFixture.operation_id,
  };
}

function resumeRequest(): ResumeBatchOperationRequest {
  return {
    operation_id: gridWireFixture.request.operation_id,
    project_id: gridWireFixture.request.project_id,
  };
}

function acknowledgementRequest(): AcknowledgeBatchOperationRequest {
  return {
    operation_id: gridWireFixture.request.operation_id,
    project_id: gridWireFixture.request.project_id,
  };
}

function recoveryOperationLabel(operation: RecoverableBatchOperation): string {
  if (operation.state === 'unsupported') return `${operation.state}:${operation.kind}`;
  return `${operation.state}:${operation.request.kind}:${operation.request.request.actor_id}`;
}

function undoStateLabel(state: RecoveredUndoState): string {
  switch (state.state) {
    case 'ready': return 'ready';
    case 'conflicted': return `conflicted:${state.entity_ids.length}`;
    case 'undone': return `undone:${state.undo_operation_id}`;
  }
}

function acceptDesktopGridRequest(_request: GridPropagationRequest): void {}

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
    const binding = bindingFor(request.project_id);
    await batchEditApi.applySegmentBatch(request, binding);
    expect(invoke).toHaveBeenCalledWith('apply_segment_batch', { request: wireFixture, binding }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: wireFixture.project_id },
    });
  });

  it('sends undo without accepting actor attribution from callers', async () => {
    const request = undoRequest();
    const binding = bindingFor(request.project_id);
    await batchEditApi.undoSegmentBatch(request, binding);
    expect(invoke).toHaveBeenCalledWith('undo_segment_batch', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation-undo',
      context: { projectId: wireFixture.project_id },
    });
  });

  it('sends the ordered grid fixture and explicit native binding unchanged', async () => {
    const request = gridRequest();
    const binding = gridBinding();
    invoke.mockResolvedValueOnce(gridWireFixture.response);

    const response = await batchEditApi.applyGridPropagation(request, binding);

    expect(response).toEqual(gridWireFixture.response);
    expect(request.groups.map(group => group.donor_segment_id)).toEqual([
      '90000000-0000-4000-8000-000000000001',
      '90000000-0000-4000-8000-000000000004',
    ]);
    expect(request.groups.flatMap(group => group.targets.map(target => target.segment_id))).toEqual([
      '90000000-0000-4000-8000-000000000002',
      '90000000-0000-4000-8000-000000000003',
      '90000000-0000-4000-8000-000000000005',
    ]);
    expect(invoke).toHaveBeenCalledWith('apply_grid_propagation_batch', {
      request: gridWireFixture.request,
      binding: gridWireFixture.binding,
    }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: gridWireFixture.request.project_id },
    });
  });

  it('returns every recovery operation, request, and undo-state variant intact', async () => {
    invoke.mockResolvedValueOnce(gridWireFixture.recovery);

    const recovery = await batchEditApi.discoverBatchRecovery(gridWireFixture.request.project_id);
    const typedFixture = gridWireFixture.recovery as BatchRecoveryState;

    expect(recovery).toEqual(typedFixture);
    expect(recovery.unacknowledged.map(recoveryOperationLabel)).toEqual([
      'pending:direct:desktop:local',
      'completed:grid:desktop:local',
      'pending:undo:desktop:local',
      'unsupported:edit_segment_future_batch',
    ]);
    const completedGrid = recovery.unacknowledged[1];
    if (completedGrid?.state !== 'completed' || completedGrid.request.kind !== 'grid') {
      throw new Error('Fixture lost its completed grid recovery request');
    }
    // @ts-expect-error Actor-bearing recovery data must not be accepted as desktop mutation input.
    acceptDesktopGridRequest(completedGrid.request.request);
    expect((gridWireFixture.undo_state_examples as RecoveredUndoState[]).map(undoStateLabel)).toEqual([
      'ready',
      'conflicted:1',
      'undone:63000000-0000-4000-8000-000000000001',
    ]);
    expect(invoke).toHaveBeenCalledWith('discover_batch_recovery', {
      projectId: gridWireFixture.request.project_id,
    }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: gridWireFixture.request.project_id },
    });
  });

  it('resumes and acknowledges only the exact operation identity and binding', async () => {
    const resume = resumeRequest();
    const acknowledgement = acknowledgementRequest();
    const binding = bindingFor(resume.project_id);
    const resumed = {
      operation_id: resume.operation_id,
      outcome: gridWireFixture.response.outcome,
    };
    const acknowledged: BatchOperationAcknowledgement = {
      operation_id: acknowledgement.operation_id,
      acknowledged_at: '2026-09-08T01:02:03.456Z',
    };
    invoke
      .mockResolvedValueOnce(resumed)
      .mockResolvedValueOnce(acknowledged);

    await expect(batchEditApi.resumeBatchOperation(resume, binding)).resolves.toEqual(resumed);
    await expect(
      batchEditApi.acknowledgeBatchOperation(acknowledgement, binding)
    ).resolves.toEqual(acknowledged);

    expect(invoke).toHaveBeenNthCalledWith(1, 'resume_batch_operation', {
      request: resume,
      binding,
    }, {
      notification: 'silent',
      operation: 'segment-propagation-recovery',
      context: { projectId: resume.project_id },
    });
    expect(invoke).toHaveBeenNthCalledWith(2, 'acknowledge_batch_operation', {
      request: acknowledgement,
      binding,
    }, {
      notification: 'silent',
      operation: 'segment-propagation-acknowledgement',
      context: { projectId: acknowledgement.project_id },
    });
  });

  it('forwards native resume and acknowledgement failures unchanged', async () => {
    const resumeFailure = new Error('unsupported persisted operation');
    const acknowledgementFailure = new Error('pending operation cannot be acknowledged');
    invoke
      .mockRejectedValueOnce(resumeFailure)
      .mockRejectedValueOnce(acknowledgementFailure);

    await expect(
      batchEditApi.resumeBatchOperation(
        resumeRequest(),
        bindingFor(gridWireFixture.request.project_id)
      )
    ).rejects.toBe(resumeFailure);
    await expect(
      batchEditApi.acknowledgeBatchOperation(
        acknowledgementRequest(),
        bindingFor(gridWireFixture.request.project_id)
      )
    ).rejects.toBe(acknowledgementFailure);
  });

  it('keeps actor and canonical replacement payloads out of recovery request types', () => {
    const acceptResume = (_request: ResumeBatchOperationRequest): void => {};
    const acceptAcknowledgement = (_request: AcknowledgeBatchOperationRequest): void => {};

    // @ts-expect-error Actor attribution is injected by the native adapter.
    acceptResume({ ...resumeRequest(), actor_id: 'desktop:forged' });
    // @ts-expect-error Resume cannot replace the persisted canonical request.
    acceptResume({ ...resumeRequest(), request: gridWireFixture.request });
    // @ts-expect-error Acknowledgement cannot replace the persisted canonical request.
    acceptAcknowledgement({ ...acknowledgementRequest(), groups: [] });
  });

  it('rejects unsafe grid revisions and bindings without invoking native code', async () => {
    const badDonorRevision = gridRequest();
    badDonorRevision.groups[0]!.donor_expected_revision = -1;
    await expect(batchEditApi.applyGridPropagation(badDonorRevision, gridBinding()))
      .rejects.toThrow('safe integers');

    const badTargetRevision = gridRequest();
    badTargetRevision.groups[1]!.targets[0]!.expected_revision = Number.MAX_SAFE_INTEGER + 1;
    await expect(batchEditApi.applyGridPropagation(badTargetRevision, gridBinding()))
      .rejects.toThrow('safe integers');

    const wrongApp = gridBinding();
    wrongApp.app_id = 'other';
    await expect(batchEditApi.applyGridPropagation(gridRequest(), wrongApp))
      .rejects.toThrow('HouseCat native host binding');

    const wrongProject = gridBinding();
    wrongProject.project_id = 'different-project';
    await expect(batchEditApi.applyGridPropagation(gridRequest(), wrongProject))
      .rejects.toThrow('binding project');

    for (const generation of [-1, 1.5, 0x1_0000_0000]) {
      const badGeneration = gridBinding();
      badGeneration.generation = generation;
      await expect(batchEditApi.applyGridPropagation(gridRequest(), badGeneration))
        .rejects.toThrow('unsigned 32-bit integer');
    }
    expect(invoke).not.toHaveBeenCalled();
  });

  it('rejects invalid direct and undo bindings before invoking native code', async () => {
    const direct = wireFixture as BatchSegmentEditRequest;
    const undo = undoRequest();

    const wrongApp = bindingFor(direct.project_id);
    wrongApp.app_id = 'other';
    await expect(batchEditApi.applySegmentBatch(direct, wrongApp))
      .rejects.toThrow('HouseCat native host binding');
    await expect(batchEditApi.undoSegmentBatch(undo, wrongApp))
      .rejects.toThrow('HouseCat native host binding');

    const wrongProject = bindingFor(direct.project_id);
    wrongProject.project_id = 'different-project';
    await expect(batchEditApi.applySegmentBatch(direct, wrongProject))
      .rejects.toThrow('binding project');
    await expect(batchEditApi.undoSegmentBatch(undo, wrongProject))
      .rejects.toThrow('binding project');

    for (const generation of [-1, 1.5, 0x1_0000_0000]) {
      const badGeneration = bindingFor(direct.project_id);
      badGeneration.generation = generation;
      await expect(batchEditApi.applySegmentBatch(direct, badGeneration))
        .rejects.toThrow('unsigned 32-bit integer');
      await expect(batchEditApi.undoSegmentBatch(undo, badGeneration))
        .rejects.toThrow('unsigned 32-bit integer');
    }
    expect(invoke).not.toHaveBeenCalled();
  });

  it('rejects invalid recovery bindings without invoking native code', async () => {
    const resume = resumeRequest();
    const acknowledgement = acknowledgementRequest();
    const wrongApp = bindingFor(resume.project_id);
    wrongApp.app_id = 'other';
    await expect(batchEditApi.resumeBatchOperation(resume, wrongApp))
      .rejects.toThrow('HouseCat native host binding');
    await expect(batchEditApi.acknowledgeBatchOperation(acknowledgement, wrongApp))
      .rejects.toThrow('HouseCat native host binding');

    const wrongProject = bindingFor(resume.project_id);
    wrongProject.project_id = 'different-project';
    await expect(batchEditApi.resumeBatchOperation(resume, wrongProject))
      .rejects.toThrow('binding project');
    await expect(batchEditApi.acknowledgeBatchOperation(acknowledgement, wrongProject))
      .rejects.toThrow('binding project');

    for (const generation of [-1, 1.5, 0x1_0000_0000]) {
      const badGeneration = bindingFor(resume.project_id);
      badGeneration.generation = generation;
      await expect(batchEditApi.resumeBatchOperation(resume, badGeneration))
        .rejects.toThrow('unsigned 32-bit integer');
      await expect(batchEditApi.acknowledgeBatchOperation(acknowledgement, badGeneration))
        .rejects.toThrow('unsigned 32-bit integer');
    }
    expect(invoke).not.toHaveBeenCalled();
  });

  it('rejects unsafe revisions and browser calls before invoking native code', async () => {
    const unsafe = structuredClone(wireFixture) as BatchSegmentEditRequest;
    unsafe.changes[0]!.expected_revision = Number.MAX_SAFE_INTEGER + 1;
    await expect(batchEditApi.applySegmentBatch(unsafe, bindingFor(unsafe.project_id)))
      .rejects.toThrow('safe integers');
    environment.native = false;
    await expect(
      batchEditApi.applySegmentBatch(
        wireFixture as BatchSegmentEditRequest,
        bindingFor(wireFixture.project_id)
      )
    )
      .rejects.toThrow('desktop application');
    await expect(batchEditApi.undoSegmentBatch(undoRequest(), bindingFor(wireFixture.project_id)))
      .rejects.toThrow('desktop application');
    await expect(batchEditApi.applyGridPropagation(gridRequest(), gridBinding()))
      .rejects.toThrow('desktop application');
    await expect(batchEditApi.discoverBatchRecovery(gridWireFixture.request.project_id))
      .rejects.toThrow('desktop application');
    await expect(
      batchEditApi.resumeBatchOperation(
        resumeRequest(),
        bindingFor(gridWireFixture.request.project_id)
      )
    ).rejects.toThrow('desktop application');
    await expect(
      batchEditApi.acknowledgeBatchOperation(
        acknowledgementRequest(),
        bindingFor(gridWireFixture.request.project_id)
      )
    ).rejects.toThrow('desktop application');
    expect(invoke).not.toHaveBeenCalled();
  });
});
