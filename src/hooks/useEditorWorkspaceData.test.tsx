import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Project, Segment } from '../types';
import { useProjectStore } from '../stores/projectStore';
import { useEditorStore } from '../stores/editorStore';
import { useTmStore } from '../stores/tmStore';
import { useVoiceStore } from '../stores/voiceStore';
import { useEditorWorkspaceData } from './useEditorWorkspaceData';

const project = { id: 'p1', source_lang: 'en', target_lang: 'fr', settings: { tm_ids: ['tm1'] }, stats: { total_segments: 1 } } as Project;
beforeEach(() => {
  useProjectStore.setState({ currentProject: project, currentFile: null });
  useEditorStore.setState({ currentSegment: { id: 's1', project_id: 'p1', source: 'Hello' } as Segment, segmentContext: null });
  vi.spyOn(useEditorStore.getState(), 'loadProjectSegments').mockResolvedValue();
  vi.spyOn(useEditorStore.getState(), 'loadSegments').mockResolvedValue();
  vi.spyOn(useVoiceStore.getState(), 'setProjectId').mockResolvedValue();
  vi.spyOn(useTmStore.getState(), 'findMatches').mockResolvedValue();
  vi.spyOn(useTmStore.getState(), 'clearMatches').mockImplementation(() => {});
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); useProjectStore.setState({ currentProject: null }); });

it('loads tool context without an EditorView and does not reload segments on a stats update', () => {
  renderHook(() => useEditorWorkspaceData(true));
  expect(useEditorStore.getState().loadProjectSegments).toHaveBeenCalledWith('p1');
  expect(useVoiceStore.getState().setProjectId).toHaveBeenCalledWith('p1');
  expect(useTmStore.getState().findMatches).toHaveBeenCalledWith('Hello', 'en', 'fr', ['tm1'], 'p1', undefined, undefined, 's1');
  act(() => useProjectStore.setState({ currentProject: { ...project, stats: { ...project.stats, translated_segments: 1 } } }));
  expect(useEditorStore.getState().loadProjectSegments).toHaveBeenCalledTimes(1);
  expect(useTmStore.getState().findMatches).toHaveBeenCalledTimes(1);
});
it('keeps data loading disabled until the workspace is available', () => {
  renderHook(() => useEditorWorkspaceData(false));
  expect(useEditorStore.getState().loadProjectSegments).not.toHaveBeenCalled();
  expect(useTmStore.getState().findMatches).not.toHaveBeenCalled();
  expect(useTmStore.getState().clearMatches).toHaveBeenCalled();
});

it('does not query a new project using the previous project segment while its rows load', () => {
  useEditorStore.setState({ currentSegment: { id: 'old', project_id: 'previous', source: 'Private previous source' } as Segment });
  renderHook(() => useEditorWorkspaceData(true));
  expect(useTmStore.getState().findMatches).not.toHaveBeenCalled();
  expect(useTmStore.getState().clearMatches).toHaveBeenCalled();
});
it('leaves native selection hydration to the session while loading tool context', () => {
  renderHook(() => useEditorWorkspaceData(true, false));
  expect(useEditorStore.getState().loadProjectSegments).not.toHaveBeenCalled();
  expect(useTmStore.getState().findMatches).toHaveBeenCalled();
  expect(useVoiceStore.getState().setProjectId).toHaveBeenCalledWith('p1');
});
