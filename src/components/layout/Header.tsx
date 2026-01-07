/**
 * Header Component
 * 
 * Top navigation bar with project controls and global actions.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import {
  Bars3Icon,
  Cog6ToothIcon,
  FolderOpenIcon,
  ArrowDownTrayIcon,
  ArrowUpTrayIcon,
  BookmarkIcon,
} from '@heroicons/react/24/outline';

export function Header() {
  const { currentProject } = useProjectStore();
  const { 
    openSettingsModal, 
    openNewProjectModal,
    openImportFileModal,
    openExportFileModal,
    openCheckpointModal,
    toggleLeftPanel,
    leftPanelOpen,
  } = useUIStore();

  return (
    <header className="h-12 bg-[var(--bg-secondary)] border-b border-[var(--border-color)] flex items-center justify-between px-3">
      {/* Left section */}
      <div className="flex items-center gap-2">
        {/* Toggle sidebar button */}
        {currentProject && (
          <button
            onClick={toggleLeftPanel}
            className={`p-2 rounded hover:bg-[var(--bg-hover)] transition-colors ${
              leftPanelOpen ? 'text-[var(--accent-primary)]' : 'text-[var(--text-secondary)]'
            }`}
            title={leftPanelOpen ? 'Hide sidebar' : 'Show sidebar'}
          >
            <Bars3Icon className="w-5 h-5" />
          </button>
        )}

        {/* Logo/Brand */}
        <div className="flex items-center gap-2">
          <span className="text-lg font-bold text-[var(--accent-primary)]">
            HouseCat
          </span>
          <span className="text-xs text-[var(--text-muted)] hidden sm:inline">
            CAT Tool
          </span>
        </div>
      </div>

      {/* Center section - Project name */}
      {currentProject && (
        <div className="flex items-center gap-2 text-sm">
          <span className="text-[var(--text-secondary)]">
            {currentProject.name}
          </span>
          <span className="text-[var(--text-muted)]">
            ({currentProject.source_lang} → {currentProject.target_lang})
          </span>
        </div>
      )}

      {/* Right section - Actions */}
      <div className="flex items-center gap-1">
        {!currentProject ? (
          <>
            <button
              onClick={openNewProjectModal}
              className="flex items-center gap-1.5 px-3 py-1.5 text-sm bg-[var(--accent-primary)] text-white rounded hover:opacity-90 transition-opacity"
            >
              <FolderOpenIcon className="w-4 h-4" />
              <span className="hidden sm:inline">New Project</span>
            </button>
          </>
        ) : (
          <>
            {/* Import */}
            <button
              onClick={openImportFileModal}
              className="p-2 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
              title="Import file"
            >
              <ArrowDownTrayIcon className="w-5 h-5" />
            </button>

            {/* Export */}
            <button
              onClick={openExportFileModal}
              className="p-2 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
              title="Export file"
            >
              <ArrowUpTrayIcon className="w-5 h-5" />
            </button>

            {/* Create checkpoint */}
            <button
              onClick={openCheckpointModal}
              className="p-2 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
              title="Create checkpoint"
            >
              <BookmarkIcon className="w-5 h-5" />
            </button>

            <div className="w-px h-6 bg-[var(--border-color)] mx-1" />
          </>
        )}

        {/* Settings */}
        <button
          onClick={openSettingsModal}
          className="p-2 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
          title="Settings"
        >
          <Cog6ToothIcon className="w-5 h-5" />
        </button>
      </div>
    </header>
  );
}
