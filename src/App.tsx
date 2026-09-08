import { useEffect, useRef } from 'react';
import { useAppTheme } from './hooks/useAppTheme';
import { useNativeWorkspace } from './hooks/useNativeWorkspace';
import { useEditorWorkspaceData } from './hooks/useEditorWorkspaceData';
import { isSecondaryHostRoute } from './lib/windowHost';
import { Button } from './components/ui/Button';
import { useUIStore } from './stores/uiStore';
import { useSettingsStore } from './stores/settingsStore';
import { useProjectStore } from './stores/projectStore';
import { useEditorStore } from './stores/editorStore';
import { useAuthStore } from './stores/authStore';
import { useKeyboardShortcuts } from './hooks';

// Layout components
import { Sidebar } from './components/layout/Sidebar';
import { HousecatWorkspace } from './components/workspace/HousecatWorkspace';

// Main content views
import { WelcomeView } from './components/views/WelcomeView';
import { EditorView } from './components/views/EditorView';
import { ProjectSettingsView } from './components/views/ProjectSettingsView';
import { TMView } from './components/views/TMView';
import { GlossaryView } from './components/views/GlossaryView';
import { CharactersView } from './components/views/CharactersView';
import { GitView } from './components/views/GitView';

// Auth
import { AuthModal } from './components/auth/AuthModal';

// Modals
import { SettingsModal } from './components/modals/SettingsModal';
import { NewProjectModal } from './components/modals/NewProjectModal';
import { NewTmModal } from './components/modals/NewTmModal';
import { NewGlossaryModal } from './components/modals/NewGlossaryModal';
import { ImportFileModal } from './components/modals/ImportFileModal';
import { ExportFileModal } from './components/modals/ExportFileModal';

// Notifications
import { NewFilesNotification } from './components/notifications/NewFilesNotification';
import { StoreNotifications } from './components/notifications/StoreNotifications';
import { BatchRecoveryStatus } from './components/recovery/BatchRecoveryStatus';

import { GlobalDialogs } from './components/layout/GlobalDialogs';

function permitsRecoveryKey(event: KeyboardEvent): boolean {
  if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === 'c') return true;
  if (event.ctrlKey || event.metaKey || event.altKey) return false;
  return ['Tab', 'Enter', ' ', 'Spacebar', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight',
    'Home', 'End', 'PageUp', 'PageDown'].includes(event.key);
}

function App() {
  const effectiveTheme = useAppTheme();
  const {
    currentView,
    settingsModalOpen,
    newProjectModalOpen,
    newTmModalOpen,
    newTmInitialType,
    newGlossaryModalOpen,
    importFileModalOpen,
    exportFileModalOpen,
    exportFileContext,
    closeExportFileModal
  } = useUIStore();
  const { loadSettings } = useSettingsStore();
  const { currentProject, loadProjects } = useProjectStore();
  const batchRecovery = useEditorStore(state => state.batchRecovery);
  const { isAuthenticated, isLoading: authLoading, checkAuth } = useAuthStore();

  // Native multi-window docking. A host session is what owns a project across
  // windows, so one is needed whenever there is a project to own — or always,
  // in a secondary window, which has nothing else to connect it to the main one.
  const nativeWorkspace = useNativeWorkspace(isAuthenticated);
  const { runtime, state: nativeState, acknowledgeReady } = nativeWorkspace;
  const nativeNeedsHost = nativeWorkspace.native && (!!currentProject || isSecondaryHostRoute());
  const retryButton = useRef<HTMLButtonElement>(null);
  const recoveryRetryButton = useRef<HTMLButtonElement>(null);
  const nativeFrozen = nativeNeedsHost && (!nativeState.ready || nativeState.busy);
  const nativeFreezeStatus = batchRecovery.phase === 'blocked'
    ? 'Batch recovery blocked'
    : batchRecovery.phase === 'recovering'
      ? 'Recovering batch operations'
      : nativeState.error
        ? 'Workspace connection blocked'
        : 'Synchronizing workspace';

  // A native window's host hydrates committed segments and verifies the
  // selection held while it did, so nothing else may load them from a
  // selection change.
  useEditorWorkspaceData(
    isAuthenticated && (!nativeNeedsHost || nativeState.ready),
    !nativeWorkspace.native,
  );

  useEffect(() => {
    if (runtime && nativeState.host) void acknowledgeReady();
  }, [runtime, nativeState.host, acknowledgeReady, nativeWorkspace.readinessRevision]);

  useEffect(() => {
    if (!nativeFrozen) return;
    if (batchRecovery.phase === 'blocked') recoveryRetryButton.current?.focus();
    else if (nativeState.error) retryButton.current?.focus();
  }, [nativeFrozen, nativeState.error, batchRecovery.phase]);

  useEffect(() => {
    if (!nativeFrozen) return;
    // The shared dialogs render through portals, so an `inert` wrapper cannot
    // reach them; the freeze has to be enforced at the document instead. The
    // recovery controls stay reachable, and Tab cycles within them, so a
    // keyboard user can inspect a failure and retry without reaching a frozen
    // editor or a portal-rendered mutation.
    const block = (event: Event) => {
      if (event instanceof KeyboardEvent && event.key === 'Tab') {
        const controls = Array.from(document.querySelectorAll<HTMLElement>('[data-native-recovery-control]'))
          .filter(control => !(control instanceof HTMLButtonElement && control.disabled));
        if (controls.length > 0) {
          event.preventDefault();
          event.stopImmediatePropagation();
          const currentIndex = controls.findIndex(control => control === document.activeElement);
          const nextIndex = currentIndex < 0
            ? (event.shiftKey ? controls.length - 1 : 0)
            : (currentIndex + (event.shiftKey ? -1 : 1) + controls.length) % controls.length;
          controls[nextIndex]?.focus();
          return;
        }
      }
      const recoveryTarget = event.target instanceof Element
        && event.target.closest('[data-native-recovery-surface], [data-native-recovery-control], [data-native-recovery]');
      if (recoveryTarget && (!(event instanceof KeyboardEvent) || permitsRecoveryKey(event))) return;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    const events = ['click', 'pointerdown', 'keydown', 'beforeinput', 'submit'] as const;
    for (const name of events) window.addEventListener(name, block, true);
    return () => { for (const name of events) window.removeEventListener(name, block, true); };
  }, [nativeFrozen, batchRecovery.phase]);

  // Enable global keyboard shortcuts (only when authenticated)
  useKeyboardShortcuts();

  // Check auth on mount
  useEffect(() => {
    checkAuth();
  }, [checkAuth]);

  // Load settings and projects when authenticated
  useEffect(() => {
    if (isAuthenticated) {
      loadSettings();
      loadProjects();
    }
  }, [isAuthenticated, loadSettings, loadProjects]);

  // Keep the document theme in sync with the same resolved value passed to
  // the workspace. useAppTheme owns system-preference observation.
  useEffect(() => {
    const root = document.documentElement;
    root.setAttribute('data-theme', effectiveTheme);
    root.classList.toggle('dark', effectiveTheme === 'dark');
  }, [effectiveTheme]);

  // Render the appropriate view based on current state
  const renderMainContent = () => {
    if (!currentProject) {
      return <WelcomeView />;
    }

    switch (currentView) {
      case 'editor':
        return <EditorView />;
      case 'project-settings':
        return <ProjectSettingsView />;
      case 'tm':
        return <TMView />;
      case 'glossary':
        return <GlossaryView />;
      case 'characters':
        return <CharactersView />;
      case 'git':
        return <GitView />;
      default:
        return <EditorView />;
    }
  };

  // Show loading state while checking auth
  if (authLoading) {
    return (
      <div
        className="h-screen flex items-center justify-center"
        style={{ backgroundColor: 'var(--hc-bg-page)' }}
      >
        <div className="text-center">
          <div
            className="w-12 h-12 mx-auto mb-4 rounded flex items-center justify-center animate-pulse"
            style={{ backgroundColor: 'var(--hc-primary)' }}
          >
            <svg className="w-6 h-6 text-white" fill="currentColor" viewBox="0 0 24 24">
              <path d="M12 2L2 7l10 5 10-5-10-5zM2 17l10 5 10-5M2 12l10 5 10-5"/>
            </svg>
          </div>
          <p style={{ color: 'var(--hc-text-subtle)' }}>Loading...</p>
        </div>
      </div>
    );
  }

  // Show auth modal if not authenticated
  if (!isAuthenticated) {
    return <AuthModal />;
  }

  return (
    <div className="h-screen flex flex-col" style={{ backgroundColor: 'var(--hc-bg-page)' }}>
      {nativeWorkspace.native && (
        <BatchRecoveryStatus recovery={batchRecovery} onRetry={nativeWorkspace.retryRecovery}
          retryButtonRef={recoveryRetryButton} />
      )}
      {nativeState.error && (
        <div role="alert" className="p-3" style={{ color: 'var(--hc-error)', background: 'var(--hc-bg-card)' }}>
          {nativeState.error}
          {!nativeState.ready && (
            <button type="button" ref={retryButton} data-native-recovery data-native-recovery-control
              className="atelier-button ml-3"
              onClick={() => void nativeWorkspace.retry()}>Retry connection</button>
          )}
          {nativeState.ready && (
            <button type="button" className="ml-3 text-sm underline"
              onClick={() => void nativeWorkspace.clearError()}>Dismiss</button>
          )}
        </div>
      )}
      {nativeFrozen && nativeState.host
        && batchRecovery.phase !== 'recovering' && batchRecovery.phase !== 'blocked'
        && <div role="status" className="px-3 py-1">Synchronizing workspace…</div>}

      {/* The shared workbench: header, menus, status line, docking and the
          Cmd/Ctrl+K palette. Navigation and the active view stay ours. */}
      {nativeNeedsHost && !nativeState.host ? (
        <div role="status" className="p-4">Connecting workspace…</div>
      ) : (
        <HousecatWorkspace
          {...(nativeState.host ? { windowHost: nativeState.host } : {})}
          onDockLayoutChange={nativeWorkspace.onLayoutChange}
          frozen={nativeFrozen}
          frozenStatus={nativeFreezeStatus}
          headerTools={nativeState.host?.identity.secondary
            ? <Button type="button" variant="secondary" size="sm" className="whitespace-nowrap"
                onClick={() => void nativeWorkspace.returnToMain()}>Return to main</Button>
            : undefined}
          theme={effectiveTheme}
          navigation={
            currentProject ? <Sidebar /> : <p className="p-4">Open or create a project to begin.</p>
          }
        >
          {renderMainContent()}
        </HousecatWorkspace>
      )}

      {/* Modals */}
      {settingsModalOpen && <SettingsModal />}
      {newProjectModalOpen && <NewProjectModal />}
      {newTmModalOpen && <NewTmModal initialType={newTmInitialType} />}
      {newGlossaryModalOpen && <NewGlossaryModal />}
      {importFileModalOpen && <ImportFileModal />}
      {exportFileModalOpen && exportFileContext && (
        <ExportFileModal
          fileId={exportFileContext.fileId}
          filename={exportFileContext.filename}
          onClose={closeExportFileModal}
        />
      )}

      {/* Dialogs reachable from any view */}
      <GlobalDialogs />

      {/* File watcher notifications */}
      {currentProject && <NewFilesNotification />}
      <StoreNotifications />
    </div>
  );
}

export default App;
