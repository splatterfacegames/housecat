/**
 * Welcome View
 * 
 * Shown when no project is open. Displays recent projects and quick actions.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import {
  FolderPlusIcon,
  FolderOpenIcon,
  ClockIcon,
  DocumentTextIcon,
} from '@heroicons/react/24/outline';

export function WelcomeView() {
  const { projects, openProject, isLoading } = useProjectStore();
  const { openNewProjectModal } = useUIStore();

  // Sort projects by modified date
  const recentProjects = [...projects]
    .sort((a, b) => new Date(b.modified_at).getTime() - new Date(a.modified_at).getTime())
    .slice(0, 5);

  return (
    <div className="h-full flex items-center justify-center bg-[var(--bg-primary)]">
      <div className="max-w-2xl w-full mx-auto px-8">
        {/* Hero section */}
        <div className="text-center mb-12">
          <h1 className="text-4xl font-bold text-[var(--accent-primary)] mb-3">
            HouseCat
          </h1>
          <p className="text-lg text-[var(--text-secondary)]">
            Free, open-source CAT tool for independent translators
          </p>
          <p className="text-sm text-[var(--text-muted)] mt-2">
            Your translations, your TM, your clients
          </p>
        </div>

        {/* Quick actions */}
        <div className="grid grid-cols-2 gap-4 mb-12">
          <button
            onClick={openNewProjectModal}
            className="flex items-center gap-4 p-6 rounded-lg bg-[var(--bg-secondary)] border border-[var(--border-color)] hover:border-[var(--accent-primary)] transition-colors group"
          >
            <div className="p-3 rounded-lg bg-[var(--accent-primary)] bg-opacity-10 group-hover:bg-opacity-20 transition-colors">
              <FolderPlusIcon className="w-8 h-8 text-[var(--accent-primary)]" />
            </div>
            <div className="text-left">
              <h3 className="font-medium text-[var(--text-primary)]">
                New Project
              </h3>
              <p className="text-sm text-[var(--text-secondary)]">
                Start a new translation project
              </p>
            </div>
          </button>

          <button
            onClick={() => {
              // TODO: Implement file picker for opening existing project
            }}
            className="flex items-center gap-4 p-6 rounded-lg bg-[var(--bg-secondary)] border border-[var(--border-color)] hover:border-[var(--accent-primary)] transition-colors group"
          >
            <div className="p-3 rounded-lg bg-[var(--accent-primary)] bg-opacity-10 group-hover:bg-opacity-20 transition-colors">
              <FolderOpenIcon className="w-8 h-8 text-[var(--accent-primary)]" />
            </div>
            <div className="text-left">
              <h3 className="font-medium text-[var(--text-primary)]">
                Open Project
              </h3>
              <p className="text-sm text-[var(--text-secondary)]">
                Open an existing project folder
              </p>
            </div>
          </button>
        </div>

        {/* Recent projects */}
        {recentProjects.length > 0 && (
          <div>
            <h2 className="flex items-center gap-2 text-sm font-medium text-[var(--text-secondary)] uppercase mb-4">
              <ClockIcon className="w-4 h-4" />
              Recent Projects
            </h2>
            <div className="space-y-2">
              {recentProjects.map((project) => (
                <button
                  key={project.id}
                  onClick={() => openProject(project.id)}
                  disabled={isLoading}
                  className="w-full flex items-center gap-4 p-4 rounded-lg bg-[var(--bg-secondary)] border border-[var(--border-color)] hover:border-[var(--accent-primary)] transition-colors text-left disabled:opacity-50"
                >
                  <DocumentTextIcon className="w-6 h-6 text-[var(--text-muted)]" />
                  <div className="flex-1 min-w-0">
                    <h3 className="font-medium text-[var(--text-primary)] truncate">
                      {project.name}
                    </h3>
                    <p className="text-sm text-[var(--text-secondary)]">
                      {project.source_lang} → {project.target_lang}
                    </p>
                  </div>
                  <div className="text-right text-sm text-[var(--text-muted)]">
                    <div>
                      {project.stats.translated_segments} / {project.stats.total_segments}
                    </div>
                    <div>
                      {formatDate(project.modified_at)}
                    </div>
                  </div>
                </button>
              ))}
            </div>
          </div>
        )}

        {/* Empty state */}
        {projects.length === 0 && (
          <div className="text-center text-[var(--text-muted)]">
            <p>No recent projects</p>
            <p className="text-sm mt-1">
              Create a new project to get started
            </p>
          </div>
        )}

        {/* Features highlight */}
        <div className="mt-12 grid grid-cols-3 gap-6 text-center text-sm">
          <div>
            <div className="font-medium text-[var(--text-primary)]">Dual TM System</div>
            <div className="text-[var(--text-muted)]">Master + Project TMs</div>
          </div>
          <div>
            <div className="font-medium text-[var(--text-primary)]">Version Control</div>
            <div className="text-[var(--text-muted)]">Built-in Git integration</div>
          </div>
          <div>
            <div className="font-medium text-[var(--text-primary)]">Local-First</div>
            <div className="text-[var(--text-muted)]">Your data stays yours</div>
          </div>
        </div>
      </div>
    </div>
  );
}

function formatDate(dateString: string): string {
  const date = new Date(dateString);
  const now = new Date();
  const diff = now.getTime() - date.getTime();
  const days = Math.floor(diff / (1000 * 60 * 60 * 24));

  if (days === 0) return 'Today';
  if (days === 1) return 'Yesterday';
  if (days < 7) return `${days} days ago`;
  return date.toLocaleDateString();
}
