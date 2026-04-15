/**
 * Welcome View
 *
 * Clean Atlassian-style projects dashboard.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import FolderOpenOutlinedIcon from '@mui/icons-material/FolderOpenOutlined';
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import AddIcon from '@mui/icons-material/Add';
import StarOutlineIcon from '@mui/icons-material/StarOutline';
import MoreHorizIcon from '@mui/icons-material/MoreHoriz';

export function WelcomeView() {
  const { projects, openProject } = useProjectStore();
  const { openNewProjectModal } = useUIStore();

  // Sort projects by modified date
  const recentProjects = [...projects]
    .sort((a, b) => new Date(b.modified_at).getTime() - new Date(a.modified_at).getTime());

  return (
    <div
      className="flex-1 overflow-auto"
      style={{ backgroundColor: 'var(--hc-bg-page)' }}
    >
      {/* Page content with proper margins */}
      <div style={{ padding: '24px', maxWidth: '1200px', margin: '0 auto' }}>
        {/* Page Header */}
        <div className="flex items-center justify-between mb-6">
          <div>
            <h1
              className="text-xl font-semibold"
              style={{ color: 'var(--hc-text)' }}
            >
              Projects
            </h1>
            <p
              className="text-sm mt-0.5"
              style={{ color: 'var(--hc-text-subtle)' }}
            >
              Manage your translation projects
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button className="btn btn-secondary">
              <FolderOpenOutlinedIcon sx={{ fontSize: 18 }} />
              <span>Open</span>
            </button>
            <button
              onClick={openNewProjectModal}
              className="btn btn-primary"
            >
              <AddIcon sx={{ fontSize: 18 }} />
              <span>Create project</span>
            </button>
          </div>
        </div>

        {/* Projects Table Card */}
        <div
          style={{
            backgroundColor: 'var(--hc-bg-card)',
            border: '1px solid var(--hc-border)',
            borderRadius: '3px',
            padding: '16px',
          }}
        >
          {recentProjects.length === 0 ? (
            /* Empty State */
            <div style={{ padding: '64px 24px', textAlign: 'center' }}>
              <DescriptionOutlinedIcon
                sx={{ fontSize: 64 }}
                style={{ color: 'var(--hc-n50)', marginBottom: '24px' }}
              />
              <h3
                style={{
                  fontSize: '16px',
                  fontWeight: 600,
                  color: 'var(--hc-text)',
                  marginBottom: '8px',
                }}
              >
                No projects yet
              </h3>
              <p
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '24px',
                  lineHeight: 1.5,
                }}
              >
                Create your first translation project to get started
              </p>
              <button
                onClick={openNewProjectModal}
                className="btn btn-primary"
              >
                <AddIcon sx={{ fontSize: 18 }} />
                <span>Create project</span>
              </button>
            </div>
          ) : (
            <>
              {/* Table Header */}
              <div
                className="grid gap-4 px-4 py-3"
                style={{
                  gridTemplateColumns: '32px 1fr 140px 100px 100px 32px',
                  borderBottom: '1px solid var(--hc-border)',
                  backgroundColor: 'var(--hc-n10)',
                }}
              >
                <div></div>
                <div className="table-header">Name</div>
                <div className="table-header">Languages</div>
                <div className="table-header">Progress</div>
                <div className="table-header">Modified</div>
                <div></div>
              </div>

              {/* Table Body */}
              <div>
                {recentProjects.map((project) => {
                  const progressPercent = project.stats.total_segments > 0
                    ? (project.stats.translated_segments / project.stats.total_segments) * 100
                    : 0;

                  return (
                    <div
                      key={project.id}
                      className="group grid gap-4 px-4 py-3 items-center transition-colors"
                      style={{
                        gridTemplateColumns: '32px 1fr 140px 100px 100px 32px',
                        borderBottom: '1px solid var(--hc-border)',
                      }}
                      onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                      onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
                    >
                      {/* Star */}
                      <button
                        className="icon-btn"
                        style={{ width: '32px', height: '32px' }}
                      >
                        <StarOutlineIcon sx={{ fontSize: 18 }} />
                      </button>

                      {/* Name */}
                      <button
                        onClick={() => openProject(project.id)}
                        className="flex items-center gap-3 text-left min-w-0"
                      >
                        <div
                          className="w-8 h-8 rounded flex items-center justify-center text-xs font-bold shrink-0"
                          style={{
                            backgroundColor: 'var(--hc-teal-500)',
                            color: 'var(--hc-text-inverse)',
                          }}
                        >
                          {project.name.charAt(0).toUpperCase()}
                        </div>
                        <div className="min-w-0">
                          <div
                            className="font-medium truncate hover:underline"
                            style={{ color: 'var(--hc-text-link)' }}
                          >
                            {project.name}
                          </div>
                          <div
                            className="text-xs"
                            style={{ color: 'var(--hc-text-subtle)' }}
                          >
                            {project.stats.total_segments} segments
                          </div>
                        </div>
                      </button>

                      {/* Languages */}
                      <div className="flex items-center gap-1 text-sm">
                        <span
                          className="font-medium"
                          style={{ color: 'var(--hc-text)' }}
                        >
                          {project.source_lang.toUpperCase()}
                        </span>
                        <span style={{ color: 'var(--hc-text-subtlest)' }}>→</span>
                        <span
                          className="font-medium"
                          style={{ color: 'var(--hc-text)' }}
                        >
                          {project.target_lang.toUpperCase()}
                        </span>
                      </div>

                      {/* Progress */}
                      <div className="flex items-center gap-2">
                        <div className="progress-bar flex-1">
                          <div
                            className="progress-bar-fill"
                            style={{ width: `${progressPercent}%` }}
                          />
                        </div>
                        <span
                          className="text-xs font-medium w-8 text-right"
                          style={{ color: 'var(--hc-text-subtle)' }}
                        >
                          {progressPercent.toFixed(0)}%
                        </span>
                      </div>

                      {/* Modified */}
                      <div
                        className="text-sm"
                        style={{ color: 'var(--hc-text-subtle)' }}
                      >
                        {formatDate(project.modified_at)}
                      </div>

                      {/* Actions */}
                      <button
                        className="icon-btn opacity-0 group-hover:opacity-100 transition-opacity"
                        style={{ width: '32px', height: '32px' }}
                      >
                        <MoreHorizIcon sx={{ fontSize: 18 }} />
                      </button>
                    </div>
                  );
                })}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

// Format dates in a friendly style
function formatDate(dateStr: string): string {
  const date = new Date(dateStr);
  const now = new Date();
  const diffMs = now.getTime() - date.getTime();
  const diffDays = Math.floor(diffMs / (1000 * 60 * 60 * 24));

  if (diffDays === 0) {
    return 'Today';
  } else if (diffDays === 1) {
    return 'Yesterday';
  } else if (diffDays < 7) {
    return `${diffDays}d ago`;
  } else {
    return date.toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
  }
}
