import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, it, expect } from 'vitest';
import { useEffect } from 'react';
import { ToastProvider, useToast } from './Toast';

afterEach(cleanup);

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
