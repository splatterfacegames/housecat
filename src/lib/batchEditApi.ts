import type {
  AcknowledgeBatchOperationRequest,
  BatchEditResponse,
  BatchOperationAcknowledgement,
  BatchRecoveryState,
  BatchSegmentEditRequest,
  GridPropagationRequest,
  NativeWindowHostBinding,
  ResumeBatchOperationRequest,
  UndoSegmentBatchRequest,
} from '../types/batchOperation';
import type {
  BatchEditResponseV2,
  BatchSegmentEditRequestV2,
  GridPropagationRequestV2,
  ResumeBatchOperationResponseV2,
  UndoSegmentBatchRequestV2,
} from '../types/operation';
import { invoke } from './api';
import { isTauri } from './tauri';

export class DurableBatchUnavailableError extends Error {
  constructor() {
    super('Durable propagation operations require the desktop application');
    this.name = 'DurableBatchUnavailableError';
  }
}

function requireDesktop(): void {
  if (!isTauri()) {
    throw new DurableBatchUnavailableError();
  }
}

function requireSafeRevision(value: number): void {
  if (!Number.isSafeInteger(value) || value < 0) {
    throw new Error('Batch edit revisions must be nonnegative safe integers');
  }
}

function requireBatchBinding(projectId: string, binding: NativeWindowHostBinding): void {
  if (binding.app_id !== 'housecat') {
    throw new Error('Batch mutation requires a HouseCat native host binding');
  }
  if (binding.project_id !== projectId) {
    throw new Error('Batch mutation binding project must match the request project');
  }
  if (!Number.isInteger(binding.generation) || binding.generation < 0 || binding.generation > 0xffff_ffff) {
    throw new Error('Native host binding generation must be an unsigned 32-bit integer');
  }
}

export const batchEditApi = {
  applySegmentBatch: async (request: BatchSegmentEditRequest, binding: NativeWindowHostBinding): Promise<BatchEditResponse> => {
    requireSafeRevision(request.intent.source_expected_revision);
    for (const change of request.changes) requireSafeRevision(change.expected_revision);
    requireDesktop();
    requireBatchBinding(request.project_id, binding);
    return invoke('apply_segment_batch', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: request.project_id },
    });
  },

  undoSegmentBatch: async (request: UndoSegmentBatchRequest, binding: NativeWindowHostBinding): Promise<BatchEditResponse> => {
    requireDesktop();
    requireBatchBinding(request.project_id, binding);
    return invoke('undo_segment_batch', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation-undo',
      context: { projectId: request.project_id },
    });
  },

  applyGridPropagation: async (
    request: GridPropagationRequest,
    binding: NativeWindowHostBinding
  ): Promise<BatchEditResponse> => {
    for (const group of request.groups) {
      requireSafeRevision(group.donor_expected_revision);
      for (const target of group.targets) requireSafeRevision(target.expected_revision);
    }
    requireBatchBinding(request.project_id, binding);
    requireDesktop();
    return invoke('apply_grid_propagation_batch', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: request.project_id },
    });
  },

  discoverBatchRecovery: async (projectId: string): Promise<BatchRecoveryState> => {
    requireDesktop();
    return invoke('discover_batch_recovery', { projectId }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId },
    });
  },

  resumeBatchOperation: async (
    request: ResumeBatchOperationRequest,
    binding: NativeWindowHostBinding
  ): Promise<BatchEditResponse> => {
    requireDesktop();
    requireBatchBinding(request.project_id, binding);
    return invoke('resume_batch_operation', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation-recovery',
      context: { projectId: request.project_id },
    });
  },

  acknowledgeBatchOperation: async (
    request: AcknowledgeBatchOperationRequest,
    binding: NativeWindowHostBinding
  ): Promise<BatchOperationAcknowledgement> => {
    requireDesktop();
    requireBatchBinding(request.project_id, binding);
    return invoke('acknowledge_batch_operation', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation-acknowledgement',
      context: { projectId: request.project_id },
    });
  },

  // ---- schema 2: the same gates, version-fixed command names ---------------
  // Discovery and acknowledgement are shared with V1: the ledger reports each
  // schema in its own list and an acknowledgement names only an ID.

  applySegmentBatchV2: async (request: BatchSegmentEditRequestV2, binding: NativeWindowHostBinding): Promise<BatchEditResponseV2> => {
    requireSafeRevision(request.intent.source_expected_revision);
    for (const change of request.changes) requireSafeRevision(change.expected_revision);
    requireDesktop();
    requireBatchBinding(request.project_id, binding);
    return invoke('apply_segment_batch_v2', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: request.project_id },
    });
  },

  undoSegmentBatchV2: async (request: UndoSegmentBatchRequestV2, binding: NativeWindowHostBinding): Promise<BatchEditResponseV2> => {
    requireDesktop();
    requireBatchBinding(request.project_id, binding);
    return invoke('undo_segment_batch_v2', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation-undo',
      context: { projectId: request.project_id },
    });
  },

  applyGridPropagationV2: async (
    request: GridPropagationRequestV2,
    binding: NativeWindowHostBinding
  ): Promise<BatchEditResponseV2> => {
    for (const group of request.groups) {
      requireSafeRevision(group.donor_expected_revision);
      for (const target of group.targets) requireSafeRevision(target.expected_revision);
    }
    requireBatchBinding(request.project_id, binding);
    requireDesktop();
    return invoke('apply_grid_propagation_batch_v2', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: request.project_id },
    });
  },

  /** Version-dispatched resume: the outcome comes back tagged with the stored schema. */
  resumeBatchOperationV2: async (
    request: ResumeBatchOperationRequest,
    binding: NativeWindowHostBinding
  ): Promise<ResumeBatchOperationResponseV2> => {
    requireDesktop();
    requireBatchBinding(request.project_id, binding);
    // Rust's DesktopResumeBatchResponseV2 carries core's ResumedBatchOutcome,
    // which serde tags as { schema, outcome } *inside* the outcome field:
    //   { operation_id, outcome: { schema: 'v1'|'v2', outcome: {...} } }
    // The store works with the tag lifted beside operation_id. Lift it here,
    // strictly — anything else is a malformed response, not a guess.
    const wire = await invoke<unknown>('resume_batch_operation_v2', { request, binding }, {
      notification: 'silent',
      operation: 'segment-propagation-recovery',
      context: { projectId: request.project_id },
    });
    if (!wire || typeof wire !== 'object' || Array.isArray(wire)) throw new Error('Malformed resume response');
    const record = wire as { operation_id?: unknown; outcome?: unknown };
    const tagged = record.outcome;
    if (!tagged || typeof tagged !== 'object' || Array.isArray(tagged)) throw new Error('Malformed resume response');
    const { schema, outcome } = tagged as { schema?: unknown; outcome?: unknown };
    if ((schema !== 'v1' && schema !== 'v2') || typeof record.operation_id !== 'string' || outcome === undefined) {
      throw new Error('Malformed resume response');
    }
    return { operation_id: record.operation_id, schema, outcome } as ResumeBatchOperationResponseV2;
  },
};
