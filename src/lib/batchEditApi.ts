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
};
