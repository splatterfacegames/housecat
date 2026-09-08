import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { BatchRecoveryPhase } from '../../types/batchRecovery';
import { BatchRecoveryStatus } from './BatchRecoveryStatus';

describe('BatchRecoveryStatus', () => {
  it('keeps unsupported recovery visible and offers an accessible retry', () => {
    const retry = vi.fn();
    const recovery: BatchRecoveryPhase = {
      phase: 'blocked', projectId: 'p1', projectSessionToken: 3,
      reason: 'unsupported', message: 'Schema 2 is not supported.',
      operation: { operationId: 'operation-1', kind: 'edit_segment_batch', requestSchema: 2 },
    };
    render(<BatchRecoveryStatus recovery={recovery} onRetry={retry} />);
    expect(screen.getByRole('alert')).toHaveTextContent('Upgrade HouseCat');
    const button = screen.getByRole('button', { name: 'Retry batch recovery' });
    expect(button).toHaveAttribute('data-native-recovery');
    button.focus();
    expect(button).toHaveFocus();
    fireEvent.click(button);
    expect(retry).toHaveBeenCalledOnce();
    expect(screen.getByRole('alert')).toHaveTextContent('operation-1');
  });

  it('reports active recovery as status outside the workspace', () => {
    render(<BatchRecoveryStatus recovery={{ phase: 'recovering', projectId: 'p1', projectSessionToken: 4 }} onRetry={vi.fn()} />);
    expect(screen.getByRole('status')).toHaveTextContent('before editing');
    expect(screen.getByRole('status')).not.toHaveAttribute('inert');
  });

  it('dismisses only the session summary and retains exact undo status', () => {
    const recovery: BatchRecoveryPhase = {
      phase: 'ready', projectId: 'p1', projectSessionToken: 5,
      notices: [{
        operationId: 'original-operation', kind: 'grid', acknowledgedAt: '2026-09-08T12:00:00Z',
        outcome: { applied: { operation_id: 'original-operation', value: { changes: [] } } },
      }],
      latestUndo: { operationId: 'original-operation', undoState: { state: 'ready' } },
    };
    render(<BatchRecoveryStatus recovery={recovery} onRetry={vi.fn()} />);
    expect(screen.getByText(/Grid propagation original-operation/)).toBeInTheDocument();
    expect(screen.getByText(/Acknowledged 2026-09-08T12:00:00Z/)).toBeInTheDocument();
    expect(screen.getByText(/original-operation.*was undoable when recovery completed/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss recovery summary' }));
    expect(screen.queryByText(/Grid propagation original-operation/)).not.toBeInTheDocument();
    expect(screen.getByText(/original-operation.*was undoable when recovery completed/)).toBeInTheDocument();
  });

  it.each([
    [{ state: 'conflicted', entity_ids: ['segment-a'] } as const, 'cannot be undone', 'segment-a'],
    [{ state: 'undone', undo_operation_id: 'undo-operation' } as const, 'was undone', 'undo-operation'],
  ])('keeps recovered undo state visible', (undoState, wording, identity) => {
    render(<BatchRecoveryStatus recovery={{ phase: 'ready', projectId: 'p1', projectSessionToken: 6,
      notices: [], latestUndo: { operationId: 'original-operation', undoState } }} onRetry={vi.fn()} />);
    const status = screen.getByRole('region', { name: 'Batch recovery status' });
    expect(status).toHaveTextContent(wording);
    expect(status).toHaveTextContent(identity);
  });
});
