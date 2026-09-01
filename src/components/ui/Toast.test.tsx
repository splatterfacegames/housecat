import { render, screen, waitFor } from '@testing-library/react';
import { useEffect } from 'react';
import { ToastProvider, toast } from './Toast';

it('renders backend failures as visible toast alerts', async () => {
  function Trigger() {
    useEffect(() => { toast.error('Database is locked', { title: 'HouseCat command failed', duration: 0 }); }, []);
    return null;
  }
  render(<ToastProvider><Trigger /></ToastProvider>);
  await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('Database is locked'));
});
