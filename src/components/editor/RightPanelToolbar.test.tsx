import { afterEach, beforeEach, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { EditorTools } from './RightPanelToolbar';
import { useUIStore } from '../../stores/uiStore';
import { Modal } from '../ui/Modal';
import { useState } from 'react';

beforeEach(() => useUIStore.setState({ rightPanelOpen: true, activeRightPanel: 'tm' }));
afterEach(cleanup);

it('keeps narrow tools closed until requested, restores focus, and preserves desktop visibility', () => {
  render(<EditorTools compact width={320}><button>Insert match</button></EditorTools>);
  expect(screen.queryByRole('dialog')).toBeNull();
  const opener = screen.getByRole('button', { name: 'TM Matches' });
  opener.focus();
  fireEvent.click(opener);
  expect(screen.getByRole('dialog', { name: 'TM Matches' })).toBeTruthy();
  fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(document.activeElement).toBe(opener);
  expect(useUIStore.getState().rightPanelOpen).toBe(true);
});

it('selects a narrow tool without opening a previously hidden desktop panel', () => {
  useUIStore.setState({ rightPanelOpen: false });
  const view = render(<EditorTools compact width={320}>Tool content</EditorTools>);
  fireEvent.click(screen.getByRole('button', { name: 'Glossary' }));
  expect(screen.getByRole('dialog', { name: 'Glossary' })).toBeTruthy();
  expect(useUIStore.getState().rightPanelOpen).toBe(false);
  fireEvent.click(screen.getByRole('dialog').parentElement!);
  expect(screen.queryByRole('dialog')).toBeNull();
  view.rerender(<EditorTools compact={false} width={320}>Tool content</EditorTools>);
  expect(screen.queryByText('Tool content')).toBeNull();
});

it('does not reopen a drawer when crossing responsive widths', () => {
  const view = render(<EditorTools compact width={320}>Tool content</EditorTools>);
  fireEvent.click(screen.getByRole('button', { name: 'TM Matches' }));
  view.rerender(<EditorTools compact={false} width={320}>Tool content</EditorTools>);
  expect(screen.getByRole('region', { name: 'TM Matches' })).toBeTruthy();
  view.rerender(<EditorTools compact width={320}>Tool content</EditorTools>);
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('uses right placement without changing default dialog placement', () => {
  const view = render(<Modal isOpen title="Tools" placement="right" onClose={() => {}}>Tools</Modal>);
  const drawer = screen.getByRole('dialog');
  expect(drawer.parentElement!.style.justifyContent).toBe('flex-end');
  expect(drawer.style.height).toBe('calc(100dvh - 32px)');
  view.rerender(<Modal isOpen title="Tools" onClose={() => {}}>Tools</Modal>);
  expect(screen.getByRole('dialog').parentElement!.style.justifyContent).toBe('center');
  expect(screen.getByRole('dialog').style.height).toBe('');
});

it('closes a tool-owned modal before its enclosing drawer', () => {
  function ToolContent() {
    const [open, setOpen] = useState(false);
    return <><button onClick={() => setOpen(true)}>Add term</button><Modal isOpen={open} title="Add term" onClose={() => setOpen(false)}>Term form</Modal></>;
  }
  render(<EditorTools compact width={320}><ToolContent /></EditorTools>);
  fireEvent.click(screen.getByRole('button', { name: 'Glossary' }));
  screen.getByRole('button', { name: 'Add term' }).focus();
  fireEvent.click(screen.getByRole('button', { name: 'Add term' }));
  expect(screen.getAllByRole('dialog')).toHaveLength(2);
  fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
  expect(screen.queryByRole('dialog', { name: 'Add term' })).toBeNull();
  expect(screen.getByRole('dialog', { name: 'Glossary' })).toBeTruthy();
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Add term' }));
});
