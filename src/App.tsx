import { useEffect } from 'react';
import { useUIStore } from './stores/uiStore';
import { useSettingsStore } from './stores/settingsStore';
import { useProjectStore } from './stores/projectStore';
import { useAuthStore } from './stores/authStore';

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

// Auth
import { AuthModal } from './components/auth/AuthModal';

// Modals
import { SettingsModal } from './components/modals/SettingsModal';
import { NewProjectModal } from './components/modals/NewProjectModal';
import { ImportFileModal } from './components/modals/ImportFileModal';

function App() {
  const { currentView, settingsModalOpen, newProjectModalOpen, importFileModalOpen, theme } = useUIStore();
  const { loadSettings } = useSettingsStore();
  const { currentProject, loadProjects } = useProjectStore();
  const { isAuthenticated, isLoading: authLoading, checkAuth } = useAuthStore();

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
    document.documentElement.setAttribute('data-theme', theme);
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
      case 'git':
        return <GitView />;
      default:
        return <EditorView />;
    }
  };

  // Show loading state while checking auth
  if (authLoading) {
    return (
      <div className="h-full flex items-center justify-center bg-[#F8F9FA]">
        <div className="text-center">
          <div className="w-12 h-12 mx-auto mb-4 rounded-xl bg-[#1A73E8] flex items-center justify-center animate-pulse">
            <svg className="w-6 h-6 text-white" fill="currentColor" viewBox="0 0 24 24">
              <path d="M12 2L2 7l10 5 10-5-10-5zM2 17l10 5 10-5M2 12l10 5 10-5"/>
            </svg>
          </div>
          <p className="text-[#5F6368]">Loading...</p>
        </div>
      </div>
    );
  }

  // Show auth modal if not authenticated
  if (!isAuthenticated) {
    return <AuthModal />;
  }

  return (
    <div className="h-full flex flex-col bg-slate-50">
      {/* Header */}
      <Header />

      {/* Main content area */}
      <div className="flex-1 flex overflow-hidden">
        {/* Sidebar - only show when project is open */}
        {currentProject && <Sidebar />}

        {/* Main content */}
        <main className="flex-1 overflow-hidden">
          {renderMainContent()}
        </main>
      </div>

      {/* Status bar */}
      <StatusBar />

      {/* Modals */}
      {settingsModalOpen && <SettingsModal />}
      {newProjectModalOpen && <NewProjectModal />}
      {importFileModalOpen && <ImportFileModal />}
    </div>
  );
}

export default App;
