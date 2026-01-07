/**
 * Sidebar Component
 * 
 * Navigation sidebar with project files and quick actions.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { 
  FolderIcon, 
  DocumentTextIcon,
  LanguageIcon,
  BookOpenIcon,
  ClockIcon,
  Cog6ToothIcon,
  PlusIcon,
} from '@heroicons/react/24/outline';

export function Sidebar() {
  const { currentProject, files, currentFile, selectFile } = useProjectStore();
  const { 
    currentView, 
    setCurrentView, 
    leftPanelWidth,
    openImportFileModal,
  } = useUIStore();

  if (!currentProject) return null;

  const navItems = [
    { id: 'editor', label: 'Editor', icon: DocumentTextIcon },
    { id: 'tm', label: 'Translation Memory', icon: LanguageIcon },
    { id: 'glossary', label: 'Glossary', icon: BookOpenIcon },
    { id: 'git', label: 'Version History', icon: ClockIcon },
    { id: 'project-settings', label: 'Project Settings', icon: Cog6ToothIcon },
  ] as const;

  return (
    <aside 
      className="h-full bg-[var(--bg-secondary)] border-r border-[var(--border-color)] flex flex-col"
      style={{ width: leftPanelWidth }}
    >
      {/* Project name */}
      <div className="p-3 border-b border-[var(--border-color)]">
        <div className="flex items-center gap-2">
          <FolderIcon className="w-5 h-5 text-[var(--accent-primary)]" />
          <span className="font-medium truncate">{currentProject.name}</span>
        </div>
        <div className="text-xs text-[var(--text-secondary)] mt-1">
          {currentProject.source_lang} → {currentProject.target_lang}
        </div>
      </div>

      {/* Navigation */}
      <nav className="p-2 border-b border-[var(--border-color)]">
        {navItems.map((item) => (
          <button
            key={item.id}
            onClick={() => setCurrentView(item.id)}
            className={`w-full flex items-center gap-2 px-3 py-2 rounded text-sm transition-colors ${
              currentView === item.id
                ? 'bg-[var(--accent-primary)] text-white'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
            }`}
          >
            <item.icon className="w-4 h-4" />
            {item.label}
          </button>
        ))}
      </nav>

      {/* Files section */}
      <div className="flex-1 overflow-hidden flex flex-col">
        <div className="flex items-center justify-between p-2 border-b border-[var(--border-color)]">
          <span className="text-xs font-medium text-[var(--text-secondary)] uppercase">
            Files
          </span>
          <button
            onClick={openImportFileModal}
            className="p-1 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            title="Import file"
          >
            <PlusIcon className="w-4 h-4" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-2">
          {files.length === 0 ? (
            <div className="text-center text-[var(--text-muted)] text-sm py-4">
              <p>No files imported</p>
              <button
                onClick={openImportFileModal}
                className="mt-2 text-[var(--accent-primary)] hover:underline"
              >
                Import a file
              </button>
            </div>
          ) : (
            <ul className="space-y-1">
              {files.map((file) => (
                <li key={file.id}>
                  <button
                    onClick={() => selectFile(file)}
                    className={`w-full flex items-center gap-2 px-2 py-1.5 rounded text-sm transition-colors ${
                      currentFile?.id === file.id
                        ? 'bg-[var(--bg-tertiary)] text-[var(--text-primary)]'
                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                    }`}
                  >
                    <DocumentTextIcon className="w-4 h-4 flex-shrink-0" />
                    <span className="truncate">{file.filename}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      {/* Project stats */}
      <div className="p-3 border-t border-[var(--border-color)] text-xs text-[var(--text-secondary)]">
        <div className="flex justify-between">
          <span>Segments:</span>
          <span>{currentProject.stats.total_segments}</span>
        </div>
        <div className="flex justify-between">
          <span>Translated:</span>
          <span>
            {currentProject.stats.translated_segments} (
            {currentProject.stats.total_segments > 0
              ? Math.round(
                  (currentProject.stats.translated_segments /
                    currentProject.stats.total_segments) *
                    100
                )
              : 0}
            %)
          </span>
        </div>
      </div>
    </aside>
  );
}
