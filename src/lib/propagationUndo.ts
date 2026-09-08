import { useEditorStore, type UndoablePropagation } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { canEditEditor, canSaveEditor } from './editorAuthority';
import type { BatchEditResponse } from '../types/batchOperation';

/** Capture this at presentation time; never replace it with a newer candidate on click. */
export interface PropagationUndoCandidate {
  readonly propagation: UndoablePropagation;
  readonly kind: 'undo' | 'retry';
  readonly label: 'Undo propagation' | 'Retry propagation undo';
  readonly operationId: string;
  readonly undoOperationId: string | null;
  readonly projectId: string;
  readonly projectSessionToken: number;
  readonly activeFileId: string | null;
  readonly scopeFileId: string | null;
}

export type PropagationUndoAttempt =
  | { kind: 'applied' | 'conflict' | 'rejected' | 'not_applied' | 'uncertain' | 'unconfirmed' | 'unavailable'; message: string }
  | { kind: 'stale' };

// UI invocation exclusion only. The store/native lease remains write authority.
// In particular an uncertain retry stays uncertain in the store while in flight.
const invoking = new WeakSet<UndoablePropagation>();

function scopeOf(propagation: UndoablePropagation): string | null {
  return propagation.scopeFileId === undefined
    ? ('fileId' in propagation ? propagation.fileId : null)
    : propagation.scopeFileId;
}

function ownsContext(candidate: PropagationUndoCandidate): boolean {
  const project = useProjectStore.getState();
  return !project.isTransitioning && project.currentProject?.id === candidate.projectId &&
    project.getProjectSessionToken() === candidate.projectSessionToken &&
    (project.currentFile?.id ?? null) === candidate.activeFileId &&
    (!project.currentFile || project.currentFile.project_id === candidate.projectId);
}

/** Current eligibility for toolbar/palette presentation. Does not mutate the store. */
export function getPropagationUndoCandidate(): PropagationUndoCandidate | null {
  const editor = useEditorStore.getState();
  const project = useProjectStore.getState();
  if (!project.currentProject || project.isTransitioning || !canEditEditor() || !canSaveEditor() ||
    editor.pendingPropagationOperation || editor.pendingGridPropagationOperation) return null;
  const pending = editor.pendingUndoOperation;
  if (pending && !pending.uncertain) return null;
  const propagation = pending?.propagation ?? editor.lastPropagation;
  if (!propagation?.operationId || invoking.has(propagation)) return null;
  const changed = 'propagated' in propagation ? propagation.propagated : propagation.count;
  if (!Number.isSafeInteger(changed) || changed <= 0 ||
    ('outcome' in propagation && propagation.outcome.kind !== 'applied')) return null;
  const projectId = project.currentProject.id;
  const session = project.getProjectSessionToken();
  if (propagation.projectId !== projectId ||
    (!pending && propagation.projectSessionToken !== session)) return null;
  if (pending && (pending.originalOperationId !== propagation.operationId ||
    pending.request.original_operation_id !== propagation.operationId ||
    pending.request.project_id !== projectId || !pending.request.operation_id)) return null;
  const scopeFileId = scopeOf(propagation);
  if (project.currentFile && project.currentFile.project_id !== projectId) return null;
  if (scopeFileId !== null && project.currentFile?.id !== scopeFileId) return null;
  return Object.freeze({ propagation, kind: pending ? 'retry' : 'undo',
    label: pending ? 'Retry propagation undo' : 'Undo propagation',
    operationId: propagation.operationId, undoOperationId: pending?.request.operation_id ?? null,
    projectId, projectSessionToken: session, activeFileId: project.currentFile?.id ?? null, scopeFileId });
}

/** Invoke only the captured operation; a stale menu must never undo its successor. */
export async function invokePropagationUndo(candidate: PropagationUndoCandidate): Promise<PropagationUndoAttempt> {
  if (!ownsContext(candidate)) return { kind: 'stale' };
  const live = getPropagationUndoCandidate();
  if (!live) return { kind: 'unavailable', message: 'Propagation undo is unavailable. Finish pending work or regain editor ownership, then retry.' };
  if (live.propagation !== candidate.propagation || live.kind !== candidate.kind ||
    live.operationId !== candidate.operationId || live.undoOperationId !== candidate.undoOperationId ||
    live.scopeFileId !== candidate.scopeFileId) return { kind: 'stale' };
  const before = useEditorStore.getState();
  const priorError = before.error;
  invoking.add(candidate.propagation);
  let thrown: unknown;
  let response: BatchEditResponse | undefined;
  try {
    response = await useEditorStore.getState().undoLastPropagation(candidate.propagation);
  } catch (error) {
    thrown = error;
  } finally {
    invoking.delete(candidate.propagation);
  }
  if (!ownsContext(candidate) || !canEditEditor() || !canSaveEditor()) return { kind: 'stale' };
  const editor = useEditorStore.getState();
  const pending = editor.pendingUndoOperation;
  if (pending?.originalOperationId === candidate.operationId) {
    return pending.uncertain
      ? { kind: 'uncertain', message: 'The undo result is unconfirmed. Use Retry propagation undo to recover the same operation.' }
      : { kind: 'unconfirmed', message: 'Propagation undo is still pending. Wait for it to finish.' };
  }
  // A newer ordinary operation supersedes this presentation's feedback.
  if (candidate.kind === 'undo' && editor.lastPropagation &&
    editor.lastPropagation.operationId !== candidate.operationId) return { kind: 'stale' };
  if (response && (!candidate.undoOperationId || response.operation_id === candidate.undoOperationId)) {
    if ('applied' in response.outcome) return { kind: 'applied', message: 'Propagation undone.' };
    if ('conflict' in response.outcome) return { kind: 'conflict',
      message: `Propagation undo conflicted because segments changed: ${response.outcome.conflict.entity_ids.join(', ')}. Review those edits before retrying.` };
    return { kind: 'rejected', message: response.outcome.rejected.message };
  }
  if (editor.error && (editor.lastPropagation?.operationId === candidate.operationId || editor.error !== priorError)) {
    return { kind: 'not_applied', message: editor.error };
  }
  if (thrown) return { kind: 'unconfirmed', message: 'The undo result could not be confirmed. Review the editor before retrying.' };
  // A resolved promise alone, including one that changes history, is not proof.
  return { kind: 'unconfirmed', message: 'The undo attempt finished without a confirmed result here. Review the affected segments before continuing.' };
}
