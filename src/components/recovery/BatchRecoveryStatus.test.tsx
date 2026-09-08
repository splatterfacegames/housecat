import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SegmentSnapshot } from '../../types/operation';
import type { BatchEditOutcome, RecoveredUndoState, SegmentChangeReceipt } from '../../types/batchOperation';
import type { BatchRecoveryPhase, RecoveredBatchNotice } from '../../types/batchRecovery';
import { BatchRecoveryStatus } from './BatchRecoveryStatus';

afterEach(cleanup);

const snapshot = (segmentId: string, revision: number): SegmentSnapshot => ({
  segment_id: segmentId,
  revision,
  target: revision ? 'translated' : '',
  status: 'draft',
  locked: false,
  staged: false,
  notes: [],
  match_info: null,
  voice: { speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null },
  modified_by: revision ? 'desktop:local' : null,
});

const change = (segmentId: string, changed = true): SegmentChangeReceipt => ({
  segment_id: segmentId,
  changed,
  before: snapshot(segmentId, 0),
  after: snapshot(segmentId, changed ? 1 : 0),
});

const notice = (
  operationId: string,
  kind: RecoveredBatchNotice['kind'],
  outcome: BatchEditOutcome,
  acknowledgedAt: string | null,
): RecoveredBatchNotice => ({ operationId, kind, outcome, acknowledgedAt });

describe('BatchRecoveryStatus', () => {
  it('keeps a blocked error and retry visible while bounding exact technical details', () => {
    const retry = vi.fn();
    const recovery: BatchRecoveryPhase = {
      phase: 'blocked', projectId: 'p1', projectSessionToken: 3,
      reason: 'unsupported', message: 'Schema 2 is not supported.',
      operation: { operationId: 'operation-very-long-identity', kind: 'edit_segment_batch', requestSchema: 2 },
    };
    render(<BatchRecoveryStatus recovery={recovery} onRetry={retry} />);
    const alert = screen.getByRole('alert');
    expect(alert.hasAttribute('data-native-recovery-surface')).toBe(true);
    const lead = alert.firstElementChild!;
    expect(lead.textContent).toContain('This batch operation format is not supported by this HouseCat version.');
    expect(lead.textContent).not.toContain('Schema 2 is not supported.');
    expect(lead.textContent).not.toContain('operation-very-long-identity');
    expect(alert.style.padding).toBe('8px 12px');
    const button = screen.getByRole('button', { name: 'Retry batch recovery' });
    expect(button.hasAttribute('data-native-recovery')).toBe(true);
    button.focus();
    expect(document.activeElement).toBe(button);
    fireEvent.click(button);
    expect(retry).toHaveBeenCalledOnce();

    const disclosure = screen.getByText('Show technical details').closest('details')!;
    expect(within(disclosure).getByText('Show technical details').hasAttribute('data-native-recovery-control')).toBe(true);
    expect(disclosure.open).toBe(false);
    fireEvent.click(within(disclosure).getByText('Show technical details'));
    expect(disclosure.open).toBe(true);
    expect(disclosure.textContent).toContain('operation-very-long-identity');
    expect(disclosure.textContent).toContain('Recovery detail: Schema 2 is not supported.');
    const technical = disclosure.querySelector('div')!;
    expect(technical.style.maxHeight).toBe('144px');
    expect(technical.style.overflow).toBe('auto');
  });

  it('reports active recovery as a compact status outside the workspace', () => {
    render(<BatchRecoveryStatus recovery={{ phase: 'recovering', projectId: 'p1', projectSessionToken: 4 }} onRetry={vi.fn()} />);
    const status = screen.getByRole('status');
    expect(status.textContent).toContain('before editing');
    expect(status.hasAttribute('inert')).toBe(false);
    expect(status.style.padding).toBe('8px 12px');
  });

  it('summarizes outcome categories while retaining exact identities and timestamps on demand', () => {
    const notices = [
      notice('grid-applied-operation', 'grid', {
        applied: { operation_id: 'grid-applied-operation', value: { changes: [change('segment-a'), change('segment-b')] } },
      }, '2026-09-08T15:39:28.510879700+00:00'),
      notice('undo-applied-operation', 'undo', {
        applied: { operation_id: 'undo-applied-operation', value: { changes: [change('segment-a'), change('segment-b', false)] } },
      }, '2026-09-08T15:39:28.519025300+00:00'),
      notice('conflicted-operation', 'direct', { conflict: { entity_ids: ['segment-c', 'segment-d'] } }, null),
      notice('rejected-operation', 'grid', { rejected: { code: 'invalid_scope', message: 'The scope changed.' } },
        '2026-09-08T15:39:28.524756300+00:00'),
    ];
    render(<BatchRecoveryStatus recovery={{
      phase: 'ready', projectId: 'p1', projectSessionToken: 5, notices,
      latestUndo: { operationId: 'grid-applied-operation', undoState: { state: 'undone', undo_operation_id: 'undo-applied-operation' } },
    }} onRetry={vi.fn()} />);

    const region = screen.getByRole('region', { name: 'Batch recovery status' });
    expect(region.textContent).toContain('Recovered 4 batch operations');
    expect(region.textContent).toContain('2 applied operations (3 changed of 4 targets)');
    expect(region.textContent).toContain('1 conflict (2 segments)');
    expect(region.textContent).toContain('1 rejection');
    expect(region.textContent).toContain('4 acknowledged · 1 acknowledgement timestamp unavailable');
    expect(region.textContent).toContain('The latest recovered propagation was undone.');

    const disclosure = within(region).getByText('Show technical details').closest('details')!;
    expect(disclosure.open).toBe(false);
    fireEvent.click(within(disclosure).getByText('Show technical details'));
    expect(disclosure.open).toBe(true);
    for (const exact of [
      'grid-applied-operation', 'undo-applied-operation', 'conflicted-operation', 'rejected-operation',
      '2026-09-08T15:39:28.510879700+00:00', 'segment-c', 'segment-d', 'invalid_scope', 'The scope changed.',
    ]) expect(disclosure.textContent).toContain(exact);
    expect(disclosure.textContent).toContain('Acknowledgement timestamp: unavailable');
    expect(disclosure.querySelector('div')!.style.maxHeight).toBe('144px');
  });

  it('counts a recovered notice as acknowledged when its exact timestamp is unavailable', () => {
    render(<BatchRecoveryStatus recovery={{
      phase: 'ready', projectId: 'p1', projectSessionToken: 8,
      notices: [notice('lost-ack-response', 'direct', {
        applied: { operation_id: 'lost-ack-response', value: { changes: [change('segment-a')] } },
      }, null)],
      latestUndo: null,
    }} onRetry={vi.fn()} />);
    const status = screen.getByRole('region', { name: 'Batch recovery status' });
    expect(status.textContent).toContain('1 acknowledged · 1 acknowledgement timestamp unavailable');
    expect(status.textContent).not.toContain('0 acknowledged');
  });

  it('dismisses the complete ready presentation without mutating recovered notices or undo state', () => {
    const recovery: BatchRecoveryPhase = {
      phase: 'ready', projectId: 'p1', projectSessionToken: 5,
      notices: [notice('original-operation', 'grid', {
        applied: { operation_id: 'original-operation', value: { changes: [] } },
      }, '2026-09-08T12:00:00Z')],
      latestUndo: { operationId: 'original-operation', undoState: { state: 'ready' } },
    };
    const before = structuredClone(recovery);
    const retry = vi.fn();
    render(<BatchRecoveryStatus recovery={recovery} onRetry={retry} />);
    expect(screen.getByText(/was undoable when recovery completed/)).not.toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
    expect(screen.queryByText(/Recovered 1 batch operation/)).toBeNull();
    expect(screen.queryByRole('region', { name: 'Batch recovery status' })).toBeNull();
    expect(screen.queryByText(/was undoable when recovery completed/)).toBeNull();
    expect(screen.queryByText('Show technical details')).toBeNull();
    expect(recovery).toEqual(before);
    expect(retry).not.toHaveBeenCalled();
  });

  it.each<[RecoveredUndoState, string, string]>([
    [{ state: 'conflicted', entity_ids: ['segment-a'] }, 'cannot be undone because 1 segment changed', 'segment-a'],
    [{ state: 'undone', undo_operation_id: 'undo-operation' }, 'was undone', 'undo-operation'],
  ])('keeps recovered undo state readable with exact identities in details', (undoState, wording, identity) => {
    render(<BatchRecoveryStatus recovery={{ phase: 'ready', projectId: 'p1', projectSessionToken: 6,
      notices: [], latestUndo: { operationId: 'original-operation', undoState } }} onRetry={vi.fn()} />);
    const status = screen.getByRole('region', { name: 'Batch recovery status' });
    expect(status.textContent).toContain(wording);
    const disclosure = within(status).getByText('Show technical details').closest('details')!;
    expect(disclosure.textContent).toContain('original-operation');
    expect(disclosure.textContent).toContain(identity);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
    expect(screen.queryByRole('region', { name: 'Batch recovery status' })).toBeNull();
  });

  it('allows an undo-only ready presentation to be dismissed', () => {
    render(<BatchRecoveryStatus recovery={{ phase: 'ready', projectId: 'p1', projectSessionToken: 5,
      notices: [], latestUndo: { operationId: 'original-operation', undoState: { state: 'ready' } },
    }} onRetry={vi.fn()} />);
    expect(screen.getByText('Batch recovery complete')).not.toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
    expect(screen.queryByRole('region', { name: 'Batch recovery status' })).toBeNull();
  });

  it('keeps the same presentation dismissed across object, ordering, and timestamp changes', () => {
    const recovery: Extract<BatchRecoveryPhase, { phase: 'ready' }> = {
      phase: 'ready', projectId: 'p1', projectSessionToken: 5,
      notices: [notice('a', 'grid', { conflict: { entity_ids: ['s1', 's2'] } }, null),
        notice('b', 'direct', { rejected: { code: 'scope', message: 'Scope changed' } }, null)],
      latestUndo: { operationId: 'original', undoState: { state: 'conflicted', entity_ids: ['s1', 's2'] } },
    };
    const view = render(<BatchRecoveryStatus recovery={recovery} onRetry={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
    view.rerender(<BatchRecoveryStatus recovery={{ ...recovery,
      notices: [...recovery.notices].reverse().map(value => ({ ...value, acknowledgedAt: '2026-09-09T00:00:00Z' })),
      latestUndo: { undoState: { entity_ids: ['s2', 's1'], state: 'conflicted' }, operationId: 'original' },
    }} onRetry={vi.fn()} />);
    expect(screen.queryByRole('region', { name: 'Batch recovery status' })).toBeNull();
  });

  it.each(['project', 'session', 'notice', 'undo identity', 'undo state', 'conflict identities', 'undo receipt identity'])('shows new recovery context after dismissal when %s changes', (change) => {
    const recovery: Extract<BatchRecoveryPhase, { phase: 'ready' }> = {
      phase: 'ready', projectId: 'p1', projectSessionToken: 5,
      notices: [notice('a', 'grid', { conflict: { entity_ids: ['s1'] } }, null)],
      latestUndo: { operationId: 'original', undoState: change === 'undo receipt identity'
        ? { state: 'undone', undo_operation_id: 'undo-a' } : { state: 'conflicted', entity_ids: ['s1'] } },
    };
    const view = render(<BatchRecoveryStatus recovery={recovery} onRetry={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
    const next = structuredClone(recovery);
    if (change === 'project') next.projectId = 'p2';
    if (change === 'session') next.projectSessionToken++;
    if (change === 'notice') next.notices.push(notice('b', 'undo', { rejected: { code: 'scope', message: 'Scope changed' } }, null));
    if (change === 'undo identity') next.latestUndo!.operationId = 'new-original';
    if (change === 'undo state') next.latestUndo!.undoState = { state: 'ready' };
    if (change === 'conflict identities') next.latestUndo!.undoState = { state: 'conflicted', entity_ids: ['s2'] };
    if (change === 'undo receipt identity') next.latestUndo!.undoState = { state: 'undone', undo_operation_id: 'undo-b' };
    view.rerender(<BatchRecoveryStatus recovery={next} onRetry={vi.fn()} />);
    expect(screen.getByRole('region', { name: 'Batch recovery status' })).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Dismiss summary' })).not.toBeNull();
  });

  it('never suppresses recovering or blocked controls after a completed summary is dismissed', () => {
    const context = { projectId: 'p1', projectSessionToken: 5 };
    const retry = vi.fn();
    const view = render(<BatchRecoveryStatus recovery={{ phase: 'ready', ...context,
      notices: [], latestUndo: { operationId: 'original', undoState: { state: 'ready' } },
    }} onRetry={retry} />);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
    view.rerender(<BatchRecoveryStatus recovery={{ phase: 'recovering', ...context }} onRetry={retry} />);
    expect(screen.getByRole('status').textContent).toContain('before editing');
    expect(screen.queryByRole('button', { name: 'Dismiss summary' })).toBeNull();
    view.rerender(<BatchRecoveryStatus recovery={{ phase: 'blocked', ...context, reason: 'unsupported', message: 'Upgrade required',
      operation: { operationId: 'unknown', kind: 'future', requestSchema: 2 },
    }} onRetry={retry} />);
    expect(screen.getByRole('alert')).not.toBeNull();
    fireEvent.click(screen.getByText('Show technical details'));
    expect(screen.getByText('Show technical details').closest('details')!.open).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Retry batch recovery' }));
    expect(retry).toHaveBeenCalledOnce();
    expect(screen.queryByRole('button', { name: 'Dismiss summary' })).toBeNull();
  });
});
