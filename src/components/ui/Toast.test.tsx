import { cleanup, render, screen, waitFor, act } from '@testing-library/react';
import { afterEach, it, expect, vi } from 'vitest';
import { useEffect } from 'react';
import { ToastProvider, useToast } from './Toast';

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it('restarts the dismissal lifecycle when a deduped toast is replaced near expiry', async () => {
  vi.useFakeTimers();

  function Trigger() {
    const { addToast } = useToast();
    useEffect(() => {
      addToast('Initial failure', { type: 'error', duration: 5000, dedupeKey: 'same-operation' });
      const replacementTimer = setTimeout(() => {
        addToast('Fresh failure', { type: 'error', duration: 5000, dedupeKey: 'same-operation' });
      }, 4999);
      return () => clearTimeout(replacementTimer);
    }, [addToast]);
    return null;
  }

  render(<ToastProvider><Trigger /></ToastProvider>);

  await act(async () => {
    await vi.advanceTimersByTimeAsync(4999);
  });
  expect(screen.getAllByRole('alert')).toHaveLength(1);
  expect(screen.getByRole('alert').textContent).toContain('Fresh failure');

  await act(async () => {
    await vi.advanceTimersByTimeAsync(1);
  });
  expect(screen.getByRole('alert').getAttribute('style')).toContain('opacity: 1');

  await act(async () => {
    await vi.advanceTimersByTimeAsync(4998);
  });
  expect(screen.getByRole('alert').getAttribute('style')).toContain('opacity: 1');

  await act(async () => {
    await vi.advanceTimersByTimeAsync(1);
  });
  expect(screen.getByRole('alert').getAttribute('style')).toContain('opacity: 0');

  await act(async () => {
    await vi.advanceTimersByTimeAsync(201);
  });
  expect(screen.queryByRole('alert')).toBeNull();
});

it('renders backend failures as visible toast alerts', async () => {
  function Trigger() {
    const { addToast } = useToast();
    useEffect(() => { addToast('Database is locked', { type: 'error', title: 'HouseCat command failed', duration: 0 }); }, [addToast]);
    return null;
  }
  render(<ToastProvider><Trigger /></ToastProvider>);
  await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('Database is locked'));
});

it('deduplicates stable operations and caps distinct visible toasts', async () => {
  function Trigger() {
    const { addToast } = useToast();
    useEffect(() => {
      for (let index = 0; index < 6; index += 1) {
        addToast(`Refresh ${index}`, { duration: 0, dedupeKey: `refresh-${index}` });
      }
      addToast('Latest refresh', { duration: 0, dedupeKey: 'refresh-5' });
    }, [addToast]);
    return null;
  }

  render(<ToastProvider><Trigger /></ToastProvider>);
  await waitFor(() => {
    const alerts = screen.getAllByRole('alert');
    expect(alerts).toHaveLength(5);
    expect(document.body.textContent).toContain('Latest refresh');
    expect(document.body.textContent).not.toContain('Refresh 0');
  });
});

it('keeps toasts without a stable operation key distinct', async () => {
  function Trigger() {
    const { addToast } = useToast();
    useEffect(() => {
      addToast('First operation failed', { type: 'error', duration: 0 });
      addToast('Second operation failed', { type: 'error', duration: 0 });
    }, [addToast]);
    return null;
  }

  render(<ToastProvider><Trigger /></ToastProvider>);
  await waitFor(() => {
    expect(screen.getAllByRole('alert')).toHaveLength(2);
  });
});

it('returns the stable id and moves a replaced toast to the most recent position', async () => {
  let firstId = '';
  let replacementId = '';
  function Trigger() {
    const { addToast } = useToast();
    useEffect(() => {
      firstId = addToast('First', { duration: 0, dedupeKey: 'same' });
      addToast('Other', { duration: 0, dedupeKey: 'other' });
      replacementId = addToast('Replacement', { duration: 0, dedupeKey: 'same' });
    }, [addToast]);
    return null;
  }

  render(<ToastProvider><Trigger /></ToastProvider>);
  await waitFor(() => expect(screen.getAllByRole('alert')).toHaveLength(2));
  expect(replacementId).toBe(firstId);
  const alerts = screen.getAllByRole('alert');
  expect(alerts[1]?.textContent).toContain('Replacement');
});

it('drops a capped key index when its toast is evicted', async () => {
  let firstId = '';
  let visibleAgainId = '';
  function Trigger() {
    const { addToast } = useToast();
    useEffect(() => {
      firstId = addToast('Evicted', { duration: 0, dedupeKey: 'evicted' });
      for (let index = 0; index < 5; index += 1) {
        addToast(`Other ${index}`, { duration: 0, dedupeKey: `other-${index}` });
      }
      const retry = setTimeout(() => {
        visibleAgainId = addToast('Visible again', { duration: 0, dedupeKey: 'evicted' });
      }, 0);
      return () => clearTimeout(retry);
    }, [addToast]);
    return null;
  }

  render(<ToastProvider><Trigger /></ToastProvider>);
  await waitFor(() => expect(screen.getByText('Visible again')).toBeTruthy());
  expect(visibleAgainId).not.toBe(firstId);
});
