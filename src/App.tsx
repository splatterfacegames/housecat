import { useEffect } from 'react';
import { useUIStore } from './stores/uiStore';
import { useSettingsStore } from './stores/settingsStore';
import { useProjectStore } from './stores/projectStore';
import { useAuthStore } from './stores/authStore';
import { useKeyboardShortcuts } from './hooks';

// Layout components
import { Sidebar } from './components/layout/Sidebar';
import { Header } from './components/layout/Header';
import { StatusBar } from './components/layout/StatusBar';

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

  // Use theme from persisted settings
  const theme = settings.theme;
  const { currentProject, loadProjects } = useProjectStore();
  const { isAuthenticated, isLoading: authLoading, checkAuth } = useAuthStore();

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
      {/* Header */}
      <Header />

      {/* Main content area */}
      <div className="flex-1 flex overflow-hidden">
        {/* Sidebar - only show when project is open */}
        {currentProject && <Sidebar />}

        {/* Main content */}
        <main className="flex-1 overflow-hidden flex flex-col">
          {renderMainContent()}
        </main>
      </div>

      {/* Status bar */}
      <StatusBar />
      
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
