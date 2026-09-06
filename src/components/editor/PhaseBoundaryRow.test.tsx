import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { PhaseBoundaryRow } from './PhaseBoundaryRow';
import type { BoundaryStatus } from '../../types/voice';

const status: BoundaryStatus = {
  boundary: { id: 'b', project_id: 'p', file_id: 'f', character_id: 'c', phase_id: 'phase', from_idx: 1, from_segment_id: 's', note: null, decided_by: 'agent', created_at: '' },
  anchor: { status: 'anchored', effective_idx: 1, drifted: false },
};
afterEach(cleanup);

it('keeps boundary actions scoped to their row and disabled while a write is pending', () => {
  const onConfirm = vi.fn(), onClear = vi.fn(), parentClick = vi.fn();
  const row = (busy: boolean) => <div onClick={parentClick}><PhaseBoundaryRow status={status} phase={null} characterName="Miyako" onConfirm={onConfirm} onClear={onClear} busy={busy} /></div>;
  const { rerender } = render(row(true));
  fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
  fireEvent.click(screen.getByRole('button', { name: 'Remove' }));
  expect(onConfirm).not.toHaveBeenCalled();
  expect(onClear).not.toHaveBeenCalled();
  parentClick.mockClear();
  rerender(row(false));
  fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
  fireEvent.click(screen.getByRole('button', { name: 'Remove' }));
  expect(onConfirm).toHaveBeenCalledWith(status);
  expect(onClear).toHaveBeenCalledWith(status);
  expect(parentClick).not.toHaveBeenCalled();
});

it('does not offer confirmation when a boundary needs a new anchor', () => {
  render(<PhaseBoundaryRow status={{ ...status, anchor: { status: 'needs_reanchor' } }} phase={null} characterName="Miyako" onConfirm={vi.fn()} onClear={vi.fn()} />);
  expect(screen.queryByRole('button', { name: 'Confirm' })).toBeNull();
  expect(screen.getByText('Not in force — needs re-anchoring')).toBeTruthy();
});
