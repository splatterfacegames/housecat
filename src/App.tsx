import { useEffect, useRef } from 'react';
import { useAppTheme } from './hooks/useAppTheme';
import { useNativeWorkspace } from './hooks/useNativeWorkspace';
import { useEditorWorkspaceData } from './hooks/useEditorWorkspaceData';
import { isSecondaryHostRoute } from './lib/windowHost';
import { Button } from './components/ui/Button';
import { useUIStore } from './stores/uiStore';
import { useSettingsStore } from './stores/settingsStore';
import { useProjectStore } from './stores/projectStore';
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

import { GlobalDialogs } from './components/layout/GlobalDialogs';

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
    closeExportFileModal,
    theme
  } = useUIStore();
  const { loadSettings } = useSettingsStore();
  const { currentProject, loadProjects } = useProjectStore();
  const { isAuthenticated, isLoading: authLoading, checkAuth } = useAuthStore();

  // Native multi-window docking. A host session is what owns a project across
  // windows, so one is needed whenever there is a project to own — or always,
  // in a secondary window, which has nothing else to connect it to the main one.
  const nativeWorkspace = useNativeWorkspace(isAuthenticated);
  const { runtime, state: nativeState, acknowledgeReady } = nativeWorkspace;
  const nativeNeedsHost = nativeWorkspace.native && (!!currentProject || isSecondaryHostRoute());
  const retryButton = useRef<HTMLButtonElement>(null);
  const nativeFrozen = nativeNeedsHost && (!nativeState.ready || nativeState.busy);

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
    if (nativeFrozen && nativeState.error) retryButton.current?.focus();
  }, [nativeFrozen, nativeState.error]);

  useEffect(() => {
    if (!nativeFrozen) return;
    // The shared dialogs render through portals, so an `inert` wrapper cannot
    // reach them; the freeze has to be enforced at the document instead. The
    // recovery button stays reachable, and Tab is redirected back to it, so a
    // keyboard user is never stranded in a frozen workspace.
    const block = (event: Event) => {
      if (event instanceof KeyboardEvent && event.key === 'Tab' && retryButton.current) {
        event.preventDefault();
        event.stopImmediatePropagation();
        retryButton.current.focus();
        return;
      }
      if (event.target instanceof Element && event.target.closest('[data-native-recovery]')) return;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    const events = ['click', 'pointerdown', 'keydown', 'beforeinput', 'submit'] as const;
    for (const name of events) document.addEventListener(name, block, true);
    return () => { for (const name of events) document.removeEventListener(name, block, true); };
  }, [nativeFrozen]);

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

  // Apply theme
  useEffect(() => {
    const root = document.documentElement;
    
    // Handle system theme preference
    const getEffectiveTheme = (): 'dark' | 'light' => {
      if (theme === 'system') {
        return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
      }
      return theme;
    };
    
    const applyTheme = () => {
      const effectiveTheme = getEffectiveTheme();
      
      // Set data-theme attribute for CSS variables
      root.setAttribute('data-theme', effectiveTheme);
      
      // Toggle Tailwind dark class
      if (effectiveTheme === 'dark') {
        root.classList.add('dark');
      } else {
        root.classList.remove('dark');
      }
    };
    
    applyTheme();
    
    // Listen for system theme changes when using 'system' preference
    if (theme === 'system') {
      const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
      const handleChange = () => applyTheme();
      mediaQuery.addEventListener('change', handleChange);
      return () => mediaQuery.removeEventListener('change', handleChange);
    }
  }, [theme]);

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
      {nativeState.error && (
        <div role="alert" className="p-3" style={{ color: 'var(--hc-error)', background: 'var(--hc-bg-card)' }}>
          {nativeState.error}
          {!nativeState.ready && (
            <button type="button" ref={retryButton} data-native-recovery className="atelier-button ml-3"
              onClick={() => void nativeWorkspace.retry()}>Retry connection</button>
          )}
          {nativeState.ready && (
            <button type="button" className="ml-3 text-sm underline"
              onClick={() => void nativeWorkspace.clearError()}>Dismiss</button>
          )}
        </div>
      )}
      {nativeFrozen && nativeState.host && <div role="status" className="px-3 py-1">Synchronizing workspace…</div>}

      {/* The shared workbench: header, menus, status line, docking and the
          Cmd/Ctrl+K palette. Navigation and the active view stay ours. */}
      {nativeNeedsHost && !nativeState.host ? (
        <div role="status" className="p-4">Connecting workspace…</div>
      ) : (
        <HousecatWorkspace
          {...(nativeState.host ? { windowHost: nativeState.host } : {})}
          onDockLayoutChange={nativeWorkspace.onLayoutChange}
          frozen={nativeFrozen}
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
