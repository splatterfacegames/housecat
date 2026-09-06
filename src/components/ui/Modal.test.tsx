import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Modal } from './Modal';

afterEach(() => { cleanup(); document.body.style.overflow = ''; });

describe('Modal keyboard ownership', () => {
  it('does not let editor shortcuts reach window handlers behind a dialog', () => {
    const shortcut = vi.fn();
    window.addEventListener('keydown', shortcut);
    try {
      render(<Modal isOpen onClose={() => {}}><input aria-label="Modal field" /></Modal>);
      fireEvent.keyDown(screen.getByLabelText('Modal field'), { key: 's', ctrlKey: true });
      expect(shortcut).not.toHaveBeenCalled();
    } finally { window.removeEventListener('keydown', shortcut); }
  });
  it('wraps Tab and Shift+Tab and excludes hidden and disabled controls', () => {
    render(<Modal isOpen onClose={() => {}} title="Example" showCloseButton={false}>
      <button>First</button><button disabled>Disabled</button><div hidden><button>Hidden</button></div><button>Last</button>
    </Modal>);
    const first = screen.getByText('First');
    const last = screen.getByText('Last');
    last.focus();
    fireEvent.keyDown(last, { key: 'Tab' });
    expect(document.activeElement).toBe(first);
    fireEvent.keyDown(first, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(last);
  });

  it('keeps focus in an empty dialog and redirects outside focus', () => {
    render(<><button>Outside</button><Modal isOpen onClose={() => {}} title="Empty" showCloseButton={false}>Text</Modal></>);
    const dialog = screen.getByRole('dialog');
    dialog.focus();
    expect(fireEvent.keyDown(dialog, { key: 'Tab' })).toBe(false);
    screen.getByText('Outside').focus();
    expect(document.activeElement).toBe(dialog);
  });

  it('respects consumed Escape and composition, and consumes handled Escape', () => {
    const close = vi.fn();
    render(<Modal isOpen onClose={close}><input aria-label="Input" onKeyDown={event => { if (event.key === 'Escape') event.preventDefault(); }} /></Modal>);
    fireEvent.keyDown(screen.getByLabelText('Input'), { key: 'Escape' });
    fireEvent.keyDown(document, { key: 'Escape', isComposing: true });
    fireEvent.keyDown(document, { key: 'Escape', keyCode: 229 });
    expect(close).not.toHaveBeenCalled();
    expect(fireEvent.keyDown(document, { key: 'Escape' })).toBe(false);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it('restores the opener without stealing focus when the callback changes', () => {
    const opener = document.createElement('button');
    document.body.append(opener);
    opener.focus();
    const view = render(<Modal isOpen onClose={() => {}}><input aria-label="Editing" /></Modal>);
    const input = screen.getByLabelText('Editing');
    input.focus();
    view.rerender(<Modal isOpen onClose={() => {}}><input aria-label="Editing" /></Modal>);
    expect(document.activeElement).toBe(input);
    view.unmount();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it('restores the opener when a child requests autofocus', () => {
    const opener = document.createElement('button');
    document.body.append(opener);
    opener.focus();
    const view = render(<Modal isOpen onClose={() => {}}><input autoFocus /></Modal>);
    view.unmount();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it('only closes the top modal and preserves scroll locking until all open dialogs close', () => {
    document.body.style.overflow = 'scroll';
    const lowerClose = vi.fn();
    const upperClose = vi.fn();
    const lower = render(<Modal isOpen onClose={lowerClose} title="Lower"><button>Lower action</button></Modal>);
    const upper = render(<Modal isOpen onClose={upperClose} title="Upper">Upper body</Modal>);
    render(<Modal isOpen={false} onClose={() => {}}>Closed</Modal>).unmount();
    expect(document.body.style.overflow).toBe('hidden');
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(upperClose).toHaveBeenCalledTimes(1);
    expect(lowerClose).not.toHaveBeenCalled();
    const dialogs = screen.getAllByRole('dialog');
    expect(dialogs[0]?.getAttribute('aria-labelledby')).not.toBe(dialogs[1]?.getAttribute('aria-labelledby'));
    upper.unmount();
    expect(document.body.style.overflow).toBe('hidden');
    lower.unmount();
    expect(document.body.style.overflow).toBe('scroll');
  });

  it('does not let Escape pass through a top modal that disables dismissal', () => {
    const close = vi.fn();
    render(<Modal isOpen onClose={close}>Lower</Modal>);
    render(<Modal isOpen closeOnEscape={false} onClose={close}>Upper</Modal>);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(close).not.toHaveBeenCalled();
  });
});
