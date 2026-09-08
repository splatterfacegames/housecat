import { useMemo, useState, type CSSProperties, type Ref } from 'react';
import type { BatchEditOutcome } from '../../types/batchOperation';
import type { BatchRecoveryPhase, RecoveredBatchNotice } from '../../types/batchRecovery';

interface BatchRecoveryStatusProps {
  recovery: BatchRecoveryPhase;
  onRetry(): void | Promise<void>;
  retryButtonRef?: Ref<HTMLButtonElement>;
}

const shellStyle: CSSProperties = {
  padding: '8px 12px',
  color: 'var(--hc-text)',
  backgroundColor: 'var(--hc-bg-card)',
  borderBottom: '1px solid var(--hc-border)',
  fontSize: '13px',
  lineHeight: 1.4,
};

const rowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  flexWrap: 'wrap',
  gap: '6px 12px',
};

const secondaryStyle: CSSProperties = {
  color: 'var(--hc-text-subtle)',
  fontSize: '12px',
};

const linkButtonStyle: CSSProperties = {
  appearance: 'none',
  padding: 0,
  border: 0,
  color: 'var(--hc-text-link)',
  background: 'transparent',
  font: 'inherit',
  textDecoration: 'underline',
  cursor: 'pointer',
};

const detailSummaryStyle: CSSProperties = {
  marginTop: '6px',
  color: 'var(--hc-text-link)',
  fontSize: '12px',
  fontWeight: 600,
  cursor: 'pointer',
};

const technicalStyle: CSSProperties = {
  maxHeight: '144px',
  marginTop: '6px',
  padding: '8px 10px',
  overflow: 'auto',
  border: '1px solid var(--hc-border)',
  borderRadius: '4px',
  color: 'var(--hc-text-subtle)',
  backgroundColor: 'var(--hc-bg-subtle)',
  fontSize: '12px',
};

const technicalListStyle: CSSProperties = {
  margin: 0,
  paddingLeft: '18px',
};

const technicalItemStyle: CSSProperties = {
  marginBottom: '6px',
};

const identityStyle: CSSProperties = {
  overflowWrap: 'anywhere',
  color: 'var(--hc-text)',
  fontFamily: 'ui-monospace, SFMono-Regular, Consolas, monospace',
};

function plural(count: number, singular: string, pluralForm = `${singular}s`): string {
  return `${count} ${count === 1 ? singular : pluralForm}`;
}

function kindText(kind: RecoveredBatchNotice['kind']): string {
  return kind === 'grid' ? 'Grid propagation' : kind === 'direct' ? 'Propagation' : 'Propagation undo';
}

function outcomeText(outcome: BatchEditOutcome): string {
  if ('applied' in outcome) {
    const changes = outcome.applied.value.changes;
    const changed = changes.filter(change => change.changed).length;
    return `Applied ${changed} of ${changes.length} target changes.`;
  }
  if ('conflict' in outcome) {
    return `Conflicted on ${plural(outcome.conflict.entity_ids.length, 'segment')}.`;
  }
  return `Rejected: ${outcome.rejected.message}`;
}

function recoverySummary(notices: RecoveredBatchNotice[]): string {
  let applied = 0;
  let changed = 0;
  let totalTargets = 0;
  let conflicts = 0;
  let conflictedSegments = 0;
  let rejected = 0;
  let unavailableTimestamps = 0;
  for (const notice of notices) {
    if ('applied' in notice.outcome) {
      applied++;
      changed += notice.outcome.applied.value.changes.filter(change => change.changed).length;
      totalTargets += notice.outcome.applied.value.changes.length;
    } else if ('conflict' in notice.outcome) {
      conflicts++;
      conflictedSegments += notice.outcome.conflict.entity_ids.length;
    }
    else rejected++;
    if (!notice.acknowledgedAt) unavailableTimestamps++;
  }
  const outcomes = [
    applied ? `${plural(applied, 'applied operation')} (${changed} changed of ${totalTargets} targets)` : null,
    conflicts ? `${plural(conflicts, 'conflict')} (${plural(conflictedSegments, 'segment')})` : null,
    rejected ? plural(rejected, 'rejection') : null,
  ].filter(Boolean).join(' · ');
  const acknowledgement = unavailableTimestamps
    ? `${notices.length} acknowledged · ${plural(unavailableTimestamps, 'acknowledgement timestamp')} unavailable`
    : `${notices.length} acknowledged`;
  return `${outcomes} · ${acknowledgement}`;
}

function OutcomeDetails({ outcome }: { outcome: BatchEditOutcome }) {
  if ('applied' in outcome) return null;
  if ('conflict' in outcome) {
    return <div>Conflicting segments: {outcome.conflict.entity_ids.map((id, index) => (
      <span key={id}>{index > 0 ? ', ' : ''}<code style={identityStyle}>{id}</code></span>
    ))}</div>;
  }
  return <div>Rejection code: <code style={identityStyle}>{outcome.rejected.code}</code>. Message: {outcome.rejected.message}</div>;
}

function NoticeDetails({ notice }: { notice: RecoveredBatchNotice }) {
  return (
    <li style={technicalItemStyle}>
      <div><strong>{kindText(notice.kind)}</strong> — {outcomeText(notice.outcome)}</div>
      <div>Operation: <code style={identityStyle}>{notice.operationId}</code></div>
      <div>Acknowledgement timestamp: {notice.acknowledgedAt
        ? <time dateTime={notice.acknowledgedAt} style={identityStyle}>{notice.acknowledgedAt}</time>
        : 'unavailable'}</div>
      <OutcomeDetails outcome={notice.outcome} />
    </li>
  );
}

function blockedLead(recovery: Extract<BatchRecoveryPhase, { phase: 'blocked' }>): string {
  switch (recovery.reason) {
    case 'unsupported':
      return recovery.operation
        ? 'This batch operation format is not supported by this HouseCat version.'
        : 'This project contains batch work from an unsupported HouseCat version. Upgrade HouseCat, then retry recovery.';
    case 'malformed':
      return 'Stored batch recovery data could not be verified.';
    case 'reconciliation':
      return 'Committed batch work could not be reconciled with the editor.';
    case 'unavailable':
      return 'Batch recovery is currently unavailable.';
  }
}

function UndoStatus({ undo }: {
  undo: NonNullable<Extract<BatchRecoveryPhase, { phase: 'ready' }>['latestUndo']>;
}) {
  if (undo.undoState.state === 'ready') {
    return <p style={{ margin: '6px 0 0' }}>The latest recovered propagation was undoable when recovery completed. Check the editor toolbar or command palette for current exact undo availability.</p>;
  }
  if (undo.undoState.state === 'conflicted') {
    return <p style={{ margin: '6px 0 0' }}>The latest recovered propagation cannot be undone because {plural(undo.undoState.entity_ids.length, 'segment')} changed.</p>;
  }
  return <p style={{ margin: '6px 0 0' }}>The latest recovered propagation was undone.</p>;
}

function UndoDetails({ undo }: {
  undo: NonNullable<Extract<BatchRecoveryPhase, { phase: 'ready' }>['latestUndo']>;
}) {
  return (
    <div style={{ marginTop: '6px' }}>
      Propagation operation: <code style={identityStyle}>{undo.operationId}</code>.
      {undo.undoState.state === 'conflicted' && <div>Changed segments: {undo.undoState.entity_ids.map((id, index) => (
        <span key={id}>{index > 0 ? ', ' : ''}<code style={identityStyle}>{id}</code></span>
      ))}</div>}
      {undo.undoState.state === 'undone' && <div>Undo operation: <code style={identityStyle}>{undo.undoState.undo_operation_id}</code>.</div>}
    </div>
  );
}

function readyPresentationKey(recovery: Extract<BatchRecoveryPhase, { phase: 'ready' }>): string {
  const undo = recovery.latestUndo;
  // Canonical terminal notices are immutable by operation ID. Acknowledgement
  // timestamp enrichment and collection order do not constitute new recovery.
  // Keep the latest undo adjudication in the key even when there are no notices.
  return JSON.stringify([
    recovery.projectId,
    recovery.projectSessionToken,
    recovery.notices.map(notice => notice.operationId).sort(),
    undo ? [undo.operationId, undo.undoState.state,
      undo.undoState.state === 'conflicted' ? [...undo.undoState.entity_ids].sort()
        : undo.undoState.state === 'undone' ? undo.undoState.undo_operation_id : null] : null,
  ]);
}

export function BatchRecoveryStatus({ recovery, onRetry, retryButtonRef }: BatchRecoveryStatusProps) {
  const presentationKey = useMemo(() => recovery.phase === 'ready'
    ? readyPresentationKey(recovery)
    : '', [recovery]);
  const [dismissedPresentationKey, setDismissedPresentationKey] = useState<string | null>(null);

  if (recovery.phase === 'idle') return null;

  if (recovery.phase === 'recovering') {
    return (
      <div role="status" aria-live="polite" style={{ ...shellStyle, color: 'var(--hc-text-subtle)' }}>
        Recovering durable batch operations before editing…
      </div>
    );
  }

  if (recovery.phase === 'blocked') {
    const operationUnsupported = recovery.reason === 'unsupported' && Boolean(recovery.operation);
    return (
      <div role="alert" data-native-recovery-surface style={{ ...shellStyle, color: 'var(--hc-error)' }}>
        <div style={rowStyle}>
          <div><strong>Batch recovery blocked.</strong> {blockedLead(recovery)}{!operationUnsupported && ` ${recovery.message}`}</div>
          <button type="button" ref={retryButtonRef} data-native-recovery data-native-recovery-control
            className="atelier-button"
            style={{ flex: '0 0 auto' }} onClick={() => void onRetry()}>
            Retry batch recovery
          </button>
        </div>
        {recovery.operation && (
          <details>
            <summary data-native-recovery-control style={detailSummaryStyle}>Show technical details</summary>
            <div style={technicalStyle}>
              Operation: <code style={identityStyle}>{recovery.operation.operationId}</code><br />
              Kind: <code style={identityStyle}>{recovery.operation.kind}</code><br />
              Request schema: {recovery.operation.requestSchema}
              {operationUnsupported && <><br />Recovery detail: {recovery.message}</>}
            </div>
          </details>
        )}
      </div>
    );
  }

  const hasNotices = recovery.notices.length > 0;
  const undo = recovery.latestUndo;
  // Dismiss only completed presentation, never critical recovery or durable
  // undo state. The toolbar and command palette retain their exact live action.
  if ((!hasNotices && !undo) || dismissedPresentationKey === presentationKey) return null;

  return (
    <section aria-label="Batch recovery status" aria-live="polite" style={shellStyle}>
      <div style={rowStyle}>
        <div>
          <strong>{hasNotices ? `Recovered ${plural(recovery.notices.length, 'batch operation')}` : 'Batch recovery complete'}</strong>
          {hasNotices && (
            <div style={secondaryStyle}>{recoverySummary(recovery.notices)}</div>
          )}
        </div>
        <button type="button" style={linkButtonStyle} onClick={() => setDismissedPresentationKey(presentationKey)}>
          Dismiss summary
        </button>
      </div>
      {undo && <UndoStatus undo={undo} />}
      <details>
        <summary style={detailSummaryStyle}>Show technical details</summary>
        <div style={technicalStyle}>
          {hasNotices && (
            <ol style={technicalListStyle}>
              {recovery.notices.map(notice => <NoticeDetails key={notice.operationId} notice={notice} />)}
            </ol>
          )}
          {undo && <UndoDetails undo={undo} />}
        </div>
      </details>
    </section>
  );
}
