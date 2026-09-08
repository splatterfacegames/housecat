import { useEffect, useMemo, type ReactNode } from 'react';
import { Button, WorkspaceShell, createBrowserPreferenceAdapter, type DockWindowHost, type DockLayout, type DockPanel, type ThemeName } from '@jethac/tools-frontend-stack/ui';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { useAuthStore } from '../../stores/authStore';
import { useUIStore } from '../../stores/uiStore';
import { createHousecatActions, housecatMenus } from './actions';
import { createEditorToolPanels, editorToolIds, editorToolPanelId } from './editorToolPanels';

const defaultLayout: DockLayout = {
  version: 1,
  root: {
    kind: 'split', id: 'housecat-main-split', axis: 'horizontal', ratio: 0.17,
    first: { kind: 'tabs', id: 'housecat-navigation-tabs', panels: ['housecat.navigation'], active: 'housecat.navigation' },
    second: { kind: 'split', id: 'housecat-tools-split', axis: 'horizontal', ratio: 0.72,
      first: { kind: 'tabs', id: 'housecat-workspace-tabs', panels: ['housecat.workspace'], active: 'housecat.workspace' },
      second: { kind: 'tabs', id: 'housecat-tool-tabs', panels: editorToolIds.map(editorToolPanelId), active: editorToolPanelId('tm') },
    },
  },
  floating: [],
};

function permitsRecoveryKey(event: KeyboardEvent): boolean {
  if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 'c') return true;
  if (event.ctrlKey || event.metaKey || event.altKey) return false;
  return ['Tab', 'Enter', ' ', 'Spacebar', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight',
    'Home', 'End', 'PageUp', 'PageDown'].includes(event.key);
}

export function HousecatWorkspace({ navigation, children, theme, windowHost, onDockLayoutChange, frozen = false, frozenStatus, headerTools }: {
  navigation: ReactNode; children: ReactNode; theme: ThemeName;
  windowHost?: DockWindowHost; onDockLayoutChange?: (layout: DockLayout) => void;
  frozen?: boolean; frozenStatus?: string; headerTools?: ReactNode;
}) {
  const { currentProject, currentFile, isTransitioning } = useProjectStore();
  const { currentSegment, filteredSegments } = useEditorStore();
  const { user } = useAuthStore();
  const { activeRightPanel, rightPanelRequestId } = useUIStore();
  const preferenceAdapter = useMemo(() => createBrowserPreferenceAdapter(), []);
  const actions = createHousecatActions({ ...useProjectStore.getState(), currentProject, currentFile });
  const docking = useMemo(() => ({
    appId: 'housecat', ...(windowHost ? { windowHost } : { workspaceId: currentProject?.id ?? 'welcome', windowId: 'main' }),
    version: currentProject ? 2 : 1,
    ...(currentProject && rightPanelRequestId > 0 ? { panelActivation: { panelId: editorToolPanelId(activeRightPanel), requestId: rightPanelRequestId } } : {}),
    defaultLayout: currentProject ? defaultLayout : {
      version: 1 as const, root: { kind: 'tabs' as const, id: 'housecat-workspace-tabs', panels: ['housecat.workspace'], active: 'housecat.workspace' }, floating: [],
    }, preferenceAdapter,
  }), [currentProject, preferenceAdapter, activeRightPanel, rightPanelRequestId, windowHost]);

  // Each currently owned panel has one instance, including inactive tool tabs.
  const panels: DockPanel[] = [
    ...(currentProject ? [{ id: 'housecat.navigation', title: 'Project navigation', minWidth: 176, content: navigation }] : []),
    { id: 'housecat.workspace', title: currentFile?.filename ?? 'Workspace', minWidth: 320, content: <div className="h-full min-h-0 flex flex-col overflow-hidden">{children}</div> },
    ...(currentProject ? createEditorToolPanels() : []),
  ];
  useEffect(() => {
    const blockTransitionKeys = (event: KeyboardEvent) => {
      if (!useProjectStore.getState().isTransitioning) return;
      const recoveryTarget = event.target instanceof Element
        && event.target.closest('[data-native-recovery-surface], [data-native-recovery-control], [data-native-recovery]');
      if (recoveryTarget && permitsRecoveryKey(event)) return;
      event.preventDefault();
      event.stopPropagation();
    };
    window.addEventListener('keydown', blockTransitionKeys, true);
    return () => window.removeEventListener('keydown', blockTransitionKeys, true);
  }, []);
  const nonce = document.getElementById('housecat-bootstrap-style')?.nonce;
  return <div className="relative h-full min-h-0 flex-1"><div className="h-full" inert={isTransitioning || frozen} aria-busy={isTransitioning || frozen}><WorkspaceShell title={currentProject ? `HouseCat · ${currentProject.name}` : 'HouseCat'} {...(nonce ? { nonce } : {})}
    theme={theme} {...(onDockLayoutChange ? { onDockLayoutChange } : {})} panels={panels} docking={docking} actions={actions} menus={housecatMenus}
    headerTools={<>{headerTools}<Button type="button" variant="ghost" size="sm" onClick={useUIStore.getState().openSettingsModal} title={user?.email ?? 'Account settings'}>Settings</Button></>}
    // One string rather than adjacent spans: the shell lays the status content
    // out itself and neither its own spacing nor ours reached between them, so
    // the parts ran together as "ReadySegment 1 of 3 · draftJA → EN".
    status={[
      isTransitioning ? 'Changing project' : frozen ? frozenStatus ?? 'Synchronizing workspace' : currentProject ? 'Ready' : 'No project open',
      !isTransitioning && !frozen && currentProject && currentSegment
        ? `Segment ${currentSegment.segment_number + 1} of ${filteredSegments.length} · ${currentSegment.status}`
        : null,
      !isTransitioning && !frozen && currentProject
        ? `${currentProject.source_lang.toUpperCase()} → ${currentProject.target_lang.toUpperCase()} · ${currentProject.stats.translated_segments}/${currentProject.stats.total_segments}`
        : null,
    ].filter(Boolean).join(' · ')} /></div>{isTransitioning && <div role="status" className="absolute inset-0 flex items-center justify-center" style={{ background: 'var(--hc-bg-page)', opacity: 0.9 }}>Changing project…</div>}</div>;
}
