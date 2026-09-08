import type { BatchEditOutcome, RecoveredUndoState } from './batchOperation';

export interface RecoveredBatchNotice {
  operationId: string;
  kind: 'direct' | 'grid' | 'undo';
  outcome: BatchEditOutcome;
  acknowledgedAt: string | null;
}

export type BatchRecoveryPhase =
  | { phase: 'idle' }
  | { phase: 'recovering'; projectId: string; projectSessionToken: number }
  | {
      phase: 'blocked';
      projectId: string;
      projectSessionToken: number;
      reason: 'unavailable' | 'malformed' | 'unsupported' | 'reconciliation';
      message: string;
      operation?: { operationId: string; kind: string; requestSchema: number };
    }
  | {
      phase: 'ready';
      projectId: string;
      projectSessionToken: number;
      notices: RecoveredBatchNotice[];
      latestUndo: { operationId: string; undoState: RecoveredUndoState } | null;
    };
