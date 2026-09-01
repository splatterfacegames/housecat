import { render, screen, waitFor } from '@testing-library/react';
import { it, expect } from 'vitest';
import { useEffect } from 'react';
import { ToastProvider, useToast } from './Toast';

it('renders backend failures as visible toast alerts', async () => {
  function Trigger() {
    const { addToast } = useToast();
    useEffect(() => { addToast('Database is locked', { type: 'error', title: 'HouseCat command failed', duration: 0 }); }, [addToast]);
    return null;
  }
  render(<ToastProvider><Trigger /></ToastProvider>);
  await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('Database is locked'));
});
