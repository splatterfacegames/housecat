import { useEffect } from 'react';
import { useUIStore } from './stores/uiStore';
import { useSettingsStore } from './stores/settingsStore';
import { useProjectStore } from './stores/projectStore';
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

// Modals
import { SettingsModal } from './components/modals/SettingsModal';
import { NewProjectModal } from './components/modals/NewProjectModal';
import { ImportFileModal } from './components/modals/ImportFileModal';
import { ExportFileModal } from './components/modals/ExportFileModal';

function App() {
  const { 
    currentView, 
    settingsModalOpen, 
    newProjectModalOpen, 
    importFileModalOpen, 
    exportFileModalOpen,
    exportFileContext,
    closeExportFileModal,
    theme 
  } = useUIStore();
  const { loadSettings } = useSettingsStore();
  const { currentProject, loadProjects } = useProjectStore();

  // Enable global keyboard shortcuts
  useKeyboardShortcuts();

  // Load settings and projects on mount
  useEffect(() => {
    loadSettings();
    loadProjects();
  }, [loadSettings, loadProjects]);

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
      case 'git':
        return <GitView />;
      default:
        return <EditorView />;
    }
  };

  return (
    <div className="h-full flex flex-col bg-[var(--hc-surface-container-low)]">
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
      {exportFileModalOpen && exportFileContext && (
        <ExportFileModal 
          fileId={exportFileContext.fileId}
          filename={exportFileContext.filename}
          onClose={closeExportFileModal}
        />
      )}
    </div>
  );
}

export default App;
