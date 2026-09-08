import { useMemo, useState, type Ref } from 'react';
import type { BatchEditOutcome } from '../../types/batchOperation';
import type { BatchRecoveryPhase, RecoveredBatchNotice } from '../../types/batchRecovery';

interface BatchRecoveryStatusProps {
  recovery: BatchRecoveryPhase;
  onRetry(): void | Promise<void>;
  retryButtonRef?: Ref<HTMLButtonElement>;
}

function outcomeText(outcome: BatchEditOutcome): string {
  if ('applied' in outcome) {
    const changes = outcome.applied.value.changes;
    const changed = changes.filter(change => change.changed).length;
    return `Applied ${changed} of ${changes.length} target changes.`;
  }
  if ('conflict' in outcome) {
    return `Conflicted on ${outcome.conflict.entity_ids.length} segment${outcome.conflict.entity_ids.length === 1 ? '' : 's'}.`;
  }
  return `Rejected: ${outcome.rejected.message}`;
}

function noticeText(notice: RecoveredBatchNotice): string {
  const kind = notice.kind === 'grid' ? 'Grid propagation' :
    notice.kind === 'direct' ? 'Propagation' : 'Propagation undo';
  const acknowledgement = notice.acknowledgedAt
    ? ` Acknowledged ${notice.acknowledgedAt}.`
    : ' Acknowledgement pending.';
  return `${kind} ${notice.operationId}: ${outcomeText(notice.outcome)}${acknowledgement}`;
}

function blockedLead(recovery: Extract<BatchRecoveryPhase, { phase: 'blocked' }>): string {
  switch (recovery.reason) {
    case 'unsupported':
      return 'This project contains batch work from an unsupported HouseCat version. Upgrade HouseCat, then retry recovery.';
    case 'malformed':
      return 'Stored batch recovery data could not be verified.';
    case 'reconciliation':
      return 'Committed batch work could not be reconciled with the editor.';
    case 'unavailable':
      return 'Batch recovery is currently unavailable.';
  }
}

export function BatchRecoveryStatus({ recovery, onRetry, retryButtonRef }: BatchRecoveryStatusProps) {
  const noticeKey = useMemo(() => recovery.phase === 'ready'
    ? `${recovery.projectSessionToken}:${recovery.notices.map(notice => notice.operationId).join(',')}`
    : '', [recovery]);
  const [dismissedNoticeKey, setDismissedNoticeKey] = useState<string | null>(null);

  if (recovery.phase === 'idle') return null;

  if (recovery.phase === 'recovering') {
    return (
      <div role="status" aria-live="polite" className="px-3 py-2 text-sm"
        style={{ color: 'var(--hc-text-muted)', background: 'var(--hc-bg-card)' }}>
        Recovering durable batch operations before editing…
      </div>
    );
  }

  if (recovery.phase === 'blocked') {
    return (
      <div role="alert" className="p-3 text-sm"
        style={{ color: 'var(--hc-error)', background: 'var(--hc-bg-card)' }}>
        <span>{blockedLead(recovery)} {recovery.message}</span>
        {recovery.operation && (
          <span className="ml-2">
            Operation {recovery.operation.operationId} ({recovery.operation.kind}, schema {recovery.operation.requestSchema}).
          </span>
        )}
        <button type="button" ref={retryButtonRef} data-native-recovery className="atelier-button ml-3"
          onClick={() => void onRetry()}>
          Retry batch recovery
        </button>
      </div>
    );
  }

  const noticesVisible = recovery.notices.length > 0 && dismissedNoticeKey !== noticeKey;
  const undo = recovery.latestUndo;
  if (!noticesVisible && !undo) return null;

  return (
    <section aria-label="Batch recovery status" aria-live="polite"
      className="px-3 py-2 text-sm" style={{ color: 'var(--hc-text)', background: 'var(--hc-bg-card)' }}>
      {noticesVisible && (
        <div>
          <strong>Recovered batch work</strong>
          <ul className="mt-1 list-disc pl-5">
            {recovery.notices.map(notice => <li key={notice.operationId}>{noticeText(notice)}</li>)}
          </ul>
          <button type="button" className="mt-1 text-sm underline"
            onClick={() => setDismissedNoticeKey(noticeKey)}>
            Dismiss recovery summary
          </button>
        </div>
      )}
      {undo?.undoState.state === 'ready' && (
        <p>Recovered propagation {undo.operationId} was undoable when recovery completed. Check the editor toolbar or command palette for current exact undo availability.</p>
      )}
      {undo?.undoState.state === 'conflicted' && (
        <p>Recovered propagation {undo.operationId} cannot be undone because these segments changed: {undo.undoState.entity_ids.join(', ')}.</p>
      )}
      {undo?.undoState.state === 'undone' && (
        <p>Recovered propagation {undo.operationId} was undone by operation {undo.undoState.undo_operation_id}.</p>
      )}
    </section>
  );
}
