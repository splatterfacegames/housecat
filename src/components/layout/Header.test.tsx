import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { Header } from './Header';
import { useUIStore } from '../../stores/uiStore';

describe('header actions', () => {
  beforeEach(() => useUIStore.setState({ keyboardShortcutsModalOpen: false, settingsModalOpen: false, newProjectModalOpen: false }));
  afterEach(cleanup);

  it('opens keyboard help from the Help control', () => {
    render(<Header />);
    fireEvent.click(screen.getByRole('button', { name: 'Help' }));
    expect(useUIStore.getState().keyboardShortcutsModalOpen).toBe(true);
  });

  it('retains working Create and Settings actions without inert app or notification controls', () => {
    render(<Header />);
    expect(screen.queryByRole('button', { name: 'Apps' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Notifications' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Create' }));
    expect(useUIStore.getState().newProjectModalOpen).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    expect(useUIStore.getState().settingsModalOpen).toBe(true);
  });
});
