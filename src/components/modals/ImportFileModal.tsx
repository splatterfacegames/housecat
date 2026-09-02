/**
 * Import File Modal
 *
 * Atlassian/JIRA-style dialog for importing translation files.
 * Supports Android XML (strings.xml), XLIFF, DOCX, JSON, and more.
 */

import { useRef, useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import CloseIcon from '@mui/icons-material/Close';
import FileUploadOutlinedIcon from '@mui/icons-material/FileUploadOutlined';
import FolderOpenOutlinedIcon from '@mui/icons-material/FolderOpenOutlined';
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import PhoneAndroidOutlinedIcon from '@mui/icons-material/PhoneAndroidOutlined';
import CodeOutlinedIcon from '@mui/icons-material/CodeOutlined';
import SubtitlesOutlinedIcon from '@mui/icons-material/SubtitlesOutlined';
import TableChartOutlinedIcon from '@mui/icons-material/TableChartOutlined';
import SportsEsportsOutlinedIcon from '@mui/icons-material/SportsEsportsOutlined';
import TextSnippetOutlinedIcon from '@mui/icons-material/TextSnippetOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import { openDialog } from '../../lib/tauri';
import { errorMessage } from '../../lib/errors';

interface FileFormat {
  id: string;
  name: string;
  description: string;
  extensions: string[];
  Icon: React.ComponentType<{ sx?: object; style?: React.CSSProperties }>;
  color: string;
}

const SUPPORTED_FORMATS: FileFormat[] = [
  {
    id: 'android',
    name: 'Android XML',
    description: 'strings.xml, arrays.xml, plurals.xml',
    extensions: ['xml'],
    Icon: PhoneAndroidOutlinedIcon,
    color: 'var(--hc-success)',
  },
  {
    id: 'xliff',
    name: 'XLIFF',
    description: 'Industry standard bilingual format',
    extensions: ['xliff', 'xlf', 'sdlxliff'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-primary)',
  },
  {
    id: 'docx',
    name: 'Word Document',
    description: 'Microsoft Word files',
    extensions: ['docx'],
    Icon: DescriptionOutlinedIcon,
    color: 'var(--hc-secondary)',
  },
  {
    id: 'json',
    name: 'JSON (i18n)',
    description: 'Localization JSON files',
    extensions: ['json'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-warning)',
  },
  {
    id: 'srt',
    name: 'Subtitles',
    description: 'SRT and WebVTT subtitle files',
    extensions: ['srt', 'vtt'],
    Icon: SubtitlesOutlinedIcon,
    color: 'var(--hc-purple-500)',
  },
  {
    id: 'xlsx',
    name: 'Spreadsheet',
    description: 'Bilingual XLSX with source/target columns',
    extensions: ['xlsx'],
    Icon: TableChartOutlinedIcon,
    color: 'var(--hc-success)',
  },
  {
    id: 'lua',
    name: 'Lua string table',
    description: 'Game text tables (LÖVE, LocJAM kits)',
    extensions: ['lua'],
    Icon: SportsEsportsOutlinedIcon,
    color: 'var(--hc-warning)',
  },
  {
    id: 'keyvalue',
    name: 'Key/value resources',
    description: 'YAML, gettext PO, .properties, RESX',
    extensions: ['yaml', 'yml', 'po', 'pot', 'properties', 'resx'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-primary)',
  },
  {
    id: 'markdown',
    name: 'Markdown',
    description: 'Documentation and content files',
    extensions: ['md', 'markdown'],
    Icon: TextSnippetOutlinedIcon,
    color: 'var(--hc-secondary)',
  },
];

const ALL_EXTENSIONS = SUPPORTED_FORMATS.flatMap(f => f.extensions);

export function ImportFileModal() {
  const { currentProject, importFile, selectFile, refreshStats, isImportOperationOwned, getProjectSessionToken, isLoading, error } =
    useProjectStore();
  const { loadSegments } = useEditorStore();
  const { closeImportFileModal, addNotification } = useUIStore();

  const [selectedFile, setSelectedFile] = useState<string>('');
  const [detectedFormat, setDetectedFormat] = useState<FileFormat | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const operationRef = useRef(0);

  const handleClose = () => {
    operationRef.current += 1;
    closeImportFileModal();
  };

  const detectFormat = (filename: string): FileFormat | null => {
    const ext = filename.split('.').pop()?.toLowerCase() || '';
    const name = filename.toLowerCase();

    // Special detection for Android XML
    if (ext === 'xml' && (name.includes('strings') || name.includes('arrays') || name.includes('plurals'))) {
      return SUPPORTED_FORMATS.find(f => f.id === 'android') || null;
    }

    return SUPPORTED_FORMATS.find(f => f.extensions.includes(ext)) || null;
  };

  const handleSelectFile = async () => {
    const operation = ++operationRef.current;
    try {
      const selected = await openDialog({
        multiple: false,
        title: 'Select file to import',
        filters: [
          { name: 'All Supported Files', extensions: ALL_EXTENSIONS },
          ...SUPPORTED_FORMATS.map(f => ({ name: f.name, extensions: f.extensions })),
          { name: 'All Files', extensions: ['*'] },
        ],
      });
      if (selected && operation === operationRef.current) {
        setSelectedFile(selected as string);
        const filename = (selected as string).split(/[/\\]/).pop() || '';
        setDetectedFormat(detectFormat(filename));
      }
    } catch (error) {
      console.error('Failed to open file dialog:', error);
    }
  };

  const handleImport = async () => {
    if (!selectedFile || !currentProject) return;
    const operation = ++operationRef.current;
    const projectId = currentProject.id;
    const sessionToken = getProjectSessionToken();
    const ownsOperation = () => operation === operationRef.current &&
      useProjectStore.getState().currentProject?.id === projectId &&
      useProjectStore.getState().getProjectSessionToken() === sessionToken;

    try {
      const result = await importFile(selectedFile, { projectId, sessionToken });
      if (!ownsOperation()) return;
      // A durable import may outlive its authoritative refresh.  Keep the
      // successful outcome visible to the user, but do not run the selection
      // continuation until the file-list owner is proven.
      if (result.owned === false) {
        if (result.reconciliationPending) {
          addNotification({ type: 'info', title: 'File imported', message: 'The file was imported; refresh the project files to select it.' });
          handleClose();
        }
        return;
      }
      if (result.operationToken && isImportOperationOwned && !isImportOperationOwned(result.operationToken, projectId)) return;
      const imported = useProjectStore
        .getState()
        .files.find((f) => f.id === result.file_id && f.project_id === projectId);
      if (!imported) return;
      selectFile(imported, result.operationToken);
      await loadSegments(imported.id);
      if (!ownsOperation() || (result.operationToken && isImportOperationOwned && !isImportOperationOwned(result.operationToken, projectId, imported.id))) return;
      await refreshStats();
      if (!ownsOperation() || (result.operationToken && isImportOperationOwned && !isImportOperationOwned(result.operationToken, projectId, imported.id))) return;
      addNotification({
        type: 'success',
        title: 'File imported successfully',
        message: `Imported ${result.segment_count} segments from ${result.filename}`,
      });
      handleClose();
    } catch (err) {
      if (!ownsOperation()) return;
      addNotification({
        type: 'error',
        title: 'Import failed',
        message: `${filename || selectedFile}: ${errorMessage(err, 'Unknown error occurred')}`,
      });
    }
  };

  const handleDragOver = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(true);
  };

  const handleDragLeave = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(false);
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(false);
    // Note: In Tauri, drag-drop file handling needs special setup
    // This is a placeholder for the visual feedback
  };

  if (!currentProject) {
    return null;
  }

  const filename = selectedFile.split(/[/\\]/).pop() || '';

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={handleClose}
        style={{
          position: 'fixed',
          inset: 0,
          backgroundColor: 'rgba(9, 30, 66, 0.54)',
          zIndex: 100,
        }}
      />

      {/* Modal */}
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="import-file-modal-title"
        style={{
          position: 'fixed',
          top: '50%',
          left: '50%',
          transform: 'translate(-50%, -50%)',
          width: '100%',
          maxWidth: '520px',
          maxHeight: 'calc(100vh - 48px)',
          display: 'flex',
          flexDirection: 'column',
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '3px',
          boxShadow: '0 8px 16px -4px rgba(9, 30, 66, 0.25), 0 0 0 1px rgba(9, 30, 66, 0.08)',
          zIndex: 101,
        }}
      >
        {/* Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '20px 24px 16px',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
            <div
              style={{
                padding: '8px',
                backgroundColor: 'var(--hc-primary-subtle)',
                borderRadius: '3px',
              }}
            >
              <FileUploadOutlinedIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-primary)' }} />
            </div>
            <div>
              <h2
                id="import-file-modal-title"
                style={{
                  fontSize: '20px',
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                  margin: 0,
                }}
              >
                Import file
              </h2>
              <p
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text-subtle)',
                  margin: 0,
                }}
              >
                Add a file to translate
              </p>
            </div>
          </div>
          <button
            onClick={handleClose}
            className="icon-btn"
            style={{ width: '32px', height: '32px' }}
          >
            <CloseIcon sx={{ fontSize: 20 }} />
          </button>
        </div>

        {/* Content */}
        <div style={{ padding: '24px', overflowY: 'auto', flex: 1, minHeight: 0 }}>
          {/* Error message */}
          {error && (
            <div
              style={{
                padding: '12px',
                backgroundColor: 'var(--hc-error-subtle)',
                border: '1px solid var(--hc-error)',
                borderRadius: '3px',
                fontSize: '14px',
                color: 'var(--hc-error)',
                marginBottom: '24px',
              }}
            >
              {error}
            </div>
          )}

          {/* File drop zone */}
          <div
            onClick={handleSelectFile}
            onDragOver={handleDragOver}
            onDragLeave={handleDragLeave}
            onDrop={handleDrop}
            style={{
              position: 'relative',
              padding: '32px',
              border: `2px dashed ${isDragging ? 'var(--hc-primary)' : selectedFile ? 'var(--hc-success)' : 'var(--hc-n40)'}`,
              borderRadius: '3px',
              cursor: 'pointer',
              transition: 'all 0.2s',
              backgroundColor: isDragging
                ? 'var(--hc-primary-subtle)'
                : selectedFile
                  ? 'var(--hc-success-subtle)'
                  : 'transparent',
              marginBottom: '24px',
            }}
          >
            {selectedFile ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: '16px' }}>
                <div
                  style={{
                    padding: '12px',
                    borderRadius: '3px',
                    backgroundColor: detectedFormat?.color || 'var(--hc-n400)',
                  }}
                >
                  {detectedFormat?.Icon ? (
                    <detectedFormat.Icon sx={{ fontSize: 24 }} style={{ color: 'white' }} />
                  ) : (
                    <DescriptionOutlinedIcon sx={{ fontSize: 24 }} style={{ color: 'white' }} />
                  )}
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <p
                    style={{
                      fontSize: '14px',
                      fontWeight: 500,
                      color: 'var(--hc-text)',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                      margin: 0,
                    }}
                  >
                    {filename}
                  </p>
                  <p
                    style={{
                      fontSize: '14px',
                      color: 'var(--hc-text-subtle)',
                      margin: 0,
                    }}
                  >
                    {detectedFormat?.name || 'Unknown format'} - Click to change
                  </p>
                </div>
                <CheckCircleOutlineIcon
                  sx={{ fontSize: 24 }}
                  style={{ color: 'var(--hc-success)', flexShrink: 0 }}
                />
              </div>
            ) : (
              <div style={{ textAlign: 'center' }}>
                <FolderOpenOutlinedIcon
                  sx={{ fontSize: 48 }}
                  style={{ color: 'var(--hc-n200)', marginBottom: '12px' }}
                />
                <p
                  style={{
                    fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text)',
                    margin: 0,
                  }}
                >
                  Click to select a file
                </p>
                <p
                  style={{
                    fontSize: '12px',
                    color: 'var(--hc-text-subtle)',
                    marginTop: '4px',
                  }}
                >
                  or drag and drop here
                </p>
              </div>
            )}
          </div>

          {/* Supported formats grid */}
          <div>
            <h3
              style={{
                fontSize: '11px',
                fontWeight: 600,
                color: 'var(--hc-text-subtle)',
                textTransform: 'uppercase',
                letterSpacing: '0.04em',
                marginBottom: '12px',
              }}
            >
              Supported formats
            </h3>
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: '1fr 1fr',
                gap: '8px',
              }}
            >
              {SUPPORTED_FORMATS.map((format) => (
                <div
                  key={format.id}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: '12px',
                    padding: '12px',
                    borderRadius: '3px',
                    border: detectedFormat?.id === format.id
                      ? '2px solid var(--hc-primary)'
                      : '1px solid var(--hc-n40)',
                    backgroundColor: detectedFormat?.id === format.id
                      ? 'var(--hc-primary-subtle)'
                      : 'transparent',
                  }}
                >
                  <div
                    style={{
                      padding: '6px',
                      borderRadius: '3px',
                      backgroundColor: format.color,
                    }}
                  >
                    <format.Icon sx={{ fontSize: 16 }} style={{ color: 'white' }} />
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <p
                      style={{
                        fontSize: '14px',
                        fontWeight: 500,
                        color: 'var(--hc-text)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        margin: 0,
                      }}
                    >
                      {format.name}
                    </p>
                    <p
                      style={{
                        fontSize: '12px',
                        color: 'var(--hc-text-subtle)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        margin: 0,
                      }}
                    >
                      {format.description}
                    </p>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>

        {/* Footer */}
        <div
          style={{
            display: 'flex',
            justifyContent: 'flex-end',
            gap: '8px',
            padding: '16px 24px',
            borderTop: '1px solid var(--hc-border)',
            backgroundColor: 'var(--hc-n10)',
          }}
        >
          <button onClick={handleClose} className="btn btn-secondary">
            Cancel
          </button>
          <button
            onClick={handleImport}
            disabled={!selectedFile || isLoading}
            className="btn btn-primary"
            style={{ opacity: !selectedFile || isLoading ? 0.5 : 1 }}
          >
            {isLoading ? (
              <span style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                <svg
                  style={{
                    animation: 'spin 1s linear infinite',
                    width: '16px',
                    height: '16px',
                  }}
                  viewBox="0 0 24 24"
                >
                  <circle
                    style={{ opacity: 0.25 }}
                    cx="12"
                    cy="12"
                    r="10"
                    stroke="currentColor"
                    strokeWidth="4"
                    fill="none"
                  />
                  <path
                    style={{ opacity: 0.75 }}
                    fill="currentColor"
                    d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                  />
                </svg>
                Importing...
              </span>
            ) : (
              'Import file'
            )}
          </button>
        </div>
      </div>
    </>
  );
}
