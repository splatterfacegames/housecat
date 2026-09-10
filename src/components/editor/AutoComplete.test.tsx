import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const glossaryLookup = vi.hoisted(() => vi.fn());
const state = vi.hoisted(() => ({
  editor: {
    currentSegment: { id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: 'hello' },
    selectionGeneration: 1,
  },
  tm: {
    currentMatches: [{ tu: { id: 'tu-a', source: 'Hello', target: 'Bonjour' }, match_percentage: 100 }],
    matchRequest: { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1, token: 'request-a', status: 'ready' as 'ready' | 'pending' },
  },
  project: { id: 'project-a', settings: { glossary_ids: [] as string[] } },
}));

vi.mock('../../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }),
}));
vi.mock('../../stores/tmStore', () => ({
  useTmStore: Object.assign(() => state.tm, { getState: () => state.tm }),
  isTmMatchOwnedBy: (request: typeof state.tm.matchRequest, owner: { projectId: string; fileId: string; segmentId: string; selectionGeneration: number; requestToken: string | null }) =>
    Boolean(request && owner && request.status === 'ready' && request.token === owner.requestToken && request.projectId === owner.projectId && request.fileId === owner.fileId && request.segmentId === owner.segmentId && request.selectionGeneration === owner.selectionGeneration),
}));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({ currentProject: state.project }), {
    getState: () => ({ currentProject: state.project }),
  }),
}));
vi.mock('../../lib/api', () => ({ glossaryApi: { recognizeTerms: glossaryLookup } }));

import { AutoComplete } from './AutoComplete';

beforeEach(() => {
  state.editor.currentSegment = { id: 'segment-a', project_id: 'project-a', file_id: 'file-a', source: 'hello' };
  state.editor.selectionGeneration = 1;
  state.tm.currentMatches = [{ tu: { id: 'tu-a', source: 'Hello', target: 'Bonjour' }, match_percentage: 100 }];
  state.tm.matchRequest = { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1, token: 'request-a', status: 'ready' };
  state.project.settings.glossary_ids = [];
  glossaryLookup.mockReset();
  glossaryLookup.mockResolvedValue({ entries: [], sourceHits: [], targetHits: [] });
});

afterEach(cleanup);

it('does not select an autocomplete item after the segment request ownership changes', () => {
  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);

  state.editor.currentSegment = { id: 'segment-b', project_id: 'project-a', file_id: 'file-b', source: 'hello' };
  state.editor.selectionGeneration = 2;
  state.tm.currentMatches = [];
  state.tm.matchRequest = { projectId: 'project-a', fileId: 'file-b', segmentId: 'segment-b', selectionGeneration: 2, token: 'request-b', status: 'pending' };
  fireEvent.keyDown(window, { key: 'Enter' });

  expect(onSelect).not.toHaveBeenCalled();
});

it('uses the current authorized target when the same TM unit is refreshed', () => {
  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
  state.tm.currentMatches = [{ tu: { id: 'tu-a', source: 'Hello', target: 'Bonjour refreshed' }, match_percentage: 100 }];

  fireEvent.click(document.querySelector('[data-index="0"]')!);

  expect(onSelect).toHaveBeenCalledWith('Bonjour refreshed', expect.objectContaining({ matchId: 'tu-a' }));
});

it('rejects a stale translation-history item when the same segment starts a new TM request', () => {
  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
  state.tm.matchRequest = { projectId: 'project-a', fileId: 'file-a', segmentId: 'segment-a', selectionGeneration: 1, token: 'request-b', status: 'ready' };

  fireEvent.keyDown(window, { key: 'Enter' });

  expect(onSelect).not.toHaveBeenCalled();
});

it('does not consume modified Enter or Tab chords', () => {
  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);

  fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
  fireEvent.keyDown(window, { key: 'Tab', shiftKey: true });

  expect(onSelect).not.toHaveBeenCalled();
});

it.each(['Enter', 'Tab', 'ArrowDown', 'ArrowUp', 'Escape'])(
  'leaves composing %s to the IME without selecting, closing, preventing, or moving the popup',
  (key) => {
    const onSelect = vi.fn();
    const onClose = vi.fn();
    render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={onClose} position={{ top: 0, left: 0 }} />);

    const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, isComposing: true });
    window.dispatchEvent(event);

    expect(event.defaultPrevented).toBe(false);
    expect(onSelect).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    expect((document.querySelector('[data-index="0"]') as HTMLElement).style.backgroundColor).toBe('rgba(59, 130, 246, 0.1)');
  },
);

it('treats legacy keyCode 229 as composition ownership', () => {
  const onSelect = vi.fn();
  const onClose = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={onClose} position={{ top: 0, left: 0 }} />);

  const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
  Object.defineProperty(event, 'keyCode', { value: 229 });
  window.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(false);
  expect(onSelect).not.toHaveBeenCalled();
  expect(onClose).not.toHaveBeenCalled();
});

it('returns normal acceptance ownership after composition ends', () => {
  const onSelect = vi.fn();
  const onClose = vi.fn();
  const view = render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={onClose} position={{ top: 0, left: 0 }} compositionActive />);

  const composingEvent = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
  window.dispatchEvent(composingEvent);
  expect(composingEvent.defaultPrevented).toBe(false);
  expect(onSelect).not.toHaveBeenCalled();

  view.rerender(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={onClose} position={{ top: 0, left: 0 }} compositionActive={false} />);
  const ordinaryEvent = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
  window.dispatchEvent(ordinaryEvent);

  expect(ordinaryEvent.defaultPrevented).toBe(true);
  expect(onSelect).toHaveBeenCalledTimes(1);
});

it('does not retain composition ownership after the popup is disposed', () => {
  const stale = render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={vi.fn()} onClose={vi.fn()} position={{ top: 0, left: 0 }} compositionActive />);
  stale.unmount();

  const onSelect = vi.fn();
  render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
  const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
  window.dispatchEvent(event);

  expect(event.defaultPrevented).toBe(true);
  expect(onSelect).toHaveBeenCalledTimes(1);
});

it('keeps only the newest glossary request actionable when settings change on one segment', async () => {
  let resolveA!: (value: { entries: unknown[] }) => void;
  let resolveB!: (value: { entries: unknown[] }) => void;
  glossaryLookup
    .mockReturnValueOnce(new Promise(resolve => { resolveA = resolve; }))
    .mockReturnValueOnce(new Promise(resolve => { resolveB = resolve; }));
  state.project.settings.glossary_ids = ['g1'];
  const onSelect = vi.fn();
  const view = render(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
  state.project.settings.glossary_ids = ['g2'];
  view.rerender(<AutoComplete isOpen currentText="" cursorPosition={0} onSelect={onSelect} onClose={vi.fn()} position={{ top: 0, left: 0 }} />);
  resolveB({ entries: [{ id: 'g2', source_term: 'hello', target_term: 'salut' }] });
  await waitFor(() => expect(document.body.textContent).toContain('salut'));
  resolveA({ entries: [{ id: 'g1', source_term: 'hello', target_term: 'bonjour' }] });
  await Promise.resolve();
  expect(document.body.textContent).toContain('salut');
  expect(document.body.textContent).not.toContain('bonjour');
});
