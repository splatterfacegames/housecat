/**
 * Export File Modal
 *
 * Atlassian/Jira-style dialog for exporting translated files.
 * Supports Android XML, XLIFF, JSON, and more.
 */

import { useState, useEffect } from 'react';
import { useUIStore } from '../../stores/uiStore';
import CloseIcon from '@mui/icons-material/Close';
import FileDownloadOutlinedIcon from '@mui/icons-material/FileDownloadOutlined';
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import PhoneAndroidOutlinedIcon from '@mui/icons-material/PhoneAndroidOutlined';
import CodeOutlinedIcon from '@mui/icons-material/CodeOutlined';
import SubtitlesOutlinedIcon from '@mui/icons-material/SubtitlesOutlined';
import SportsEsportsOutlinedIcon from '@mui/icons-material/SportsEsportsOutlined';
import TableChartOutlinedIcon from '@mui/icons-material/TableChartOutlined';
import TextSnippetOutlinedIcon from '@mui/icons-material/TextSnippetOutlined';
import FolderOutlinedIcon from '@mui/icons-material/FolderOutlined';
import CheckCircleIcon from '@mui/icons-material/CheckCircle';
import { saveDialog } from '../../lib/tauri';
import { fileApi } from '../../lib/api';
import { errorMessage } from '../../lib/errors';

interface ExportFormat {
  id: string;
  name: string;
  description: string;
  extension: string;
  /** Source extensions this format is the natural round-trip target for */
  sourceExtensions: string[];
  Icon: React.ComponentType<{ sx?: object; style?: React.CSSProperties }>;
  color: string;
}

const EXPORT_FORMATS: ExportFormat[] = [
  {
    id: 'xliff',
    name: 'XLIFF',
    description: 'Industry standard bilingual format',
    extension: 'xliff',
    sourceExtensions: ['xliff', 'xlf'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-primary)',
  },
  {
    id: 'sdlxliff',
    name: 'SDLXLIFF',
    description: 'Trados SDLXLIFF with segment status metadata',
    extension: 'sdlxliff',
    sourceExtensions: ['sdlxliff'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-primary)',
  },
  {
    id: 'android_xml',
    name: 'Android XML',
    description: 'Export as strings.xml for Android',
    extension: 'xml',
    sourceExtensions: ['xml'],
    Icon: PhoneAndroidOutlinedIcon,
    color: 'var(--hc-success)',
  },
  {
    id: 'json',
    name: 'JSON',
    description: 'Localization JSON file',
    extension: 'json',
    sourceExtensions: ['json'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-warning)',
  },
  {
    id: 'yaml',
    name: 'YAML',
    description: 'Rails/i18n YAML file',
    extension: 'yaml',
    sourceExtensions: ['yaml', 'yml'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-warning)',
  },
  {
    id: 'po',
    name: 'gettext PO',
    description: 'GNU gettext catalogue',
    extension: 'po',
    sourceExtensions: ['po', 'pot'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-primary)',
  },
  {
    id: 'properties',
    name: 'Java properties',
    description: 'Escaped .properties resource bundle',
    extension: 'properties',
    sourceExtensions: ['properties'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-primary)',
  },
  {
    id: 'resx',
    name: 'RESX',
    description: '.NET resource file',
    extension: 'resx',
    sourceExtensions: ['resx', 'resw'],
    Icon: CodeOutlinedIcon,
    color: 'var(--hc-primary)',
  },
  {
    id: 'lua',
    name: 'Lua string table',
    description: 'Game text table, original file preserved',
    extension: 'lua',
    sourceExtensions: ['lua'],
    Icon: SportsEsportsOutlinedIcon,
    color: 'var(--hc-warning)',
  },
  {
    id: 'srt',
    name: 'Subtitles',
    description: 'SRT subtitle file',
    extension: 'srt',
    sourceExtensions: ['srt'],
    Icon: SubtitlesOutlinedIcon,
    color: 'var(--hc-purple-500)',
  },
  {
    id: 'vtt',
    name: 'WebVTT',
    description: 'WebVTT subtitle file',
    extension: 'vtt',
    sourceExtensions: ['vtt'],
    Icon: SubtitlesOutlinedIcon,
    color: 'var(--hc-purple-500)',
  },
  {
    id: 'markdown',
    name: 'Markdown',
    description: 'Documentation and content files',
    extension: 'md',
    sourceExtensions: ['md', 'markdown'],
    Icon: TextSnippetOutlinedIcon,
    color: 'var(--hc-secondary)',
  },
  {
    id: 'xlsx',
    name: 'Spreadsheet',
    description: 'Bilingual XLSX for review or handoff',
    extension: 'xlsx',
    sourceExtensions: ['xlsx'],
    Icon: TableChartOutlinedIcon,
    color: 'var(--hc-success)',
  },
];
interface ExportFileModalProps {
  fileId: string;
  filename: string;
  onClose: () => void;
}

// XLIFF is the safe default for a file whose extension we don't recognize
const DEFAULT_FORMAT: ExportFormat = EXPORT_FORMATS[0]!;

export function ExportFileModal({ fileId, filename, onClose }: ExportFileModalProps) {
  const { addNotification } = useUIStore();
  const [selectedFormat, setSelectedFormat] = useState<ExportFormat>(DEFAULT_FORMAT);
  const [isExporting, setIsExporting] = useState(false);
  const [outputPath, setOutputPath] = useState<string>('');
  const [exportError, setExportError] = useState<string | null>(null);

  // Round-trip by default: preselect the format matching the imported file
  useEffect(() => {
    const ext = filename.split('.').pop()?.toLowerCase() || '';
    const match =
      EXPORT_FORMATS.find(f => f.sourceExtensions.includes(ext)) ??
      (filename.toLowerCase().includes('strings')
        ? EXPORT_FORMATS.find(f => f.id === 'android_xml')
        : undefined);
    setSelectedFormat(match ?? DEFAULT_FORMAT);
  }, [filename]);

  const handleSelectPath = async (): Promise<string | null> => {
    try {
      const baseName = filename.replace(/\.[^/.]+$/, '');
      const selected = await saveDialog({
        title: 'Export translated file',
        defaultPath: `${baseName}_translated.${selectedFormat.extension}`,
        filters: [
          {
            name: selectedFormat.name,
            extensions: [selectedFormat.extension],
          },
          { name: 'All Files', extensions: ['*'] },
        ],
      });
      if (selected) {
        setOutputPath(selected);
        return selected;
      }
      return null;
    } catch (error) {
      console.error('Failed to open save dialog:', error);
      setExportError(errorMessage(error, 'Failed to open the save dialog'));
      return null;
    }
  };

  const handleExport = async () => {
    if (isExporting) return;

    // Prompt for a destination first, then export in the same click
    const destination = outputPath || (await handleSelectPath());
    if (!destination) return;

    setExportError(null);
    setIsExporting(true);
    try {
      await fileApi.export(fileId, destination, selectedFormat.id, {
        notification: 'silent',
        operation: 'file-export',
        context: { fileId, format: selectedFormat.id },
      });
      addNotification({
        type: 'success',
        title: 'Export successful',
        message: `File exported to ${destination.split(/[/\\]/).pop()}`,
      });
      onClose();
    } catch (err) {
      const message = errorMessage(err, 'Unknown error occurred');
      setExportError(message);
      addNotification({
        type: 'error',
        title: 'Export failed',
        message,
      });
    } finally {
      setIsExporting(false);
    }
  };

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={onClose}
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
        aria-labelledby="export-file-modal-title"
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
                backgroundColor: 'var(--hc-success-subtle)',
                borderRadius: '3px',
              }}
            >
              <FileDownloadOutlinedIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-success)' }} />
            </div>
            <div>
              <h2
                id="export-file-modal-title"
                style={{
                  fontSize: '20px',
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                  margin: 0,
                }}
              >
                Export file
              </h2>
              <p
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text-subtle)',
                  margin: 0,
                }}
              >
                Save translated content
              </p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="icon-btn"
            style={{ width: '32px', height: '32px' }}
          >
            <CloseIcon sx={{ fontSize: 20 }} />
          </button>
        </div>

        {/* Content */}
        <div style={{ padding: '24px', overflowY: 'auto', flex: 1, minHeight: 0 }}>
          {/* Source file info */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '12px',
              padding: '16px',
              backgroundColor: 'var(--hc-n10)',
              borderRadius: '3px',
              border: '1px solid var(--hc-border)',
              marginBottom: '24px',
            }}
          >
            <DescriptionOutlinedIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-text-subtle)' }} />
            <div style={{ flex: 1, minWidth: 0 }}>
              <p
                style={{
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                  margin: 0,
                }}
              >
                Source file
              </p>
              <p
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text-subtle)',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                  margin: 0,
                }}
              >
                {filename}
              </p>
            </div>
          </div>

          {/* Format selection */}
          <div style={{ marginBottom: '24px' }}>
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
              Export format
            </h3>
            <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
              {EXPORT_FORMATS.map((format) => (
                <label
                  key={format.id}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: '16px',
                    padding: '16px',
                    borderRadius: '3px',
                    border: selectedFormat.id === format.id
                      ? '2px solid var(--hc-primary)'
                      : '1px solid var(--hc-n40)',
                    backgroundColor: selectedFormat.id === format.id
                      ? 'var(--hc-primary-subtle)'
                      : 'transparent',
                    cursor: 'pointer',
                    transition: 'all 0.15s',
                  }}
                >
                  <input
                    type="radio"
                    name="format"
                    value={format.id}
                    checked={selectedFormat.id === format.id}
                    onChange={() => setSelectedFormat(format)}
                    style={{ display: 'none' }}
                  />
                  <div
                    style={{
                      padding: '8px',
                      borderRadius: '3px',
                      backgroundColor: format.color,
                    }}
                  >
                    <format.Icon sx={{ fontSize: 20 }} style={{ color: 'white' }} />
                  </div>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <p
                      style={{
                        fontSize: '14px',
                        fontWeight: 500,
                        color: 'var(--hc-text)',
                        margin: 0,
                      }}
                    >
                      {format.name}
                    </p>
                    <p
                      style={{
                        fontSize: '12px',
                        color: 'var(--hc-text-subtle)',
                        margin: 0,
                      }}
                    >
                      {format.description}
                    </p>
                  </div>
                  {selectedFormat.id === format.id && (
                    <CheckCircleIcon
                      sx={{ fontSize: 20 }}
                      style={{ color: 'var(--hc-primary)' }}
                    />
                  )}
                </label>
              ))}
            </div>
          </div>

          {/* Output path */}
          <div>
            <h3
              style={{
                fontSize: '11px',
                fontWeight: 600,
                color: 'var(--hc-text-subtle)',
                textTransform: 'uppercase',
                letterSpacing: '0.04em',
                marginBottom: '8px',
              }}
            >
              Save location
            </h3>
            <button
              onClick={handleSelectPath}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: '12px',
                padding: '16px',
                border: '2px dashed var(--hc-n40)',
                borderRadius: '3px',
                backgroundColor: 'transparent',
                cursor: 'pointer',
                textAlign: 'left',
                transition: 'all 0.15s',
              }}
              onMouseEnter={(e) => {
                e.currentTarget.style.borderColor = 'var(--hc-primary)';
                e.currentTarget.style.backgroundColor = 'var(--hc-n10)';
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.borderColor = 'var(--hc-n40)';
                e.currentTarget.style.backgroundColor = 'transparent';
              }}
            >
              <FolderOutlinedIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-text-subtle)' }} />
              {outputPath ? (
                <span
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    flex: 1,
                  }}
                >
                  {outputPath.split(/[/\\]/).pop()}
                </span>
              ) : (
                <span
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text-subtle)',
                  }}
                >
                  Click to choose save location...
                </span>
              )}
            </button>
          </div>
        </div>

        {exportError && (
          <div
            role="alert"
            style={{
              margin: '0 24px 16px',
              padding: '12px',
              borderRadius: '6px',
              fontSize: '13px',
              color: 'var(--hc-error)',
              backgroundColor: 'var(--hc-error-bg)',
              border: '1px solid var(--hc-error)',
            }}
          >
            {exportError}
          </div>
        )}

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
          <button onClick={onClose} className="btn btn-secondary">
            Cancel
          </button>
          <button
            onClick={handleExport}
            disabled={isExporting}
            className="btn btn-primary"
            style={{ opacity: isExporting ? 0.5 : 1 }}
          >
            {isExporting ? (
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
                Exporting...
              </span>
            ) : (
              'Export'
            )}
          </button>
        </div>
      </div>
    </>
  );
}
