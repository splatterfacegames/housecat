/**
 * Sidebar Component
 *
 * Clean Atlassian-style left navigation panel.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';

// MUI Icons
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import MenuBookOutlinedIcon from '@mui/icons-material/MenuBookOutlined';
import HistoryOutlinedIcon from '@mui/icons-material/HistoryOutlined';
import SettingsOutlinedIcon from '@mui/icons-material/SettingsOutlined';
import AddIcon from '@mui/icons-material/Add';
import InsertDriveFileOutlinedIcon from '@mui/icons-material/InsertDriveFileOutlined';
import FileDownloadOutlinedIcon from '@mui/icons-material/FileDownloadOutlined';
import MoreHorizIcon from '@mui/icons-material/MoreHoriz';
import KeyboardArrowDownIcon from '@mui/icons-material/KeyboardArrowDown';

export function Sidebar() {
  const { currentProject, files, currentFile, selectFile } = useProjectStore();
  const {
    currentView,
    setCurrentView,
    leftPanelOpen,
    leftPanelWidth,
    openImportFileModal,
    openExportFileModal,
  } = useUIStore();

  if (!currentProject || !leftPanelOpen) return null;

  const navItems = [
    { id: 'editor', label: 'Editor', Icon: DescriptionOutlinedIcon },
    { id: 'tm', label: 'Translation Memory', Icon: TranslateOutlinedIcon },
    { id: 'glossary', label: 'Glossary', Icon: MenuBookOutlinedIcon },
    { id: 'git', label: 'History', Icon: HistoryOutlinedIcon },
    { id: 'project-settings', label: 'Project settings', Icon: SettingsOutlinedIcon },
  ] as const;

  const progressPercent = currentProject.stats.total_segments > 0
    ? (currentProject.stats.translated_segments / currentProject.stats.total_segments) * 100
    : 0;

  return (
    <aside
      style={{
        width: leftPanelWidth,
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        backgroundColor: 'var(--hc-bg-sidebar)',
        borderRight: '1px solid var(--hc-border)',
        userSelect: 'none',
        flexShrink: 0,
      }}
    >
      {/* Project Header */}
      <div
        style={{
          padding: '12px 16px',
          borderBottom: '1px solid var(--hc-border)',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
          <div
            style={{
              width: '32px',
              height: '32px',
              borderRadius: '3px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontSize: '14px',
              fontWeight: 700,
              backgroundColor: 'var(--hc-teal-500)',
              color: 'var(--hc-text-inverse)',
              flexShrink: 0,
            }}
          >
            {currentProject.name.charAt(0).toUpperCase()}
          </div>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div
              style={{
                fontSize: '14px',
                fontWeight: 600,
                color: 'var(--hc-text)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {currentProject.name}
            </div>
            <div
              style={{
                fontSize: '12px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              {currentProject.source_lang.toUpperCase()} → {currentProject.target_lang.toUpperCase()}
            </div>
          </div>
          <button className="icon-btn" style={{ width: '28px', height: '28px' }}>
            <MoreHorizIcon sx={{ fontSize: 18 }} />
          </button>
        </div>
      </div>

      {/* Main Navigation */}
      <nav style={{ padding: '8px 0' }}>
        {navItems.map((item) => {
          const isActive = currentView === item.id;
          return (
            <button
              key={item.id}
              onClick={() => setCurrentView(item.id)}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: '12px',
                padding: '8px 16px',
                fontSize: '14px',
                fontWeight: 500,
                backgroundColor: isActive ? 'var(--hc-bg-selected)' : 'transparent',
                color: isActive ? 'var(--hc-primary)' : 'var(--hc-text)',
                border: 'none',
                cursor: 'pointer',
                position: 'relative',
                textAlign: 'left',
              }}
              onMouseEnter={(e) => {
                if (!isActive) e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
              }}
              onMouseLeave={(e) => {
                if (!isActive) e.currentTarget.style.backgroundColor = 'transparent';
              }}
            >
              {/* Active indicator */}
              {isActive && (
                <div
                  style={{
                    position: 'absolute',
                    left: 0,
                    top: '50%',
                    transform: 'translateY(-50%)',
                    width: '3px',
                    height: '20px',
                    borderRadius: '0 2px 2px 0',
                    backgroundColor: 'var(--hc-primary)',
                  }}
                />
              )}
              <item.Icon sx={{ fontSize: 20 }} />
              <span>{item.label}</span>
            </button>
          );
        })}
      </nav>

      {/* Divider */}
      <div
        style={{
          height: '1px',
          backgroundColor: 'var(--hc-border)',
          margin: '4px 16px',
        }}
      />

      {/* Files Section */}
      <div
        style={{
          flex: 1,
          overflow: 'hidden',
          display: 'flex',
          flexDirection: 'column',
          minHeight: 0,
        }}
      >
        {/* Section Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '8px 16px',
          }}
        >
          <button
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              fontSize: '11px',
              fontWeight: 600,
              color: 'var(--hc-text-subtle)',
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              backgroundColor: 'transparent',
              border: 'none',
              cursor: 'pointer',
            }}
          >
            <KeyboardArrowDownIcon sx={{ fontSize: 16 }} />
            <span>Files</span>
          </button>
          <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
            <button
              onClick={openImportFileModal}
              className="icon-btn"
              style={{ width: '24px', height: '24px' }}
              title="Import file"
            >
              <AddIcon sx={{ fontSize: 16 }} />
            </button>
            <button
              className="icon-btn"
              style={{ width: '24px', height: '24px' }}
              title="More options"
            >
              <MoreHorizIcon sx={{ fontSize: 16 }} />
            </button>
          </div>
        </div>

        {/* File List */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            padding: '0 8px 8px',
          }}
        >
          {files.length === 0 ? (
            <div style={{ textAlign: 'center', padding: '32px 0' }}>
              <InsertDriveFileOutlinedIcon
                sx={{ fontSize: 40 }}
                style={{ color: 'var(--hc-n50)', marginBottom: '8px' }}
              />
              <p
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text-subtle)',
                }}
              >
                No files imported
              </p>
              <button
                onClick={openImportFileModal}
                style={{
                  marginTop: '8px',
                  fontSize: '14px',
                  color: 'var(--hc-text-link)',
                  backgroundColor: 'transparent',
                  border: 'none',
                  cursor: 'pointer',
                  textDecoration: 'none',
                }}
                onMouseEnter={(e) => e.currentTarget.style.textDecoration = 'underline'}
                onMouseLeave={(e) => e.currentTarget.style.textDecoration = 'none'}
              >
                Import a file
              </button>
            </div>
          ) : (
            <ul style={{ listStyle: 'none', margin: 0, padding: 0 }}>
              {files.map((file) => {
                const isSelected = currentFile?.id === file.id;
                return (
                  <li
                    key={file.id}
                    style={{ marginBottom: '2px' }}
                    className="group"
                  >
                    <div style={{ display: 'flex', alignItems: 'center' }}>
                      <button
                        onClick={() => selectFile(file)}
                        style={{
                          flex: 1,
                          display: 'flex',
                          alignItems: 'center',
                          gap: '8px',
                          padding: '8px 12px',
                          borderRadius: '3px',
                          fontSize: '14px',
                          backgroundColor: isSelected ? 'var(--hc-bg-selected)' : 'transparent',
                          color: isSelected ? 'var(--hc-primary)' : 'var(--hc-text)',
                          border: 'none',
                          cursor: 'pointer',
                          textAlign: 'left',
                          position: 'relative',
                        }}
                        onMouseEnter={(e) => {
                          if (!isSelected) e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                        }}
                        onMouseLeave={(e) => {
                          if (!isSelected) e.currentTarget.style.backgroundColor = 'transparent';
                        }}
                      >
                        {isSelected && (
                          <div
                            style={{
                              position: 'absolute',
                              left: 0,
                              top: '50%',
                              transform: 'translateY(-50%)',
                              width: '3px',
                              height: '16px',
                              borderRadius: '0 2px 2px 0',
                              backgroundColor: 'var(--hc-primary)',
                            }}
                          />
                        )}
                        <InsertDriveFileOutlinedIcon
                          sx={{ fontSize: 16 }}
                          style={{ color: isSelected ? 'var(--hc-primary)' : 'var(--hc-text-subtle)' }}
                        />
                        <span
                          style={{
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {file.filename}
                        </span>
                      </button>
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          openExportFileModal(file.id, file.filename);
                        }}
                        className="icon-btn opacity-0 group-hover:opacity-100 transition-opacity"
                        style={{ width: '28px', height: '28px' }}
                        title="Export file"
                      >
                        <FileDownloadOutlinedIcon sx={{ fontSize: 14 }} />
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      </div>

      {/* Progress Footer */}
      <div
        style={{
          padding: '16px',
          borderTop: '1px solid var(--hc-border)',
          backgroundColor: 'var(--hc-n10)',
        }}
      >
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            marginBottom: '8px',
          }}
        >
          <span
            style={{
              fontSize: '12px',
              fontWeight: 500,
              color: 'var(--hc-text-subtle)',
            }}
          >
            Progress
          </span>
          <span
            style={{
              fontSize: '12px',
              fontWeight: 600,
              color: 'var(--hc-text)',
            }}
          >
            {progressPercent.toFixed(0)}%
          </span>
        </div>
        <div className="progress-bar">
          <div
            className="progress-bar-fill"
            style={{ width: `${progressPercent}%` }}
          />
        </div>
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            marginTop: '8px',
            fontSize: '11px',
            color: 'var(--hc-text-subtlest)',
          }}
        >
          <span>{currentProject.stats.translated_segments} translated</span>
          <span>{currentProject.stats.total_segments} total</span>
        </div>
      </div>
    </aside>
  );
}
