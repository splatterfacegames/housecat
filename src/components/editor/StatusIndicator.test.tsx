import { useState } from 'react';
import { afterEach, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { StatusIndicator } from './StatusIndicator';
import { ToastProvider } from '../ui/Toast';
import { registerEditorAuthority } from '../../lib/editorAuthority';
import type { SegmentStatus } from '../../types';

afterEach(cleanup);

it('uses a keyboard menu to change status and restores trigger focus on Escape', async () => {
  function Harness() {
    const [status, setStatus] = useState<SegmentStatus>('draft');
    return <StatusIndicator status={status} onStatusChange={setStatus} />;
  }
  render(<Harness />);
  const trigger = screen.getByRole('button', { name: /Status: draft/ });
  fireEvent.click(trigger);
  expect(screen.getByRole('menu', { name: 'Segment status' })).toBeTruthy();
  fireEvent.keyDown(screen.getByRole('menuitem', { name: 'Translated' }), { key: 'ArrowDown' });
  expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Reviewed' }));
  fireEvent.click(document.activeElement!);
  expect(screen.getByRole('button', { name: /Status: reviewed/ })).toBeTruthy();
  fireEvent.click(trigger);
  fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
  await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
  expect(document.activeElement).toBe(trigger);
});

it('rechecks authority when an already-open status menu is invoked', async () => {
  let canEdit = true;
  const remove = registerEditorAuthority({ canEdit: () => canEdit, canSave: () => canEdit });
  function Harness() {
    const [status, setStatus] = useState<SegmentStatus>('draft');
    return <ToastProvider><StatusIndicator status={status} onStatusChange={setStatus} /></ToastProvider>;
  }
  try {
    render(<Harness />);
    fireEvent.click(screen.getByRole('button', { name: /Status: draft/ }));
    canEdit = false;
    fireEvent.click(screen.getByRole('menuitem', { name: 'Approved' }));
    expect(await screen.findByText('Use the editor window to change segment status.')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Status: draft/ })).toBeTruthy();
  } finally { remove(); }
});

it('keeps locked and disabled indicators read-only', () => {
  render(<><StatusIndicator status="draft" locked onStatusChange={() => { throw new Error('Locked'); }} /><StatusIndicator status="translated" disabled onStatusChange={() => { throw new Error('Disabled'); }} /></>);
  expect(screen.queryByRole('button')).toBeNull();
  expect(screen.queryByRole('menu')).toBeNull();
});

it('reports rejected status updates without an unhandled promise', async () => {
  render(<ToastProvider><StatusIndicator status="draft" onStatusChange={async () => { throw new Error('Status save failed'); }} /></ToastProvider>);
  fireEvent.click(screen.getByRole('button', { name: /Status: draft/ }));
  fireEvent.click(screen.getByRole('menuitem', { name: 'Approved' }));
  expect(await screen.findByText('Status save failed')).toBeTruthy();
});
