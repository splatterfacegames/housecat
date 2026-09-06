import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { SegmentContextMenu } from './SegmentContextMenu';

afterEach(cleanup);

function mount(overrides = {}) {
  const callbacks = {
    onClose: vi.fn(), onCopySource: vi.fn(), onPropagate: vi.fn(),
    onToggleLock: vi.fn(), onConfirm: vi.fn(), onClearTarget: vi.fn(),
    onBatchTranslate: vi.fn(), onMarkPhaseBoundary: vi.fn(),
  };
  render(<SegmentContextMenu position={{ x: 40, y: 40 }} hasTranslation
    isLocked={false} identicalCount={2} {...callbacks} {...overrides} />);
  return callbacks;
}

it('exposes an accessible menu and routes the selected domain action once', () => {
  const callbacks = mount();
  expect(screen.getByRole('menu')).toBeTruthy();
  fireEvent.click(screen.getByRole('menuitem', { name: /Mark phase boundary/ }));
  expect(callbacks.onMarkPhaseBoundary).toHaveBeenCalledOnce();
  expect(callbacks.onClose).toHaveBeenCalled();
  expect(callbacks.onConfirm).not.toHaveBeenCalled();
});

it('keeps unavailable translation actions disabled while allowing unlock', () => {
  const callbacks = mount({ hasTranslation: false, identicalCount: 0, isLocked: true });
  for (const name of [/Propagate/, /Confirm segment/, /Clear target/]) {
    const action = screen.getByRole('menuitem', { name });
    expect(action.getAttribute('aria-disabled') === 'true' || action.hasAttribute('disabled')).toBe(true);
    fireEvent.click(action);
  }
  expect(callbacks.onPropagate).not.toHaveBeenCalled();
  expect(callbacks.onConfirm).not.toHaveBeenCalled();
  expect(callbacks.onClearTarget).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('menuitem', { name: 'Unlock segment' }));
  expect(callbacks.onToggleLock).toHaveBeenCalledOnce();
});

it('does not dismiss composition Escape, then dismisses ordinary Escape', () => {
  const callbacks = mount();
  const menu = screen.getByRole('menu');
  fireEvent.keyDown(menu, { key: 'Escape', isComposing: true });
  expect(callbacks.onClose).not.toHaveBeenCalled();
  fireEvent.keyDown(menu, { key: 'Escape' });
  expect(callbacks.onClose).toHaveBeenCalledOnce();
});
