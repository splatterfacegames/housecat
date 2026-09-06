import { canEditEditor } from './editorAuthority';
import type { EditorIntent } from './editorSession';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';

export interface EditorCommandContext { projectId: string | null; fileId: string | null; segmentId: string | null }
type Dispatcher = (intent: EditorIntent) => Promise<void>;
let active: { dispatch: Dispatcher } | null = null;
export function registerEditorIntentDispatcher(dispatch: Dispatcher): () => void {
  const registration = { dispatch };
  active = registration;
  return () => { if (active === registration) active = null; };
}
export function captureEditorContext(): EditorCommandContext {
  const project = useProjectStore.getState();
  return { projectId: project.currentProject?.id ?? null, fileId: project.currentFile?.id ?? null,
    segmentId: useEditorStore.getState().currentSegment?.id ?? null };
}
/** Capture expected context when presenting a result, not after an asynchronous lookup. */
export async function runEditorIntent(intent: EditorIntent, expected = captureEditorContext()): Promise<void> {
  const current = captureEditorContext();
  if (!current.projectId || current.projectId !== expected.projectId || current.fileId !== expected.fileId || current.segmentId !== expected.segmentId) {
    throw new Error('The editor selection changed. Choose a result for the current segment.');
  }
  if (active) return active.dispatch(intent);
  if (!canEditEditor()) throw new Error('The editor is not writable in this window right now.');
  const editor = useEditorStore.getState();
  editor.clearError();
  switch (intent.type) {
    case 'insert-text': editor.insertMatch(intent.text); break;
    case 'copy-source': editor.copySourceToTarget(); break;
    case 'confirm': await editor.confirmSegment(); break;
    case 'navigate': await (intent.direction === 'next' ? editor.nextSegment() : editor.previousSegment()); break;
    case 'select-file': {
      const file = useProjectStore.getState().files.find(item => item.id === intent.fileId);
      if (!file) throw new Error('The selected file is no longer available.');
      if (!await editor.saveSegment() || useEditorStore.getState().isDirty) throw new Error('Save the current draft before changing files.');
      if (!canEditEditor()) throw new Error('The editor is not writable in this window right now.');
      const afterSave = captureEditorContext();
      if (afterSave.projectId !== current.projectId || afterSave.fileId !== current.fileId || afterSave.segmentId !== current.segmentId) throw new Error('The editor selection changed.');
      useProjectStore.getState().selectFile(file);
      await useEditorStore.getState().loadSegments(file.id);
      break;
    }
  }
  const error = useEditorStore.getState().error;
  if (error) throw new Error(error);
}
