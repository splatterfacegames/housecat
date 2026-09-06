import { useMemo, type ReactNode } from 'react';
import { WorkspaceShell, createBrowserPreferenceAdapter, type DockLayout, type DockPanel, type ThemeName } from '@jethac/tools-frontend-stack/ui';
import '@jethac/tools-frontend-stack/ui/styles.css';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { useAuthStore } from '../../stores/authStore';
import { useUIStore } from '../../stores/uiStore';
import { createHousecatActions, housecatMenus } from './actions';

const defaultLayout: DockLayout = {
  version: 1,
  root: {
    kind: 'split', id: 'housecat-main-split', axis: 'horizontal', ratio: 0.21,
    first: { kind: 'tabs', id: 'housecat-navigation-tabs', panels: ['housecat.navigation'], active: 'housecat.navigation' },
    second: { kind: 'tabs', id: 'housecat-workspace-tabs', panels: ['housecat.workspace'], active: 'housecat.workspace' },
  },
  floating: [],
};

export function HousecatWorkspace({ navigation, children, theme }: { navigation: ReactNode; children: ReactNode; theme: ThemeName }) {
  const { currentProject, currentFile } = useProjectStore();
  const { currentSegment, filteredSegments } = useEditorStore();
  const { user } = useAuthStore();
  const preferenceAdapter = useMemo(() => createBrowserPreferenceAdapter(), []);
  const actions = useMemo(() => createHousecatActions({ ...useProjectStore.getState(), currentProject, currentFile }), [currentProject, currentFile]);
  const docking = useMemo(() => ({
    appId: 'housecat', workspaceId: currentProject?.id ?? 'welcome', windowId: 'main',
    version: 1, defaultLayout: currentProject ? defaultLayout : {
      version: 1 as const, root: { kind: 'tabs' as const, id: 'housecat-workspace-tabs', panels: ['housecat.workspace'], active: 'housecat.workspace' }, floating: [],
    }, preferenceAdapter,
  }), [currentProject, preferenceAdapter]);

  // The shared docking host keeps one instance of each registered panel alive.
  const panels: DockPanel[] = [
    ...(currentProject ? [{ id: 'housecat.navigation', title: 'Project navigation', minWidth: 176, content: navigation }] : []),
    { id: 'housecat.workspace', title: currentFile?.filename ?? 'Workspace', minWidth: 320, content: <div className="h-full min-h-0 flex flex-col overflow-hidden">{children}</div> },
  ];
  const nonce = document.getElementById('housecat-bootstrap-style')?.nonce;
  return <WorkspaceShell title={currentProject ? `HouseCat · ${currentProject.name}` : 'HouseCat'} {...(nonce ? { nonce } : {})}
    theme={theme} panels={panels} docking={docking} actions={actions} menus={housecatMenus}
    headerTools={<button type="button" className="atelier-button" onClick={useUIStore.getState().openSettingsModal} title={user?.email ?? 'Account settings'}>Settings</button>}
    status={<>
      <span>{currentProject ? 'Ready' : 'No project open'}</span>
      {currentProject && currentSegment && <span>Segment {currentSegment.segment_number + 1} of {filteredSegments.length} · {currentSegment.status}</span>}
      {currentProject && <span>{currentProject.source_lang.toUpperCase()} → {currentProject.target_lang.toUpperCase()} · {currentProject.stats.translated_segments}/{currentProject.stats.total_segments}</span>}
    </>} />;
}
