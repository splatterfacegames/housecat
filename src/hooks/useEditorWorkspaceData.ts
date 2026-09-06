import { useEffect } from 'react';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { useTmStore } from '../stores/tmStore';
import { useVoiceStore } from '../stores/voiceStore';

/** Selection-derived data belongs to the window session, not an editor panel mount. */
export function useEditorWorkspaceData(enabled: boolean, loadSelection = true) {
  const { currentProject: project, currentFile: file } = useProjectStore();
  const { currentSegment: segment, segmentContext: context } = useEditorStore();
  const projectId = project?.id;
  const fileId = file?.id;
  const tmIds = JSON.stringify(project?.settings.tm_ids ?? []);
  useEffect(() => {
    if (!enabled || !loadSelection || !projectId) return;
    const editor = useEditorStore.getState();
    if (fileId) void editor.loadSegments(fileId);
    else void editor.loadProjectSegments(projectId);
  }, [enabled, loadSelection, projectId, fileId]);
  useEffect(() => {
    if (enabled) void useVoiceStore.getState().setProjectId(projectId ?? null);
  }, [enabled, projectId]);
  useEffect(() => {
    const tm = useTmStore.getState();
    if (!enabled || !projectId || !segment?.id || segment.project_id !== projectId || !project?.source_lang || !project.target_lang) {
      tm.clearMatches();
      return;
    }
    void tm.findMatches(segment.source, project.source_lang, project.target_lang,
      JSON.parse(tmIds) as string[], projectId, context?.previous?.source, context?.next?.source, segment.id);
  }, [enabled, projectId, project?.source_lang, project?.target_lang, segment?.id, segment?.project_id, segment?.source,
    context?.previous?.source, context?.next?.source, tmIds]);
}
