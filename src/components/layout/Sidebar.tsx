/**
 * Sidebar Component
 *
 * Clean Atlassian-style left navigation panel with VS Code-style file tree.
 */

import { useState, useCallback, useMemo } from 'react';
import { Button, ContextMenu } from '@jethac/tools-frontend-stack/ui';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import { fileApi } from '../../lib/api';
import { buildFileTree, isFileInTreeFolder, type TreeNode } from '../../lib/fileTree';
import { createHousecatActions, selectEditorFile } from '../workspace/actions';
import type { ProjectFile } from '../../types';

// Icons
import {
  FileText as DescriptionOutlinedIcon,
  Languages as TranslateOutlinedIcon,
  BookOpen as MenuBookOutlinedIcon,
  History as HistoryOutlinedIcon,
  Settings as SettingsOutlinedIcon,
  MessagesSquare as ChatOutlinedIcon,
  UserRound as PersonOutlineIcon,
  Speech as RecordVoiceOverOutlinedIcon,
  Info as InfoOutlinedIcon,
  Plus as AddIcon,
  File as InsertDriveFileOutlinedIcon,
  Download as FileDownloadOutlinedIcon,
  ChevronDown as KeyboardArrowDownIcon,
  ChevronRight as KeyboardArrowRightIcon,
  Folder as FolderOutlinedIcon,
  FolderOpen as FolderOpenOutlinedIcon,
} from 'lucide-react';

interface FileContextMenuPosition {
  x: number;
  y: number;
  file: ProjectFile;
}

interface FolderContextMenuPosition {
  x: number;
  y: number;
  folderPath: string;
  files: ProjectFile[];
}

type TreeMenuEvent = React.MouseEvent<HTMLElement> | React.KeyboardEvent<HTMLElement>;
function menuPosition(event: TreeMenuEvent) {
  if ('clientX' in event) return { x: event.clientX, y: event.clientY };
  const rect = event.currentTarget.getBoundingClientRect();
  return { x: rect.left, y: rect.bottom };
}
function isMenuKey(event: React.KeyboardEvent) {
  return !event.nativeEvent.isComposing && (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'));
}

interface FileTreeItemProps {
  node: TreeNode;
  depth: number;
  currentFileId: string | undefined;
  expandedFolders: Set<string>;
  onToggleFolder: (path: string) => void;
  onFileSelect: (file: ProjectFile) => void;
  onContextMenu: (e: TreeMenuEvent, file: ProjectFile) => void;
  onFolderContextMenu: (e: TreeMenuEvent, folderPath: string) => void;
  onExport: (fileId: string, filename: string) => void;
}

function FileTreeItem({
  node,
  depth,
  currentFileId,
  expandedFolders,
  onToggleFolder,
  onFileSelect,
  onContextMenu,
  onFolderContextMenu,
  onExport,
}: FileTreeItemProps) {
  const indent = Math.min(depth, 4) * 12;

  if (node.type === 'folder') {
    const isExpanded = expandedFolders.has(node.path);
    return (
      <>
        <li style={{ marginBottom: '1px' }}>
          <button
            type="button" title={node.name}
            onClick={() => onToggleFolder(node.path)}
            onContextMenu={(e) => onFolderContextMenu(e, node.path)}
            onKeyDown={e => { if (isMenuKey(e)) onFolderContextMenu(e, node.path); }}
            style={{
              width: '100%',
              minWidth: 0,
              display: 'flex',
              alignItems: 'center',
              gap: '4px',
              padding: '6px 8px',
              paddingLeft: `${8 + indent}px`,
              borderRadius: '3px',
              fontSize: '13px',
              fontWeight: 500,
              backgroundColor: 'transparent',
              color: 'var(--hc-text)',
              border: 'none',
              cursor: 'pointer',
              textAlign: 'left',
            }}
            onMouseEnter={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = 'transparent';
            }}
          >
            {isExpanded ? (
              <KeyboardArrowDownIcon aria-hidden="true" size={16} style={{ flexShrink: 0, color: 'var(--hc-text-subtle)' }} />
            ) : (
              <KeyboardArrowRightIcon aria-hidden="true" size={16} style={{ flexShrink: 0, color: 'var(--hc-text-subtle)' }} />
            )}
            {isExpanded ? (
              <FolderOpenOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0, color: 'var(--hc-amber-500)' }} />
            ) : (
              <FolderOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0, color: 'var(--hc-amber-500)' }} />
            )}
            <span
              style={{
                minWidth: 0,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {node.name}
            </span>
          </button>
        </li>
        {isExpanded && node.children.map((child) => (
          <FileTreeItem
            key={child.type === 'folder' ? child.path : child.file.id}
            node={child}
            depth={depth + 1}
            currentFileId={currentFileId}
            expandedFolders={expandedFolders}
            onToggleFolder={onToggleFolder}
            onFileSelect={onFileSelect}
            onContextMenu={onContextMenu}
            onFolderContextMenu={onFolderContextMenu}
            onExport={onExport}
          />
        ))}
      </>
    );
  }

  // File node
  const file = node.file;
  const isSelected = currentFileId === file.id;

  return (
    <li style={{ marginBottom: '1px' }} className="group">
      <div style={{ display: 'flex', alignItems: 'center', minWidth: 0, width: '100%' }}>
        <button
          type="button"
          onClick={() => onFileSelect(file)}
          onContextMenu={(e) => onContextMenu(e, file)}
          onKeyDown={e => { if (isMenuKey(e)) onContextMenu(e, file); }}
          title={node.tooltip}
          style={{
            flex: 1,
            minWidth: 0,
            display: 'flex',
            alignItems: 'center',
            gap: '4px',
            padding: '6px 8px',
            paddingLeft: `${8 + indent + 20}px`, // Extra indent to align with folder names
            borderRadius: '3px',
            fontSize: '13px',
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
          <InsertDriveFileOutlinedIcon aria-hidden="true"
            size={16} style={{ flexShrink: 0, color: isSelected ? 'var(--hc-primary)' : 'var(--hc-text-subtle)' }}
          />
          <span
            style={{
              minWidth: 0,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {node.name}
          </span>
        </button>
        <Button type="button" variant="ghost" size="xs" iconOnly
          onClick={(e) => {
            e.stopPropagation();
            onExport(file.id, file.filename);
          }}
          className="opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity"
          style={{ width: '24px', height: '24px', flexShrink: 0, marginRight: '4px' }}
          title="Export file"
          aria-label={`Export ${file.filename}`}
        >
          <FileDownloadOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
        </Button>
      </div>
    </li>
  );
}

export function Sidebar() {
  const { currentProject, files, currentFile, reimportFile, refreshFiles } = useProjectStore();
  const { loadSegments } = useEditorStore();
  const {
    currentView,
    setCurrentView,
    leftPanelOpen,
    openImportFileModal,
    openExportFileModal,
  } = useUIStore();

  const [contextMenu, setContextMenu] = useState<FileContextMenuPosition | null>(null);
  const [folderContextMenu, setFolderContextMenu] = useState<FolderContextMenuPosition | null>(null);
  const [isReimporting, setIsReimporting] = useState(false);
  const [isBatchReimporting, setIsBatchReimporting] = useState(false);
  const [expandedFolders, setExpandedFolders] = useState<Set<string>>(new Set());

  // Build tree structure from flat file list
  const fileTree = useMemo(() => buildFileTree(files), [files]);

  // Auto-expand folders when files change (expand all by default)
  useMemo(() => {
    const allFolders = new Set<string>();
    const collectFolders = (nodes: TreeNode[]) => {
      for (const node of nodes) {
        if (node.type === 'folder') {
          allFolders.add(node.path);
          collectFolders(node.children);
        }
      }
    };
    collectFolders(fileTree);
    setExpandedFolders(allFolders);
  }, [fileTree]);

  const toggleFolder = useCallback((path: string) => {
    setExpandedFolders((prev) => {
      const next = new Set(prev);
      if (next.has(path)) {
        next.delete(path);
      } else {
        next.add(path);
      }
      return next;
    });
  }, []);

  const handleContextMenu = useCallback((e: TreeMenuEvent, file: ProjectFile) => {
    e.preventDefault();
    e.stopPropagation();
    setFolderContextMenu(null);
    setContextMenu({ ...menuPosition(e), file });
  }, []);

  const closeContextMenu = useCallback(() => {
    setContextMenu(null);
  }, []);

  // Collect all files under a folder path
  const getFilesInFolder = useCallback((folderPath: string): ProjectFile[] => {
    return files.filter((file) => isFileInTreeFolder(file, folderPath));
  }, [files]);

  const handleFolderContextMenu = useCallback((e: TreeMenuEvent, folderPath: string) => {
    e.preventDefault();
    e.stopPropagation();
    setContextMenu(null);
    const folderFiles = getFilesInFolder(folderPath);
    setFolderContextMenu({ ...menuPosition(e), folderPath, files: folderFiles });
  }, [getFilesInFolder]);

  const closeFolderContextMenu = useCallback(() => {
    setFolderContextMenu(null);
  }, []);

  // Handle file selection - acts as a narrowing filter for the editor
  const handleFileSelect = useCallback(async (file: ProjectFile) => {
    const origin = useProjectStore.getState();
    if (origin.isTransitioning || origin.currentProject?.id !== file.project_id) return;
    if (await selectEditorFile(file.id) && useProjectStore.getState().currentProject?.id === origin.currentProject?.id) setCurrentView('editor');
  }, [setCurrentView]);

  const handleReimport = useCallback(async () => {
    if (!contextMenu) return;

    const projectId = currentProject?.id;
    const isCurrentProject = () => useProjectStore.getState().currentProject?.id === projectId &&
      !useProjectStore.getState().isTransitioning;
    if (!isCurrentProject()) return;
    const fileId = contextMenu.file.id;
    const wasCurrentFile = currentFile?.id === fileId;

    setIsReimporting(true);
    closeContextMenu();

    try {
      const result = await reimportFile(fileId);
      console.log(`Reimported ${result.filename}: ${result.segment_count} segments`);

      // Reload segments if this was the current file
      if (isCurrentProject() && wasCurrentFile && useProjectStore.getState().currentFile?.id === fileId) {
        await loadSegments(fileId);
      }
    } catch (error) {
      if (!isCurrentProject()) return;
      console.error('Failed to reimport file:', error);
      alert(`Failed to reimport: ${error}`);
    } finally {
      setIsReimporting(false);
    }
  }, [contextMenu, currentProject?.id, currentFile, reimportFile, loadSegments, closeContextMenu]);

  const handleBatchReimport = useCallback(async () => {
    if (!folderContextMenu || folderContextMenu.files.length === 0) return;

    const projectId = currentProject?.id;
    const isCurrentProject = () => useProjectStore.getState().currentProject?.id === projectId &&
      !useProjectStore.getState().isTransitioning;
    if (!isCurrentProject()) return;
    const fileIds = folderContextMenu.files.map(f => f.id);
    const wasCurrentFileInFolder = currentFile && fileIds.includes(currentFile.id);

    setIsBatchReimporting(true);
    closeFolderContextMenu();

    try {
      const result = await fileApi.batchReimport(fileIds);
      if (!isCurrentProject()) return;

      // Show result summary
      const successCount = result.successful.length;
      const failCount = result.failed.length;

      if (failCount > 0) {
        const failedNames = result.failed.map(f => f.filename).join(', ');
        alert(`Reimported ${successCount} files. Failed: ${failCount}\n\nFailed files: ${failedNames}`);
      } else {
        console.log(`Batch reimported ${successCount} files successfully`);
      }

      // Refresh files list in the store
      await refreshFiles();

      // Reload segments if current file was affected
      if (isCurrentProject() && wasCurrentFileInFolder && currentFile &&
          useProjectStore.getState().currentFile?.id === currentFile.id) {
        await loadSegments(currentFile.id);
      }
    } catch (error) {
      if (!isCurrentProject()) return;
      console.error('Failed to batch reimport files:', error);
      alert(`Failed to batch reimport: ${error}`);
    } finally {
      setIsBatchReimporting(false);
    }
  }, [folderContextMenu, currentProject?.id, currentFile, refreshFiles, loadSegments, closeFolderContextMenu]);

  if (!currentProject || !leftPanelOpen) return null;

  const navItems = [
    { id: 'context', label: 'Project Context', Icon: InfoOutlinedIcon },
    { id: 'editor', label: 'Editor', Icon: DescriptionOutlinedIcon },
    { id: 'tm', label: 'Translation Memory', Icon: TranslateOutlinedIcon },
    { id: 'glossary', label: 'Glossary', Icon: MenuBookOutlinedIcon },
    { id: 'characters', label: 'Characters', Icon: PersonOutlineIcon },
    { id: 'voice', label: 'Voice', Icon: RecordVoiceOverOutlinedIcon },
    { id: 'prompts', label: 'Prompts', Icon: ChatOutlinedIcon },
    { id: 'git', label: 'Version Control', Icon: HistoryOutlinedIcon },
    { id: 'project-settings', label: 'Project settings', Icon: SettingsOutlinedIcon },
  ] as const;

  const progressPercent = currentProject.stats.total_segments > 0
    ? (currentProject.stats.translated_segments / currentProject.stats.total_segments) * 100
    : 0;

  return (
    <aside
      style={{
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
          padding: '10px',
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
        </div>
      </div>

      {/* Main Navigation */}
      <nav aria-label="Project views" style={{ padding: '4px 0', flexShrink: 0 }}>
        {navItems.map((item) => {
          const isActive = currentView === item.id;
          return (
            <button
              key={item.id} title={item.label} aria-current={isActive ? 'page' : undefined}
              onClick={() => { void createHousecatActions().find(action => action.id === item.id)?.onInvoke(); }}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
                padding: '6px 10px',
                fontSize: '13px',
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
              <item.Icon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{item.label}</span>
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
          <h2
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
              margin: 0,
            }}
          >
            <KeyboardArrowDownIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
            <span>Files</span>
          </h2>
          <Button type="button" variant="ghost" size="xs" iconOnly
            onClick={openImportFileModal}
            style={{ width: '24px', height: '24px' }}
            title="Import file"
            aria-label="Import file"
          >
            <AddIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
          </Button>
        </div>

        {/* File List */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            overflowX: 'hidden',
            minWidth: 0,
            padding: '0 8px 8px',
          }}
        >
          {files.length === 0 ? (
            <div style={{ textAlign: 'center', padding: '32px 0' }}>
              <InsertDriveFileOutlinedIcon aria-hidden="true"
                size={40} style={{ flexShrink: 0, color: 'var(--hc-n50)', marginBottom: '8px' }}
              />
              <p
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text-subtle)',
                }}
              >
                No files imported
              </p>
              <Button type="button" variant="ghost" size="sm"
                onClick={openImportFileModal}
                style={{ marginTop: '8px' }}
              >
                Import a file
              </Button>
            </div>
          ) : (
            <ul style={{ listStyle: 'none', margin: 0, padding: 0 }}>
              {fileTree.map((node) => (
                <FileTreeItem
                  key={node.type === 'folder' ? node.path : node.file.id}
                  node={node}
                  depth={0}
                  currentFileId={currentFile?.id}
                  expandedFolders={expandedFolders}
                  onToggleFolder={toggleFolder}
                  onFileSelect={handleFileSelect}
                  onContextMenu={handleContextMenu}
                  onFolderContextMenu={handleFolderContextMenu}
                  onExport={openExportFileModal}
                />
              ))}
            </ul>
          )}
        </div>
      </div>

      {/* Progress Footer */}
      <div
        style={{
          padding: '10px',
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

      <ContextMenu position={contextMenu} onClose={closeContextMenu} label="File actions"
        items={[{ id: 'reimport', actionId: 'reimport' }, { id: 'export', actionId: 'export' }]}
        actions={[
          { id: 'reimport', label: isReimporting ? 'Reimporting...' : 'Reimport', disabled: isReimporting, onInvoke: handleReimport },
          { id: 'export', label: 'Export', onInvoke: () => {
            if (contextMenu) openExportFileModal(contextMenu.file.id, contextMenu.file.filename);
            closeContextMenu();
          } },
        ]} />
      <ContextMenu position={folderContextMenu} onClose={closeFolderContextMenu} label="Folder actions"
        items={[{ id: 'reimport-all', actionId: 'reimport-all' }]}
        actions={[{ id: 'reimport-all', label: isBatchReimporting ? 'Reimporting...' : `Reimport All (${folderContextMenu?.files.length ?? 0})`,
          disabled: isBatchReimporting || !folderContextMenu?.files.length, onInvoke: handleBatchReimport }]} />
    </aside>
  );
}
