import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { GridPropagationOutcome, GridPropagationResult, UndoablePropagation, useEditorStore } from '../../stores/editorStore';
import type { BatchEditResponse } from '../../types/batchOperation';
import { registerEditorAuthority } from '../../lib/editorAuthority';

type GridOutcome = GridPropagationOutcome;
type GridResult = GridPropagationResult;

interface ToastAction {
  label: string;
  onClick: () => void;
}

interface ToastOptions {
  title?: string;
  duration?: number;
  dedupeKey?: string;
  action?: ToastAction;
}

type ToastCall = (message: string, options?: ToastOptions) => string;

const state = vi.hoisted(() => ({
  editor: {
    segments: [],
    filteredSegments: [],
    currentSegmentIndex: -1,
    selectSegment: vi.fn(),
    filterStatus: 'all',
    setFilterStatus: vi.fn(),
    filterMatchType: 'all',
    setFilterMatchType: vi.fn(),
    filterQaIssues: false,
    setFilterQaIssues: vi.fn(),
    qaLoading: false,
    loadQaResults: vi.fn<() => Promise<boolean>>(),
    segmentsWithQaIssues: new Set<string>(),
    searchQuery: '',
    setSearchQuery: vi.fn(),
    batchPropagate: vi.fn<() => Promise<GridResult>>(),
    undoLastPropagation: vi.fn<(expected?: UndoablePropagation) => Promise<BatchEditResponse | undefined>>(),
    confirmAllSegments: vi.fn<() => Promise<{ confirmed: number; skipped: number; failed: number }>>(),
    clearAllTargets: vi.fn<() => Promise<{ cleared: number; skipped: number; failed: number }>>(),
    selectionOwnerToken: 'selection-a',
    lastPropagation: null as UndoablePropagation | null,
    pendingUndoOperation: null as ReturnType<typeof useEditorStore.getState>['pendingUndoOperation'],
    pendingPropagationOperation: null,
    error: null as string | null,
    pendingGridPropagationOperation: null as null | { request: null | { operation_id: string } },
  },
  project: {
    currentProject: { id: 'project-a', settings: { glossary_ids: [] as string[] } },
    currentFile: null as null | { id: string; project_id: string },
    sessionToken: 1,
  },
  toast: {
    success: vi.fn<ToastCall>(() => 'success-toast'),
    warning: vi.fn<ToastCall>(() => 'warning-toast'),
    error: vi.fn<ToastCall>(() => 'error-toast'),
    info: vi.fn<ToastCall>(() => 'info-toast'),
  },
}));

vi.mock('../../stores/editorStore', () => ({
  useEditorStore: Object.assign(() => state.editor, { getState: () => state.editor }),
}));

vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(() => ({
    currentProject: state.project.currentProject,
    currentFile: state.project.currentFile,
    getProjectSessionToken: () => state.project.sessionToken,
  }), { getState: () => ({
    currentProject: state.project.currentProject,
    currentFile: state.project.currentFile,
    getProjectSessionToken: () => state.project.sessionToken,
  }) }),
}));

vi.mock('../../hooks/useGlossaryHighlight', () => ({
  useGlossaryHighlight: () => ({ terms: [] }),
}));

vi.mock('./AutoSizer', () => ({ default: () => null }));
vi.mock('./SegmentRow', () => ({ SegmentRow: () => null }));
vi.mock('../ui/Toast', () => ({ toast: state.toast }));

import { SegmentGrid } from './SegmentGrid';

const donorIdentity = { projectId: 'project-a', fileId: 'file-a', segmentId: 'donor-a' };
const targetIdentity = { projectId: 'project-a', fileId: 'file-a', segmentId: 'target-a' };

function result(operationId: string | null, outcome: GridOutcome, propagated = 0): GridResult {
  return {
    projectId: 'project-a', scopeFileId: null, projectSessionToken: 1,
    operationToken: `token-${operationId}`, selectionOwnerToken: 'selection-a',
    operationId,
    donorIdentities: [donorIdentity],
    targetIdentities: [targetIdentity],
    propagated,
    skipped: 0,
    failed: outcome.kind === 'conflict' || outcome.kind === 'rejected' ? 1 : 0,
    outcome,
  };
}

function applied(operationId: string, propagated = 1): GridResult {
  return result(operationId, { kind: 'applied' }, propagated);
}

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

function propagationButton(): HTMLButtonElement {
  const button = screen.getByRole('button', { name: 'Propagate all identical segments' });
  if (!(button instanceof HTMLButtonElement)) throw new Error('propagation control is not a button');
  return button;
}

function toastAction(mock: typeof state.toast.success, call = 0): ToastAction {
  const action = mock.mock.calls[call]?.[1]?.action;
  if (!action) throw new Error(`toast call ${call} has no action`);
  return action;
}

async function clickPropagation() {
  fireEvent.click(propagationButton());
  await waitFor(() => expect(state.editor.batchPropagate).toHaveBeenCalled());
}

describe('SegmentGrid atomic propagation result UI', () => {
  let releaseAuthority: () => void;
  beforeEach(() => {
    releaseAuthority = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
    state.editor.batchPropagate.mockReset();
    state.editor.undoLastPropagation.mockReset().mockResolvedValue(undefined);
    state.editor.confirmAllSegments.mockReset().mockResolvedValue({ confirmed: 0, skipped: 0, failed: 0 });
    state.editor.clearAllTargets.mockReset().mockResolvedValue({ cleared: 0, skipped: 0, failed: 0 });
    state.editor.loadQaResults.mockReset().mockResolvedValue(true);
    state.editor.selectionOwnerToken = 'selection-a';
    state.editor.lastPropagation = null;
    state.editor.pendingGridPropagationOperation = null;
    state.editor.pendingUndoOperation = null;
    state.editor.error = null;
    state.project.currentProject = { id: 'project-a', settings: { glossary_ids: [] } };
    state.project.currentFile = null;
    state.project.sessionToken = 1;
    for (const toastMock of Object.values(state.toast)) toastMock.mockClear();
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
  });

  afterEach(() => {
    cleanup();
    releaseAuthority();
    vi.restoreAllMocks();
  });

  it('offers exact-ID undo only for the applied result that is still current', async () => {
    const first = applied('grid-operation-a', 2);
    state.editor.batchPropagate.mockImplementation(async () => {
      state.editor.lastPropagation = first;
      return first;
    });
    render(<SegmentGrid />);

    await clickPropagation();
    await waitFor(() => expect(state.toast.success).toHaveBeenCalledWith(
      'Propagated 2 segments',
      expect.objectContaining({ title: 'Batch Propagation Complete' }),
    ));

    const undo = toastAction(state.toast.success);
    expect(undo.label).toBe('Undo');
    await act(async () => undo.onClick());
    expect(state.editor.undoLastPropagation).toHaveBeenCalledTimes(1);
    expect(state.editor.undoLastPropagation).toHaveBeenCalledWith(first);

    state.editor.undoLastPropagation.mockClear();
    state.editor.lastPropagation = applied('newer-direct-operation');
    await act(async () => undo.onClick());
    expect(state.editor.undoLastPropagation).not.toHaveBeenCalled();
  });

  it('ignores a late undo failure after a newer direct propagation becomes current', async () => {
    const first = applied('grid-operation-a');
    const pendingUndo = deferred<BatchEditResponse | undefined>();
    state.editor.batchPropagate.mockImplementation(async () => {
      state.editor.lastPropagation = first;
      return first;
    });
    state.editor.undoLastPropagation.mockReturnValue(pendingUndo.promise);
    render(<SegmentGrid />);

    await clickPropagation();
    await waitFor(() => expect(state.toast.success).toHaveBeenCalledTimes(1));
    const undo = toastAction(state.toast.success);
    act(() => undo.onClick());
    expect(state.editor.undoLastPropagation).toHaveBeenCalledWith(first);

    state.editor.lastPropagation = applied('newer-direct-operation');
    await act(async () => pendingUndo.reject(new Error('lost undo response')));

    expect(state.toast.error).not.toHaveBeenCalled();
  });

  it.each([
    {
      name: 'conflict',
      value: result('grid-conflict', { kind: 'conflict', entityIds: ['target-a'] }),
      toast: 'warning' as const,
      message: 'Segments changed before propagation. No targets were changed by this operation.',
    },
    {
      name: 'rejection',
      value: result('grid-rejected', { kind: 'rejected', code: 'locked', message: 'Target is locked' }),
      toast: 'error' as const,
      message: 'Target is locked',
    },
  ])('reports $name without a success or undo action', async ({ value, toast, message }) => {
    state.editor.batchPropagate.mockResolvedValue(value);
    render(<SegmentGrid />);

    await clickPropagation();
    await waitFor(() => expect(state.toast[toast]).toHaveBeenCalled());

    expect(state.toast.success).not.toHaveBeenCalled();
    expect(state.editor.undoLastPropagation).not.toHaveBeenCalled();
    expect(state.toast[toast].mock.calls[0]?.[0]).toBe(message);
    expect(state.toast[toast].mock.calls[0]?.[1]?.action).toBeUndefined();
  });

  it('keeps an uncertain result persistent and retryable without claiming failure', async () => {
    const uncertain = result('grid-uncertain', { kind: 'uncertain', message: 'connection closed' });
    state.editor.pendingGridPropagationOperation = { request: { operation_id: 'grid-uncertain' } };
    state.editor.batchPropagate.mockResolvedValue(uncertain);
    render(<SegmentGrid />);

    await clickPropagation();
    await waitFor(() => expect(state.toast.warning).toHaveBeenCalledTimes(1));

    const [message, options] = state.toast.warning.mock.calls[0] ?? [];
    expect(message).toBe('The result could not be confirmed. Retry to recover the same operation.');
    expect(message).not.toMatch(/failed|no targets were changed/i);
    expect(options).toEqual(expect.objectContaining({
      title: 'Propagation Result Unconfirmed',
      duration: 0,
      action: expect.objectContaining({ label: 'Retry' }),
    }));
    expect(state.toast.success).not.toHaveBeenCalled();
    expect(state.toast.error).not.toHaveBeenCalled();
  });

  it('retries the same pending operation once while the retry is in flight and publishes its result', async () => {
    const uncertain = result('grid-uncertain', { kind: 'uncertain', message: 'connection closed' });
    const retryResult = applied('grid-uncertain');
    const pendingRetry = deferred<GridResult>();
    state.editor.pendingGridPropagationOperation = { request: { operation_id: 'grid-uncertain' } };
    state.editor.batchPropagate
      .mockResolvedValueOnce(uncertain)
      .mockReturnValueOnce(pendingRetry.promise);
    render(<SegmentGrid />);

    await clickPropagation();
    await waitFor(() => expect(state.toast.warning).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(propagationButton().disabled).toBe(false));
    const retry = toastAction(state.toast.warning);

    act(() => {
      retry.onClick();
      retry.onClick();
    });

    expect(state.editor.batchPropagate).toHaveBeenCalledTimes(2);
    await waitFor(() => expect(propagationButton().disabled).toBe(true));
    state.editor.lastPropagation = retryResult;
    await act(async () => pendingRetry.resolve(retryResult));

    await waitFor(() => expect(state.toast.success).toHaveBeenCalledWith(
      'Propagated 1 segment',
      expect.objectContaining({ title: 'Batch Propagation Complete' }),
    ));
    await waitFor(() => expect(propagationButton().disabled).toBe(false));
  });

  it.each([
    ['a different pending operation', () => {
      state.editor.pendingGridPropagationOperation = { request: { operation_id: 'grid-other' } };
    }],
    ['a reopened project session', () => {
      state.project.sessionToken++;
    }],
  ])('ignores Retry after %s', async (_name, invalidate) => {
    const uncertain = result('grid-uncertain', { kind: 'uncertain', message: 'connection closed' });
    state.editor.pendingGridPropagationOperation = { request: { operation_id: 'grid-uncertain' } };
    state.editor.batchPropagate.mockResolvedValue(uncertain);
    render(<SegmentGrid />);

    await clickPropagation();
    await waitFor(() => expect(state.toast.warning).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(propagationButton().disabled).toBe(false));
    const retry = toastAction(state.toast.warning);
    invalidate();
    act(() => retry.onClick());

    expect(state.editor.batchPropagate).toHaveBeenCalledTimes(1);
  });

  it.each([
    ['resolved', 'project replacement', 'replace-project'],
    ['rejected', 'project replacement', 'replace-project'],
    ['resolved', 'same-project reopen', 'reopen-project'],
    ['rejected', 'same-project reopen', 'reopen-project'],
    ['resolved', 'unmount', 'unmount'],
    ['rejected', 'unmount', 'unmount'],
  ] as const)('suppresses a late %s result after %s', async (settlement, _change, transition) => {
    const pending = deferred<GridResult>();
    state.editor.batchPropagate.mockReturnValue(pending.promise);
    const view = render(<SegmentGrid />);
    await clickPropagation();

    if (transition === 'replace-project') {
      state.project.currentProject = { id: 'project-b', settings: { glossary_ids: [] } };
    } else if (transition === 'reopen-project') {
      state.project.sessionToken++;
    } else {
      view.unmount();
    }

    if (settlement === 'resolved') {
      await act(async () => pending.resolve(applied('late-grid-operation')));
    } else {
      await act(async () => pending.reject(new Error('late transport failure')));
    }

    expect(state.toast.success).not.toHaveBeenCalled();
    expect(state.toast.warning).not.toHaveBeenCalled();
    expect(state.toast.error).not.toHaveBeenCalled();
    expect(state.toast.info).not.toHaveBeenCalled();
  });

  it.each([
    [result(null, { kind: 'no_targets' }), 'info', 'No segments to propagate'],
    [result(null, { kind: 'not_dispatched', reason: 'authority', message: 'Editor authority changed' }), 'warning', 'Editor authority changed'],
  ] as const)('renders terminal non-applied outcomes without success', async (value, toastKind, message) => {
    state.editor.batchPropagate.mockResolvedValue(value);
    render(<SegmentGrid />);

    await clickPropagation();
    await waitFor(() => expect(state.toast[toastKind]).toHaveBeenCalled());

    expect(state.toast[toastKind].mock.calls[0]?.[0]).toBe(message);
    expect(state.toast.success).not.toHaveBeenCalled();
    expect(state.editor.undoLastPropagation).not.toHaveBeenCalled();
  });

  it('offers persistent labeled undo with no toast present and invokes the exact result', async () => {
    const first = applied('expired-toast-operation');
    state.editor.lastPropagation = first;
    state.editor.undoLastPropagation.mockImplementation(async expected => {
      expect(expected).toBe(first);
      state.editor.lastPropagation = null;
      return { operation_id: 'undo-a', outcome: { applied: { operation_id: 'undo-a', value: { changes: [] } } } };
    });
    render(<SegmentGrid />);
    const undo = screen.getByRole('button', { name: 'Undo propagation' });
    expect(undo.textContent).toBe('Undo');
    expect(undo).toHaveProperty('disabled', false);
    expect(state.toast.success).not.toHaveBeenCalled();
    fireEvent.click(undo);
    await waitFor(() => expect(state.toast.success).toHaveBeenCalledWith('Propagation undone.', expect.anything()));
    expect(state.editor.undoLastPropagation).toHaveBeenCalledWith(first);
    expect(screen.getByRole('button', { name: 'Undo propagation' })).toHaveProperty('disabled', true);
  });

  it('keeps a persistent disabled undo control for a no-op result', () => {
    state.editor.lastPropagation = applied('noop', 0);
    render(<SegmentGrid />);
    expect(screen.getByRole('button', { name: 'Undo propagation' })).toHaveProperty('disabled', true);
  });

  it('disables undo and competing aggregate controls for queued undo', () => {
    const first = applied('first');
    state.editor.lastPropagation = first;
    state.editor.pendingUndoOperation = {
      request: { operation_id: 'queued', original_operation_id: 'first', project_id: 'project-a' },
      propagation: first, originalOperationId: 'first', uncertain: false, affectedKeys: [],
      selectionToken: 0, ownerToken: 'selection-a', projectSessionToken: 1,
    };
    render(<SegmentGrid />);
    expect(screen.getByRole('button', { name: 'Undo propagation' })).toHaveProperty('disabled', true);
    expect(propagationButton()).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'Confirm all segments with translations' })).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'Clear all translations' })).toHaveProperty('disabled', true);
  });

  it.each(['conflict', 'rejected'] as const)('reports a validated %s without an undo success toast', async kind => {
    state.editor.lastPropagation = applied('first');
    state.editor.undoLastPropagation.mockResolvedValue({ operation_id: 'undo-first', outcome: kind === 'conflict'
      ? { conflict: { entity_ids: ['target-a'] } } : { rejected: { code: 'locked', message: 'Unlock target-a before retrying.' } } });
    render(<SegmentGrid />);
    fireEvent.click(screen.getByRole('button', { name: 'Undo propagation' }));
    await waitFor(() => expect(state.toast[kind === 'conflict' ? 'warning' : 'error']).toHaveBeenCalledWith(
      expect.stringContaining('target-a'), expect.anything()));
    expect(state.toast.success).not.toHaveBeenCalled();
  });

  it('retries an older retained undo while leaving newer disjoint history selected', async () => {
    const older = applied('older');
    const newer = applied('newer');
    state.editor.lastPropagation = newer;
    state.editor.pendingUndoOperation = {
      request: { operation_id: 'fixed-undo', original_operation_id: 'older', project_id: 'project-a' },
      propagation: older, originalOperationId: 'older', uncertain: true, affectedKeys: [],
      selectionToken: 0, ownerToken: 'selection-a', projectSessionToken: 1,
    };
    state.editor.undoLastPropagation.mockImplementation(async expected => {
      expect(expected).toBe(older);
      expect(state.editor.pendingUndoOperation?.request.operation_id).toBe('fixed-undo');
      state.editor.pendingUndoOperation = null;
      return { operation_id: 'fixed-undo', outcome: { applied: { operation_id: 'fixed-undo', value: { changes: [] } } } };
    });
    render(<SegmentGrid />);
    fireEvent.click(screen.getByRole('button', { name: 'Retry propagation undo' }));
    await waitFor(() => expect(state.toast.success).toHaveBeenCalledWith('Propagation undone.', expect.anything()));
    expect(state.editor.lastPropagation).toBe(newer);
    expect(state.editor.undoLastPropagation).toHaveBeenCalledTimes(1);
  });

  it('blocks double clicks and competing aggregates, then exposes Retry Undo on uncertainty', async () => {
    const first = applied('first');
    const pending = deferred<BatchEditResponse | undefined>();
    state.editor.lastPropagation = first;
    state.editor.undoLastPropagation.mockReturnValue(pending.promise);
    render(<SegmentGrid />);
    const undo = screen.getByRole('button', { name: 'Undo propagation' });
    act(() => { fireEvent.click(undo); fireEvent.click(undo); });
    expect(state.editor.undoLastPropagation).toHaveBeenCalledTimes(1);
    expect(propagationButton()).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'Confirm all segments with translations' })).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'Clear all translations' })).toHaveProperty('disabled', true);
    state.editor.pendingUndoOperation = {
      request: { operation_id: 'retry-id', original_operation_id: 'first', project_id: 'project-a' },
      propagation: first, originalOperationId: 'first', uncertain: true, affectedKeys: [],
      selectionToken: 0, ownerToken: 'selection-a', projectSessionToken: 1,
    };
    await act(async () => pending.resolve(undefined));
    expect(screen.getByRole('button', { name: 'Retry propagation undo' })).toHaveProperty('disabled', false);
    expect(state.toast.success).not.toHaveBeenCalled();
    expect(state.toast.warning).toHaveBeenCalledWith(expect.stringContaining('Retry propagation undo'), expect.anything());
  });

  it('disables undo while a confirm aggregate is pending', async () => {
    state.editor.lastPropagation = applied('first');
    const pending = deferred<{ confirmed: number; skipped: number; failed: number }>();
    state.editor.confirmAllSegments.mockReturnValue(pending.promise);
    render(<SegmentGrid />);
    fireEvent.click(screen.getByRole('button', { name: 'Confirm all segments with translations' }));
    expect(screen.getByRole('button', { name: 'Undo propagation' })).toHaveProperty('disabled', true);
    fireEvent.click(screen.getByRole('button', { name: 'Undo propagation' }));
    expect(state.editor.undoLastPropagation).not.toHaveBeenCalled();
    await act(async () => pending.resolve({ confirmed: 0, skipped: 0, failed: 0 }));
  });

  it('does not report a resolved undo promise as success without a validated outcome', async () => {
    state.editor.lastPropagation = applied('first');
    render(<SegmentGrid />);
    fireEvent.click(screen.getByRole('button', { name: 'Undo propagation' }));
    await waitFor(() => expect(state.toast.warning).toHaveBeenCalled());
    expect(state.toast.success).not.toHaveBeenCalled();
  });

  it.each(['unmount', 'project', 'session'] as const)('suppresses late persistent undo feedback after %s replacement', async transition => {
    state.editor.lastPropagation = applied('first');
    const pending = deferred<BatchEditResponse | undefined>();
    state.editor.undoLastPropagation.mockReturnValue(pending.promise);
    const view = render(<SegmentGrid />);
    fireEvent.click(screen.getByRole('button', { name: 'Undo propagation' }));
    if (transition === 'unmount') view.unmount();
    if (transition === 'project') state.project.currentProject = { id: 'other', settings: { glossary_ids: [] } };
    if (transition === 'session') state.project.sessionToken++;
    await act(async () => pending.reject(new Error('late failure')));
    expect(state.toast.error).not.toHaveBeenCalled();
    expect(state.toast.warning).not.toHaveBeenCalled();
    expect(state.toast.success).not.toHaveBeenCalled();
  });
});
