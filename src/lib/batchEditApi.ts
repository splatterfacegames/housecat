import type {
  BatchEditResponse,
  BatchSegmentEditRequest,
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

export const batchEditApi = {
  applySegmentBatch: async (request: BatchSegmentEditRequest): Promise<BatchEditResponse> => {
    requireSafeRevision(request.intent.source_expected_revision);
    for (const change of request.changes) requireSafeRevision(change.expected_revision);
    requireDesktop();
    return invoke('apply_segment_batch', { request }, {
      notification: 'silent',
      operation: 'segment-propagation',
      context: { projectId: request.project_id },
    });
  },

  undoSegmentBatch: async (request: UndoSegmentBatchRequest): Promise<BatchEditResponse> => {
    requireDesktop();
    return invoke('undo_segment_batch', { request }, {
      notification: 'silent',
      operation: 'segment-propagation-undo',
      context: { projectId: request.project_id },
    });
  },
};
