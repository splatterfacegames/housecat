/**
 * Welcome View
 *
 * Clean Atlassian-style projects dashboard.
 */

import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import FolderOpenOutlinedIcon from '@mui/icons-material/FolderOpenOutlined';
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import AddIcon from '@mui/icons-material/Add';
import StarOutlineIcon from '@mui/icons-material/StarOutline';
import StarIcon from '@mui/icons-material/Star';
import MoreHorizIcon from '@mui/icons-material/MoreHoriz';
import SecurityOutlinedIcon from '@mui/icons-material/SecurityOutlined';
import MemoryOutlinedIcon from '@mui/icons-material/MemoryOutlined';
import HistoryOutlinedIcon from '@mui/icons-material/HistoryOutlined';
import FileUploadOutlinedIcon from '@mui/icons-material/FileUploadOutlined';
import { openDialog } from '../../lib/tauri';

// Styles
const containerStyle: CSSProperties = {
  flex: 1,
  overflow: 'auto',
  backgroundColor: 'var(--hc-bg-page)',
};

const contentStyle: CSSProperties = {
  padding: '24px',
  maxWidth: '1200px',
  margin: '0 auto',
};

const headerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  marginBottom: '24px',
};

const titleStyle: CSSProperties = {
  fontSize: '20px',
  fontWeight: 600,
  color: 'var(--hc-text)',
  margin: 0,
};

const subtitleStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-subtle)',
  marginTop: '2px',
};

const buttonGroupStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const buttonBaseStyle: CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: '6px',
  padding: '8px 12px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '3px',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const primaryButtonStyle: CSSProperties = {
  ...buttonBaseStyle,
  backgroundColor: 'var(--hc-primary)',
  color: 'var(--hc-text-inverse)',
};

const secondaryButtonStyle: CSSProperties = {
  ...buttonBaseStyle,
  backgroundColor: 'var(--hc-bg-secondary)',
  color: 'var(--hc-text)',
  border: '1px solid var(--hc-border)',
};

const cardStyle: CSSProperties = {
  backgroundColor: 'var(--hc-bg-card)',
  border: '1px solid var(--hc-border)',
  borderRadius: '3px',
  overflow: 'hidden',
};

const emptyStateStyle: CSSProperties = {
  padding: '64px 24px',
  textAlign: 'center',
};

const emptyIconStyle: CSSProperties = {
  color: 'var(--hc-text-subtlest)',
  marginBottom: '24px',
};

const emptyTitleStyle: CSSProperties = {
  fontSize: '16px',
  fontWeight: 600,
  color: 'var(--hc-text)',
  marginBottom: '8px',
};

const emptyDescStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-subtle)',
  marginBottom: '24px',
  lineHeight: 1.5,
};

const tableHeaderStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '32px 1fr 140px 100px 100px 32px',
  gap: '16px',
  padding: '12px 16px',
  borderBottom: '1px solid var(--hc-border)',
  backgroundColor: 'var(--hc-bg-secondary)',
};

const tableHeaderCellStyle: CSSProperties = {
  fontSize: '11px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  textTransform: 'uppercase',
  letterSpacing: '0.5px',
};

const tableRowStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '32px 1fr 140px 100px 100px 32px',
  gap: '16px',
  padding: '12px 16px',
  alignItems: 'center',
  borderBottom: '1px solid var(--hc-border)',
  transition: 'background-color 0.1s',
};

const iconButtonStyle: CSSProperties = {
  width: '32px',
  height: '32px',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  background: 'none',
  border: 'none',
  borderRadius: '3px',
  cursor: 'pointer',
  color: 'var(--hc-text-subtle)',
  transition: 'background-color 0.1s, color 0.1s',
};

const nameCellStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  background: 'none',
  border: 'none',
  padding: 0,
  cursor: 'pointer',
  textAlign: 'left',
  minWidth: 0,
};

const avatarStyle: CSSProperties = {
  width: '32px',
  height: '32px',
  borderRadius: '3px',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  fontSize: '12px',
  fontWeight: 700,
  flexShrink: 0,
  backgroundColor: 'var(--hc-teal-500)',
  color: 'var(--hc-text-inverse)',
};

const nameContainerStyle: CSSProperties = {
  minWidth: 0,
  overflow: 'hidden',
};

const nameTextStyle: CSSProperties = {
  fontWeight: 500,
  color: 'var(--hc-text-link)',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  whiteSpace: 'nowrap',
};

const segmentCountStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-subtle)',
  marginTop: '2px',
};

const langCellStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '4px',
  fontSize: '14px',
};

const langCodeStyle: CSSProperties = {
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const langArrowStyle: CSSProperties = {
  color: 'var(--hc-text-subtlest)',
};

const progressCellStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const progressBarContainerStyle: CSSProperties = {
  flex: 1,
  height: '6px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '3px',
  overflow: 'hidden',
};

const progressBarFillStyle: CSSProperties = {
  height: '100%',
  backgroundColor: 'var(--hc-primary)',
  borderRadius: '3px',
  transition: 'width 0.3s ease',
};

const progressTextStyle: CSSProperties = {
  fontSize: '12px',
  fontWeight: 500,
  color: 'var(--hc-text-subtle)',
  width: '32px',
  textAlign: 'right',
};

const modifiedCellStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-subtle)',
};

const actionsCellStyle: CSSProperties = {
  opacity: 0,
  transition: 'opacity 0.1s',
};

function OnboardingCard({
  Icon, title, description, action,
}: { Icon: React.ComponentType<{ sx?: object }>; title: string; description: string; action?: React.ReactNode }) {
  return <div style={{ padding: '16px', border: '1px solid var(--hc-border)', borderRadius: '6px', backgroundColor: 'var(--hc-bg-secondary)', minHeight: '128px' }}>
    <Icon sx={{ fontSize: 22 }} />
    <div style={{ fontSize: '13px', fontWeight: 600, color: 'var(--hc-text)', marginTop: '8px' }}>{title}</div>
    <div style={{ fontSize: '12px', lineHeight: 1.45, color: 'var(--hc-text-subtle)', marginTop: '4px' }}>{description}</div>
    {action}
  </div>;
}

export function WelcomeView() {
  const { projects, openProject } = useProjectStore();
  const { openNewProjectModal, openNewTmModal, setPendingImportPath } = useUIStore();
  const [hoveredRow, setHoveredRow] = useState<string | null>(null);
  const [starredProjects, setStarredProjects] = useState<Set<string>>(new Set());
  const pickerRequestRef = useRef(0);
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      pickerRequestRef.current += 1;
    };
  }, []);
  const handleImportFirstFile = async () => {
    const request = ++pickerRequestRef.current;
    try {
      const selected = await openDialog({ multiple: false, title: 'Select file to import', filters: [{ name: 'All Files', extensions: ['*'] }] });
      if (mountedRef.current && request === pickerRequestRef.current && typeof selected === 'string') {
      setPendingImportPath(selected);
      openNewProjectModal();
      }
    } catch (error) {
      console.debug('File picker cancelled or failed:', error);
    }
  };

  // Sort projects by modified date
  const recentProjects = [...projects]
    .sort((a, b) => new Date(b.modified_at).getTime() - new Date(a.modified_at).getTime());

  const toggleStar = (projectId: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setStarredProjects(prev => {
      const next = new Set(prev);
      if (next.has(projectId)) {
        next.delete(projectId);
      } else {
        next.add(projectId);
      }
      return next;
    });
  };

  return (
    <div style={containerStyle}>
      <div style={contentStyle}>
        {/* Page Header */}
        <div style={headerStyle}>
          <div>
            <h1 style={titleStyle}>Projects</h1>
            <p style={subtitleStyle}>Manage your translation projects</p>
          </div>
          <div style={buttonGroupStyle}>
            <button
              style={secondaryButtonStyle}
              onClick={handleImportFirstFile}
              onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
              onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)'}
            >
              <FolderOpenOutlinedIcon sx={{ fontSize: 18 }} />
              <span>Import a file</span>
            </button>
            <button
              onClick={openNewProjectModal}
              style={primaryButtonStyle}
              onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-primary-hover)'}
              onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-primary)'}
            >
              <AddIcon sx={{ fontSize: 18 }} />
              <span>Create project</span>
            </button>
          </div>
        </div>

        {/* Projects Table Card */}
        <div style={cardStyle}>
          {recentProjects.length === 0 ? (
            /* Empty State */
            <div style={emptyStateStyle}>
              <DescriptionOutlinedIcon
                sx={{ fontSize: 64 }}
                style={emptyIconStyle}
              />
              <h3 style={emptyTitleStyle}>No projects yet</h3>
              <p style={emptyDescStyle}>
                HouseCat keeps your work local. Create a project for your game or localization
                files, then translate with your own memories and built-in version control.
              </p>
              <div style={{ ...buttonGroupStyle, justifyContent: 'center', marginBottom: '32px' }}>
              <button
                onClick={openNewProjectModal}
                style={primaryButtonStyle}
                onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-primary-hover)'}
                onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-primary)'}
              >
                <AddIcon sx={{ fontSize: 18 }} />
                <span>Create project</span>
              </button>
              <button onClick={handleImportFirstFile} style={secondaryButtonStyle}><FileUploadOutlinedIcon sx={{ fontSize: 18 }} /><span>Import a file</span></button>
              </div>
              <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: '12px', maxWidth: '780px', margin: '0 auto', textAlign: 'left' }}>
                <OnboardingCard Icon={SecurityOutlinedIcon} title="Your files stay local" description="Projects and translation memories live on your disk." />
                <OnboardingCard Icon={MemoryOutlinedIcon} title="Master TM + Project TM" description="Keep your career corpus protected while project work stays exportable." action={<button onClick={() => openNewTmModal('master')} style={{ ...secondaryButtonStyle, marginTop: '10px', padding: '6px 8px', fontSize: '12px' }}>Set up Master TM</button>} />
                <OnboardingCard Icon={HistoryOutlinedIcon} title="Version control built in" description="Create checkpoints and review changes as you translate." />
              </div>
            </div>
          ) : (
            <>
              {/* Table Header */}
              <div style={tableHeaderStyle}>
                <div></div>
                <div style={tableHeaderCellStyle}>Name</div>
                <div style={tableHeaderCellStyle}>Languages</div>
                <div style={tableHeaderCellStyle}>Progress</div>
                <div style={tableHeaderCellStyle}>Modified</div>
                <div></div>
              </div>

              {/* Table Body */}
              <div>
                {recentProjects.map((project) => {
                  const progressPercent = project.stats.total_segments > 0
                    ? (project.stats.translated_segments / project.stats.total_segments) * 100
                    : 0;
                  const isHovered = hoveredRow === project.id;
                  const isStarred = starredProjects.has(project.id);

                  return (
                    <div
                      key={project.id}
                      style={{
                        ...tableRowStyle,
                        backgroundColor: isHovered ? 'var(--hc-bg-hover)' : 'transparent',
                      }}
                      onMouseEnter={() => setHoveredRow(project.id)}
                      onMouseLeave={() => setHoveredRow(null)}
                    >
                      {/* Star */}
                      <button
                        onClick={(e) => toggleStar(project.id, e)}
                        style={{
                          ...iconButtonStyle,
                          color: isStarred ? 'var(--hc-warning)' : 'var(--hc-text-subtle)',
                        }}
                        onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                        onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
                      >
                        {isStarred ? (
                          <StarIcon sx={{ fontSize: 18 }} />
                        ) : (
                          <StarOutlineIcon sx={{ fontSize: 18 }} />
                        )}
                      </button>

                      {/* Name */}
                      <button
                        onClick={() => openProject(project.id)}
                        style={nameCellStyle}
                      >
                        <div style={avatarStyle}>
                          {project.name.charAt(0).toUpperCase()}
                        </div>
                        <div style={nameContainerStyle}>
                          <div style={nameTextStyle}>
                            {project.name}
                          </div>
                          <div style={segmentCountStyle}>
                            {project.stats.total_segments} segments
                          </div>
                        </div>
                      </button>

                      {/* Languages */}
                      <div style={langCellStyle}>
                        <span style={langCodeStyle}>
                          {project.source_lang.toUpperCase()}
                        </span>
                        <span style={langArrowStyle}>→</span>
                        <span style={langCodeStyle}>
                          {project.target_lang.toUpperCase()}
                        </span>
                      </div>

                      {/* Progress */}
                      <div style={progressCellStyle}>
                        <div style={progressBarContainerStyle}>
                          <div
                            style={{
                              ...progressBarFillStyle,
                              width: `${progressPercent}%`,
                            }}
                          />
                        </div>
                        <span style={progressTextStyle}>
                          {progressPercent.toFixed(0)}%
                        </span>
                      </div>

                      {/* Modified */}
                      <div style={modifiedCellStyle}>
                        {formatDate(project.modified_at)}
                      </div>

                      {/* Actions */}
                      <button
                        style={{
                          ...iconButtonStyle,
                          ...actionsCellStyle,
                          opacity: isHovered ? 1 : 0,
                        }}
                        onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                        onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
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
