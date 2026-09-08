import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { RecoveredUndoState } from '../../types/batchOperation';
import type { BatchRecoveryPhase } from '../../types/batchRecovery';
import { BatchRecoveryStatus } from './BatchRecoveryStatus';

afterEach(cleanup);

describe('BatchRecoveryStatus', () => {
  it('keeps unsupported recovery visible and offers an accessible retry', () => {
    const retry = vi.fn();
    const recovery: BatchRecoveryPhase = {
      phase: 'blocked', projectId: 'p1', projectSessionToken: 3,
      reason: 'unsupported', message: 'Schema 2 is not supported.',
      operation: { operationId: 'operation-1', kind: 'edit_segment_batch', requestSchema: 2 },
    };
    render(<BatchRecoveryStatus recovery={recovery} onRetry={retry} />);
    expect(screen.getByRole('alert').textContent).toContain('Upgrade HouseCat');
    const button = screen.getByRole('button', { name: 'Retry batch recovery' });
    expect(button.hasAttribute('data-native-recovery')).toBe(true);
    button.focus();
    expect(document.activeElement).toBe(button);
    fireEvent.click(button);
    expect(retry).toHaveBeenCalledOnce();
    expect(screen.getByRole('alert').textContent).toContain('operation-1');
  });

  it('reports active recovery as status outside the workspace', () => {
    render(<BatchRecoveryStatus recovery={{ phase: 'recovering', projectId: 'p1', projectSessionToken: 4 }} onRetry={vi.fn()} />);
    expect(screen.getByRole('status').textContent).toContain('before editing');
    expect(screen.getByRole('status').hasAttribute('inert')).toBe(false);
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
    expect(screen.getByText(/Grid propagation original-operation/)).not.toBeNull();
    expect(screen.getByText(/Acknowledged 2026-09-08T12:00:00Z/)).not.toBeNull();
    expect(screen.getByText(/original-operation.*was undoable when recovery completed/)).not.toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss recovery summary' }));
    expect(screen.queryByText(/Grid propagation original-operation/)).toBeNull();
    expect(screen.getByText(/original-operation.*was undoable when recovery completed/)).not.toBeNull();
  });

  it.each<[RecoveredUndoState, string, string]>([
    [{ state: 'conflicted', entity_ids: ['segment-a'] }, 'cannot be undone', 'segment-a'],
    [{ state: 'undone', undo_operation_id: 'undo-operation' }, 'was undone', 'undo-operation'],
  ])('keeps recovered undo state visible', (undoState, wording, identity) => {
    render(<BatchRecoveryStatus recovery={{ phase: 'ready', projectId: 'p1', projectSessionToken: 6,
      notices: [], latestUndo: { operationId: 'original-operation', undoState } }} onRetry={vi.fn()} />);
    const status = screen.getByRole('region', { name: 'Batch recovery status' });
    expect(status.textContent).toContain(wording);
    expect(status.textContent).toContain(identity);
  });
});
