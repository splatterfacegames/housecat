/**
 * Sidebar Component
 *
 * Clean Atlassian-style left navigation panel.
 */

import { useState, useCallback, useEffect } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import { fileApi } from '../../lib/api';
import type { ProjectFile } from '../../types';
import { Plus as AddIcon, FileText as DescriptionOutlinedIcon, Download as FileDownloadOutlinedIcon, History as HistoryOutlinedIcon, File as InsertDriveFileOutlinedIcon, ChevronDown as KeyboardArrowDownIcon, BookOpen as MenuBookOutlinedIcon, RefreshCw as RefreshOutlinedIcon, Settings as SettingsOutlinedIcon, Drama as TheaterComedyOutlinedIcon, Languages as TranslateOutlinedIcon } from 'lucide-react';

// MUI Icons

interface FileContextMenuPosition {
  x: number;
  y: number;
  file: ProjectFile;
}

export function Sidebar() {
  const { currentProject, files, currentFile, selectFile, reimportFile, isImportOperationOwned } = useProjectStore();
  const { loadSegments } = useEditorStore();
  const {
    currentView,
    setCurrentView,
    leftPanelOpen,
    openImportFileModal,
    openExportFileModal,
  } = useUIStore();

  const [contextMenu, setContextMenu] = useState<FileContextMenuPosition | null>(null);
  const [isReimporting, setIsReimporting] = useState(false);

  useEffect(() => {
    if (contextMenu && (!currentProject || contextMenu.file.project_id !== currentProject.id ||
      !files.some(file => file.id === contextMenu.file.id && file.project_id === currentProject.id))) {
      setContextMenu(null);
    }
  }, [contextMenu, currentProject, files]);

  const handleContextMenu = useCallback((e: React.MouseEvent, file: ProjectFile) => {
    e.preventDefault();
    setContextMenu({ x: e.clientX, y: e.clientY, file });
  }, []);

  const closeContextMenu = useCallback(() => {
    setContextMenu(null);
  }, []);

  // Handle file selection - acts as a narrowing filter for the editor
  const handleFileSelect = useCallback(async (file: ProjectFile) => {
    // No-op if already viewing this file
    if (currentFile?.id === file.id) {
      // Just ensure we're in editor view
      if (currentView !== 'editor') {
        setCurrentView('editor');
      }
      return;
    }

    // Select the file, switch to editor, and load its segments
    selectFile(file);
    setCurrentView('editor');
    await loadSegments(file.id);
  }, [currentFile?.id, currentView, selectFile, setCurrentView, loadSegments]);

  const handleReimport = useCallback(async () => {
    if (!contextMenu) return;

    const fileId = contextMenu.file.id;
    const wasCurrentFile = currentFile?.id === fileId;
    const projectId = currentProject?.id;

    setIsReimporting(true);
    closeContextMenu();

    try {
      const result = await reimportFile(fileId, { projectId: projectId ?? '', fileId });
      if (!result.owned || !isImportOperationOwned(result.operationToken, projectId ?? '')) return;
      console.log('[FileReimport] completed');

      // The updated file no longer contains some segments that had work on
      // them. They are set aside, not deleted: say so, and offer them back.
      // (A proper screen for this does not exist yet.)
      const setAside = result.set_aside ?? 0;
      if (setAside > 0) {
        const wanted = window.confirm(
          `${setAside} segment${setAside === 1 ? '' : 's'} with work on ${setAside === 1 ? 'it is' : 'them are'} ` +
          `no longer in ${result.filename}. ${setAside === 1 ? 'It was' : 'They were'} set aside, not deleted.

` +
          `OK: put ${setAside === 1 ? 'it' : 'them'} back at the end of the file.
` +
          `Cancel: leave ${setAside === 1 ? 'it' : 'them'} set aside. You can restore later with ` +
          `"housecat-headless file restore-removed ${fileId}".`
        );
        if (wanted) {
          try {
            await fileApi.restoreRemoved(fileId);
          } catch {
            alert('The set-aside segments could not be restored. They are still set aside.');
          }
        }
      }

      // Reload segments if this was the current file
      const latest = useProjectStore.getState();
      if (wasCurrentFile && latest.currentProject?.id === projectId && latest.currentFile?.id === fileId) {
        await loadSegments(fileId);
      }
    } catch {
      const latest = useProjectStore.getState();
      if (latest.currentProject?.id !== projectId || (wasCurrentFile && latest.currentFile?.id !== fileId)) return;
      console.error('[FileReimport] failed');
      alert('Failed to reimport file');
    } finally {
      setIsReimporting(false);
    }
  }, [contextMenu, currentFile, currentProject?.id, reimportFile, isImportOperationOwned, loadSegments, closeContextMenu]);

  if (!currentProject || !leftPanelOpen) return null;

  const navItems = [
    { id: 'editor', label: 'Editor', Icon: DescriptionOutlinedIcon },
    { id: 'tm', label: 'Translation Memory', Icon: TranslateOutlinedIcon },
    { id: 'glossary', label: 'Glossary', Icon: MenuBookOutlinedIcon },
    { id: 'characters', label: 'Characters', Icon: TheaterComedyOutlinedIcon },
    { id: 'git', label: 'Version Control', Icon: HistoryOutlinedIcon },
    { id: 'project-settings', label: 'Project settings', Icon: SettingsOutlinedIcon },
  ] as const;

  const progressPercent = currentProject.stats.total_segments > 0
    ? (currentProject.stats.translated_segments / currentProject.stats.total_segments) * 100
    : 0;

  return (
    <aside
      style={{
        // The dock owns width; a second fixed width creates a nested scrollbar.
        width: '100%',
        minWidth: 0,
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
              title={currentProject.name}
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
        </div>
      </div>

      {/* Main Navigation */}
      <nav style={{ padding: '8px 0' }}>
        {navItems.map((item) => {
          const isActive = currentView === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setCurrentView(item.id)}
              aria-label={item.label}
              aria-current={isActive ? 'page' : undefined}
              title={item.label}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
                minHeight: '40px',
                padding: '6px 12px',
                fontSize: '13px',
                lineHeight: 1.35,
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
              <item.Icon size={18} aria-hidden="true" style={{ flexShrink: 0 }} />
              <span
                style={{
                  flex: 1,
                  minWidth: 0,
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {item.label}
              </span>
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
            <KeyboardArrowDownIcon size={16} />
            <span>Files</span>
          </button>
          <button
            onClick={openImportFileModal}
            className="icon-btn"
            style={{ width: '24px', height: '24px' }}
            title="Import file"
          >
            <AddIcon size={16} />
          </button>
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
                size={40}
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
                        onClick={() => handleFileSelect(file)}
                        onContextMenu={(e) => handleContextMenu(e, file)}
                        title={file.filename}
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
                          size={16}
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
                        <FileDownloadOutlinedIcon size={14} />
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

      {/* File Context Menu */}
      {contextMenu && (
        <>
          {/* Backdrop */}
          <div
            onClick={closeContextMenu}
            style={{
              position: 'fixed',
              inset: 0,
              zIndex: 100,
            }}
          />
          {/* Menu */}
          <div
            style={{
              position: 'fixed',
              left: contextMenu.x,
              top: contextMenu.y,
              minWidth: '160px',
              backgroundColor: 'var(--hc-bg-card)',
              border: '1px solid var(--hc-border)',
              borderRadius: '6px',
              boxShadow: '0 4px 12px rgba(0, 0, 0, 0.15)',
              zIndex: 101,
              overflow: 'hidden',
              padding: '4px 0',
            }}
          >
            <button
              onClick={handleReimport}
              disabled={isReimporting}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
                padding: '8px 12px',
                fontSize: '14px',
                color: 'var(--hc-text)',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: isReimporting ? 'wait' : 'pointer',
                textAlign: 'left',
                opacity: isReimporting ? 0.5 : 1,
              }}
              onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
              onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
            >
              <RefreshOutlinedIcon size={16} />
              {isReimporting ? 'Reimporting...' : 'Reimport'}
            </button>
            <button
              onClick={() => {
                openExportFileModal(contextMenu.file.id, contextMenu.file.filename);
                closeContextMenu();
              }}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
                padding: '8px 12px',
                fontSize: '14px',
                color: 'var(--hc-text)',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                textAlign: 'left',
              }}
              onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
              onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
            >
              <FileDownloadOutlinedIcon size={16} />
              Export
            </button>
          </div>
        </>
      )}
    </aside>
  );
}
