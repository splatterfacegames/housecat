import { useEffect } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { useVoiceStore } from '../stores/voiceStore';

/**
 * Load the data a selection implies, at the window session rather than at an
 * editor panel mount.
 *
 * `loadSelection` is what makes this more than a relocation. In a native
 * window the host hydrates committed segments itself, and it checks that the
 * selection did not move underneath it while it did. An editor panel that
 * loads segments on its own turns every hydration into a race it loses: the
 * host calls `selectFile`, the panel reacts by loading, the load replaces
 * `currentSegment`, and the next hydration attempt sees the change and aborts.
 * With four attempts and no convergence, a detached window ends up frozen on
 * "Editor context changed during committed hydration" with only its Retry
 * button reachable.
 *
 * So: when a native workspace owns hydration, this does not load. Nothing else
 * may load segments from a selection change either — that is the whole point.
 *
 * TM lookup stays in EditorView, which has the match threshold and the
 * diagnostic invoke options this does not.
 */
export function useEditorWorkspaceData(enabled: boolean, loadSelection = true) {
  const { currentProject: project, currentFile: file } = useProjectStore();
  const projectId = project?.id;
  const fileId = file?.id;

  useEffect(() => {
    if (!enabled || !loadSelection || !projectId) return;
    const editor = useEditorStore.getState();
    if (fileId) void editor.loadSegments(fileId);
    else void editor.loadProjectSegments(projectId);
  }, [enabled, loadSelection, projectId, fileId]);

  useEffect(() => {
    if (enabled) void useVoiceStore.getState().setProjectId(projectId ?? null);
  }, [enabled, projectId]);
}
