/**
 * Import File Modal
 *
 * Atlassian/JIRA-style dialog for importing translation files.
 * Supports Android XML (strings.xml), XLIFF, DOCX, JSON, and more.
 */

import { Button } from '../ui';
import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { Modal } from '../ui/Modal';
import {
  FolderOpen as FolderOpenOutlinedIcon,
  FileText as DescriptionOutlinedIcon,
  Smartphone as PhoneAndroidOutlinedIcon,
  Code as CodeOutlinedIcon,
  Captions as SubtitlesOutlinedIcon,
  CircleCheck as CheckCircleOutlineIcon,
  type LucideIcon,
} from 'lucide-react';

import { openDialog } from '../../lib/tauri';

interface FileFormat {
  id: string;
  name: string;
  description: string;
  extensions: string[];
  Icon: LucideIcon;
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
    description: 'SRT subtitle files',
    extensions: ['srt'],
    Icon: SubtitlesOutlinedIcon,
    color: 'var(--hc-purple-500)',
  },
];

export function ImportFileModal() {
  const { currentProject, importFile, isLoading, error } = useProjectStore();
  const { closeImportFileModal, addNotification } = useUIStore();

  const [selectedFile, setSelectedFile] = useState<string>('');
  const [detectedFormat, setDetectedFormat] = useState<FileFormat | null>(null);
  const [isDragging, setIsDragging] = useState(false);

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
    try {
      const selected = await openDialog({
        multiple: false,
        title: 'Select file to import',
        filters: [
          {
            name: 'All Supported Files',
            extensions: ['xml', 'xliff', 'xlf', 'sdlxliff', 'docx', 'json', 'srt'],
          },
          { name: 'Android XML', extensions: ['xml'] },
          { name: 'XLIFF', extensions: ['xliff', 'xlf', 'sdlxliff'] },
          { name: 'Word Document', extensions: ['docx'] },
          { name: 'JSON', extensions: ['json'] },
          { name: 'Subtitles', extensions: ['srt'] },
          { name: 'All Files', extensions: ['*'] },
        ],
      });
      if (selected) {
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

    try {
      const result = await importFile(selectedFile);
      addNotification({
        type: 'success',
        title: 'File imported successfully',
        message: `Imported ${result.segment_count} segments from ${result.filename}`,
      });
      closeImportFileModal();
    } catch (err) {
      addNotification({
        type: 'error',
        title: 'Import failed',
        message: err instanceof Error ? err.message : 'Unknown error occurred',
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
    <Modal
      isOpen
      title="Import file"
      size="lg"
      onClose={closeImportFileModal}
      footer={
        <>
          <Button onClick={closeImportFileModal} variant="secondary">
            Cancel
          </Button>
          <Button
            onClick={handleImport}
            disabled={!selectedFile || isLoading}
            variant="primary"
            loading={isLoading}
          >
            {isLoading ? 'Importing...' : 'Import file'}
          </Button>
        </>
      }
    >
        {/* Content */}
        <div>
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
          <Button
            variant="outline"
            fullWidth
            onClick={handleSelectFile}
            onDragOver={handleDragOver}
            onDragLeave={handleDragLeave}
            onDrop={handleDrop}
            style={{
              position: 'relative',
              height: 'auto',
              minWidth: 0,
              whiteSpace: 'normal',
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
              <span style={{ display: 'flex', alignItems: 'center', gap: '16px', minWidth: 0, width: '100%' }}>
                <span
                  style={{
                    padding: '12px',
                    borderRadius: '3px',
                    backgroundColor: detectedFormat?.color || 'var(--hc-n400)',
                  }}
                >
                  {detectedFormat?.Icon ? (
                    <detectedFormat.Icon aria-hidden="true" size={24} style={{ flexShrink: 0, color: 'white' }} />
                  ) : (
                    <DescriptionOutlinedIcon aria-hidden="true" size={24} style={{ flexShrink: 0, color: 'white' }} />
                  )}
                </span>
                <span style={{ flex: 1, minWidth: 0 }}>
                  <span
                    style={{
                      display: 'block', fontSize: '14px',
                      fontWeight: 500,
                      color: 'var(--hc-text)',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                      margin: 0,
                    }}
                  >
                    {filename}
                  </span>
                  <span
                    style={{
                      display: 'block', fontSize: '14px',
                      color: 'var(--hc-text-subtle)',
                      margin: 0,
                    }}
                  >
                    {detectedFormat?.name || 'Unknown format'} - Click to change
                  </span>
                </span>
                <CheckCircleOutlineIcon aria-hidden="true"
                  size={24} style={{ color: 'var(--hc-success)', flexShrink: 0 }}
                />
              </span>
            ) : (
              <span style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', textAlign: 'center', minWidth: 0, width: '100%' }}>
                <FolderOpenOutlinedIcon aria-hidden="true"
                  size={48} style={{ flexShrink: 0, color: 'var(--hc-n200)', marginBottom: '12px' }}
                />
                <span
                  style={{
                    display: 'block', fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text)',
                    margin: 0,
                  }}
                >
                  Click to select a file
                </span>
                <span
                  style={{
                    display: 'block', fontSize: '12px',
                    color: 'var(--hc-text-subtle)',
                    marginTop: '4px',
                  }}
                >
                  or drag and drop here
                </span>
              </span>
            )}
          </Button>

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
                gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 14rem), 1fr))',
                minWidth: 0,
                gap: '8px',
              }}
            >
              {SUPPORTED_FORMATS.map((format) => (
                <div
                  key={format.id}
                  style={{
                    display: 'flex',
                    minWidth: 0,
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
                      flexShrink: 0,
                      borderRadius: '3px',
                      backgroundColor: format.color,
                    }}
                  >
                    <format.Icon aria-hidden="true" size={16} style={{ flexShrink: 0, color: 'white' }} />
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <p
                      style={{
                        fontSize: '14px',
                        fontWeight: 500,
                        color: 'var(--hc-text)',
                        overflowWrap: 'anywhere',
                        margin: 0,
                      }}
                    >
                      {format.name}
                    </p>
                    <p
                      style={{
                        fontSize: '12px',
                        color: 'var(--hc-text-subtle)',
                        overflowWrap: 'anywhere',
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

    </Modal>
  );
}
