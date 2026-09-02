import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { StoreNotifications } from './StoreNotifications';

const state = vi.hoisted(() => ({
  notifications: [
    { id: 'first', type: 'info' as const, title: 'First', message: 'one', duration: 5000 },
  ] as Array<{ id: string; type: 'info' | 'success' | 'warning' | 'error'; title: string; message: string; duration: number }>,
  removeNotification: vi.fn(),
}));

vi.mock('../../stores/uiStore', () => ({
  useUIStore: (selector: (value: typeof state) => unknown) => selector(state),
}));

beforeEach(() => {
  vi.useFakeTimers();
  state.notifications = [{ id: 'first', type: 'info', title: 'First', message: 'one', duration: 5000 }];
  state.removeNotification.mockReset();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it('does not extend existing notification timers after an unrelated notification is added', () => {
  const view = render(<StoreNotifications />);
  vi.advanceTimersByTime(4999);
  state.notifications = [
    ...state.notifications,
    { id: 'second', type: 'success', title: 'Second', message: 'two', duration: 5000 },
  ];
  view.rerender(<StoreNotifications />);

  vi.advanceTimersByTime(1);
  expect(state.removeNotification).toHaveBeenCalledWith('first');
  expect(screen.getByText('Second')).toBeTruthy();
});
