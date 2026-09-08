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

  it('dismisses only the summary and keeps historical exact undo context available', () => {
    const recovery: BatchRecoveryPhase = {
      phase: 'ready', projectId: 'p1', projectSessionToken: 5,
      notices: [notice('original-operation', 'grid', {
        applied: { operation_id: 'original-operation', value: { changes: [] } },
      }, '2026-09-08T12:00:00Z')],
      latestUndo: { operationId: 'original-operation', undoState: { state: 'ready' } },
    };
    render(<BatchRecoveryStatus recovery={recovery} onRetry={vi.fn()} />);
    expect(screen.getByText(/was undoable when recovery completed/)).not.toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss summary' }));
    expect(screen.queryByText(/Recovered 1 batch operation/)).toBeNull();
    expect(screen.getByText(/was undoable when recovery completed/)).not.toBeNull();
    const disclosure = screen.getByText('Show technical details').closest('details')!;
    expect(disclosure.textContent).toContain('original-operation');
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
  });
});
