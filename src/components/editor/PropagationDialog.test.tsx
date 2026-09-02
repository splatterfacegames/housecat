import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  editor: {
    selectionOwnerToken: 'selection-a',
    propagateTranslation: vi.fn(),
    undoLastPropagation: vi.fn(),
  },
  project: {
    currentProject: { id: 'project-a' },
    currentFile: null as { id: string; project_id: string } | null,
    sessionToken: 1,
  },
  toast: {
    success: vi.fn(), warning: vi.fn(), error: vi.fn(),
  },
}));

vi.mock('../../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }),
}));
vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({
    getProjectSessionToken: () => state.project.sessionToken,
  }), { getState: () => ({
    currentProject: state.project.currentProject,
    currentFile: state.project.currentFile,
    getProjectSessionToken: () => state.project.sessionToken,
  }) }),
}));
vi.mock('../ui/Toast', () => ({ toast: state.toast }));

import { PropagationDialog } from './PropagationDialog';

const source = { id: 'source-a', project_id: 'project-a', file_id: 'file-a', source: 'Hello', target: 'Bonjour', segment_number: 0, metadata: {} } as never;
const target = { id: 'target-a', project_id: 'project-a', file_id: 'file-a', source: 'Hello', target: '', segment_number: 1, metadata: {} } as never;

describe('PropagationDialog ownership', () => {
  beforeEach(() => {
    state.editor.selectionOwnerToken = 'selection-a';
    state.editor.propagateTranslation.mockReset();
    state.editor.undoLastPropagation.mockReset();
    state.project.currentFile = null;
    state.project.sessionToken = 1;
    state.toast.success.mockReset();
    state.toast.warning.mockReset();
    state.toast.error.mockReset();
  });

  afterEach(cleanup);

  it('allows project-wide propagation when no file scope is active', async () => {
    state.editor.propagateTranslation.mockResolvedValue({ count: 1, failed: 0, operationToken: 'prop-1' });
    const onClose = vi.fn();
    render(<PropagationDialog isOpen onClose={onClose} sourceSegment={source} identicalSegments={[target]} />);

    fireEvent.click(screen.getByRole('button', { name: /Propagate to 1 segment/i }));
    await waitFor(() => expect(state.editor.propagateTranslation).toHaveBeenCalledWith('source-a', ['target-a']));
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(state.toast.success).toHaveBeenCalledTimes(1);
  });

  it('suppresses an old completion after close and reopen', async () => {
    let resolvePropagation!: (result: unknown) => void;
    state.editor.propagateTranslation.mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));
    const onClose = vi.fn();
    const view = render(<PropagationDialog isOpen onClose={onClose} sourceSegment={source} identicalSegments={[target]} />);

    fireEvent.click(screen.getByRole('button', { name: /Propagate to 1 segment/i }));
    view.rerender(<PropagationDialog isOpen={false} onClose={onClose} sourceSegment={source} identicalSegments={[target]} />);
    view.rerender(<PropagationDialog isOpen onClose={onClose} sourceSegment={source} identicalSegments={[target]} />);
    await act(async () => { resolvePropagation({ count: 1, failed: 0, operationToken: 'old' }); });

    expect(onClose).not.toHaveBeenCalled();
    expect(state.toast.success).not.toHaveBeenCalled();
  });

  it('binds Undo to its completion instead of the mutable global record', async () => {
    state.editor.propagateTranslation
      .mockResolvedValueOnce({ count: 1, failed: 0, operationToken: 'prop-1' })
      .mockResolvedValueOnce({ count: 1, failed: 0, operationToken: 'prop-2' });
    const view = render(<PropagationDialog isOpen onClose={vi.fn()} sourceSegment={source} identicalSegments={[target]} />);

    fireEvent.click(screen.getByRole('button', { name: /Propagate to 1 segment/i }));
    await waitFor(() => expect(state.toast.success).toHaveBeenCalledTimes(1));
    const firstUndo = state.toast.success.mock.calls[0]?.[1]?.action?.onClick as (() => void) | undefined;
    expect(firstUndo).toBeTypeOf('function');

    view.rerender(<PropagationDialog isOpen onClose={vi.fn()} sourceSegment={source} identicalSegments={[target]} />);
    fireEvent.click(screen.getByRole('button', { name: /Propagate to 1 segment/i }));
    await waitFor(() => expect(state.toast.success).toHaveBeenCalledTimes(2));
    firstUndo?.();

    expect(state.editor.undoLastPropagation).not.toHaveBeenCalled();
  });

  it('keeps a valid Undo action usable after the dialog closes', async () => {
    state.editor.propagateTranslation.mockResolvedValue({ count: 1, failed: 0, operationToken: 'prop-close' });
    state.editor.undoLastPropagation.mockResolvedValue(undefined);
    let open = true;
    const view = render(<PropagationDialog isOpen={open} onClose={() => {
      open = false;
      view.rerender(<PropagationDialog isOpen={open} onClose={() => undefined} sourceSegment={source} identicalSegments={[target]} />);
    }} sourceSegment={source} identicalSegments={[target]} />);

    fireEvent.click(screen.getByRole('button', { name: /Propagate to 1 segment/i }));
    await waitFor(() => expect(state.toast.success).toHaveBeenCalledTimes(1));
    const undo = state.toast.success.mock.calls[0]?.[1]?.action?.onClick as (() => void) | undefined;
    await act(async () => { undo?.(); });

    expect(state.editor.undoLastPropagation).toHaveBeenCalledWith(expect.objectContaining({ operationToken: 'prop-close' }));
  });
});
