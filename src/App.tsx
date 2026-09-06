import { useEffect } from 'react';
import { useAppTheme } from './hooks/useAppTheme';
import { useEditorWorkspaceData } from './hooks/useEditorWorkspaceData';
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
import { GitView } from './components/views/GitView';
import { PromptsView } from './components/prompts';
import { CharacterCardsView, VoiceView } from './components/character';
import { ProjectContextView } from './components/context';

// Auth
import { AuthModal } from './components/auth/AuthModal';

// Modals
import { SettingsModal } from './components/modals/SettingsModal';
import { NewProjectModal } from './components/modals/NewProjectModal';
import { ImportFileModal } from './components/modals/ImportFileModal';
import { ExportFileModal } from './components/modals/ExportFileModal';
import { BatchTranslationDialog } from './components/translation/BatchTranslationDialog';
import { SetupWizard } from './components/modals/SetupWizard';
import { KeyboardShortcutsDialog } from './components/help/KeyboardShortcutsDialog';

// Notifications
import { NewFilesNotification } from './components/notifications/NewFilesNotification';

function App() {
  const {
    currentView,
    settingsModalOpen,
    newProjectModalOpen,
    importFileModalOpen,
    exportFileModalOpen,
    exportFileContext,
    closeExportFileModal,
    batchTranslationModalOpen,
    batchTranslationSelectedIds,
    closeBatchTranslationModal,
    keyboardShortcutsModalOpen,
    closeKeyboardShortcutsModal,
  } = useUIStore();
  const { settings, loadSettings, isLoading: settingsLoading } = useSettingsStore();

  const effectiveTheme = useAppTheme();
  const { currentProject, loadProjects } = useProjectStore();
  const { isAuthenticated, isLoading: authLoading, checkAuth } = useAuthStore();

  useEditorWorkspaceData(isAuthenticated && settings.setup_completed);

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
    root.setAttribute('data-theme', effectiveTheme);
    root.classList.toggle('dark', effectiveTheme === 'dark');
  }, [effectiveTheme]);

  // Render the appropriate view based on current state
  const renderMainContent = () => {
    if (!currentProject) {
      return <WelcomeView />;
    }

    switch (currentView) {
      case 'context':
        return <ProjectContextView />;
      case 'editor':
        return <EditorView />;
      case 'project-settings':
        return <ProjectSettingsView />;
      case 'tm':
        return <TMView />;
      case 'glossary':
        return <GlossaryView />;
      case 'prompts':
        return <PromptsView />;
      case 'characters':
        return <CharacterCardsView />;
      case 'voice':
        return <VoiceView />;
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

  // Show setup wizard if not completed (but only after settings are loaded)
  if (!settingsLoading && !settings.setup_completed) {
    return <SetupWizard />;
  }

  return (
    <div className="h-screen flex flex-col" style={{ backgroundColor: 'var(--hc-bg-page)' }}>
      <HousecatWorkspace theme={effectiveTheme} navigation={currentProject ? <Sidebar /> : <p className="p-4">Open or create a project to begin.</p>}>
        {renderMainContent()}
      </HousecatWorkspace>
      
      {/* Modals */}
      <KeyboardShortcutsDialog isOpen={keyboardShortcutsModalOpen} onClose={closeKeyboardShortcutsModal} />
      {settingsModalOpen && <SettingsModal />}
      {newProjectModalOpen && <NewProjectModal />}
      {importFileModalOpen && <ImportFileModal />}
      {exportFileModalOpen && exportFileContext && (
        <ExportFileModal
          fileId={exportFileContext.fileId}
          filename={exportFileContext.filename}
          onClose={closeExportFileModal}
        />
      )}
      {batchTranslationModalOpen && (
        <BatchTranslationDialog
          isOpen={batchTranslationModalOpen}
          onClose={closeBatchTranslationModal}
          selectedSegmentIds={batchTranslationSelectedIds}
        />
      )}

      {/* File watcher notifications */}
      {currentProject && <NewFilesNotification />}
    </div>
  );
}

export default App;
