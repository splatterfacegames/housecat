import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/react';
import { CommandPalette } from './CommandPalette';
import { useUIStore } from '../../stores/uiStore';
import type { Command } from '../../hooks/useCommands';

const run = vi.fn();

let commands: Command[] = [];

vi.mock('../../hooks/useCommands', async () => {
  const actual = await vi.importActual<typeof import('../../hooks/useCommands')>(
    '../../hooks/useCommands'
  );
  return { ...actual, useCommands: () => commands };
});

const options = () => screen.getAllByRole('option');
const selected = () => options().find((o) => o.getAttribute('aria-selected') === 'true');
const dialog = () => screen.getByRole('dialog');

beforeEach(() => {
  run.mockClear();
  commands = [
    { id: 'a', title: 'Go to Editor', group: 'Navigation', run },
    { id: 'b', title: 'Go to Glossary', group: 'Navigation', run },
    { id: 'c', title: 'New Project…', group: 'Project', keywords: ['create'], run },
    { id: 'd', title: 'Toggle Sidebar', group: 'View', run },
  ];
  useUIStore.setState({ commandPaletteOpen: true, recentCommandIds: [] });
});

afterEach(() => {
  cleanup();
  useUIStore.setState({ commandPaletteOpen: false, recentCommandIds: [] });
});

describe('CommandPalette', () => {
  it('renders nothing while closed', () => {
    useUIStore.setState({ commandPaletteOpen: false });
    render(<CommandPalette />);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('lists every command grouped, with the first row selected and the input focused', () => {
    render(<CommandPalette />);
    expect(options()).toHaveLength(4);
    expect(selected()?.textContent).toBe('Go to Editor');
    expect(document.activeElement).toBe(screen.getByLabelText('Search commands'));
    expect(screen.getByText('Navigation')).toBeTruthy();
    expect(screen.getByText('Project')).toBeTruthy();
  });

  it('filters fuzzily on the title and on keywords', () => {
    render(<CommandPalette />);
    const input = screen.getByLabelText('Search commands');

    // "Toggle Sidebar" is also a subsequence match, but ranks below the
    // word-start match in "Go to Glossary".
    fireEvent.change(input, { target: { value: 'gls' } });
    expect(options().map((o) => o.textContent)).toEqual(['Go to Glossary', 'Toggle Sidebar']);

    fireEvent.change(input, { target: { value: 'create' } });
    expect(options().map((o) => o.textContent)).toEqual(['New Project…']);
  });

  it('shows an empty state when nothing matches', () => {
    render(<CommandPalette />);
    fireEvent.change(screen.getByLabelText('Search commands'), { target: { value: 'zzzz' } });
    expect(screen.queryAllByRole('option')).toHaveLength(0);
    expect(screen.getByText('No matching commands')).toBeTruthy();
  });

  it('wraps around with the arrow keys and jumps with Home/End', () => {
    render(<CommandPalette />);
    fireEvent.keyDown(dialog(), { key: 'ArrowDown' });
    expect(selected()?.textContent).toBe('Go to Glossary');

    fireEvent.keyDown(dialog(), { key: 'ArrowUp' });
    fireEvent.keyDown(dialog(), { key: 'ArrowUp' });
    expect(selected()?.textContent).toBe('Toggle Sidebar');

    fireEvent.keyDown(dialog(), { key: 'Home' });
    expect(selected()?.textContent).toBe('Go to Editor');

    fireEvent.keyDown(dialog(), { key: 'End' });
    expect(selected()?.textContent).toBe('Toggle Sidebar');
  });

  it('runs the highlighted command on Enter, closes and records it as recent', () => {
    render(<CommandPalette />);
    fireEvent.keyDown(dialog(), { key: 'ArrowDown' });
    fireEvent.keyDown(dialog(), { key: 'Enter' });

    expect(run).toHaveBeenCalledTimes(1);
    expect(useUIStore.getState().commandPaletteOpen).toBe(false);
    expect(useUIStore.getState().recentCommandIds).toEqual(['b']);
  });

  it('closes on Escape without running anything', () => {
    render(<CommandPalette />);
    fireEvent.keyDown(dialog(), { key: 'Escape' });
    expect(run).not.toHaveBeenCalled();
    expect(useUIStore.getState().commandPaletteOpen).toBe(false);
  });

  it('surfaces recent commands first while the query is empty', () => {
    useUIStore.setState({ recentCommandIds: ['d', 'c'] });
    render(<CommandPalette />);

    expect(options().map((o) => o.textContent)).toEqual([
      'Toggle Sidebar',
      'New Project…',
      'Go to Editor',
      'Go to Glossary',
    ]);
    expect(screen.getByText('Recent')).toBeTruthy();
  });
});
