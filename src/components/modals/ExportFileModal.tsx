/**
 * Export File Modal
 *
 * Atlassian/Jira-style dialog for exporting translated files.
 * Supports Android XML, XLIFF, JSON, and more.
 */

import { Button, Select } from '../ui';
import { useState, useEffect } from 'react';
import { useUIStore } from '../../stores/uiStore';
import { Modal } from '../ui/Modal';
import {
  FileText as DescriptionOutlinedIcon,
  Folder as FolderOutlinedIcon,
} from 'lucide-react';

import { saveDialog } from '../../lib/tauri';
import { fileApi } from '../../lib/api';

interface ExportFormat {
  id: string;
  name: string;
  description: string;
  extension: string;
}

const EXPORT_FORMATS: ExportFormat[] = [
  {
    id: 'android_xml',
    name: 'Android XML',
    description: 'Export as strings.xml for Android',
    extension: 'xml',
  },
  {
    id: 'xliff',
    name: 'XLIFF',
    description: 'Industry standard bilingual format',
    extension: 'xliff',
  },
  {
    id: 'json',
    name: 'JSON',
    description: 'Localization JSON file',
    extension: 'json',
  },
  {
    id: 'srt',
    name: 'Subtitles',
    description: 'SRT subtitle file',
    extension: 'srt',
  },
];

interface ExportFileModalProps {
  fileId: string;
  filename: string;
  onClose: () => void;
}

// Default format is Android XML - verified to exist
const DEFAULT_FORMAT: ExportFormat = EXPORT_FORMATS[0]!;

export function ExportFileModal({ fileId, filename, onClose }: ExportFileModalProps) {
  const { addNotification } = useUIStore();
  const [selectedFormat, setSelectedFormat] = useState<ExportFormat>(DEFAULT_FORMAT);
  const [isExporting, setIsExporting] = useState(false);
  const [outputPath, setOutputPath] = useState<string>('');

  // Detect best format based on original filename
  useEffect(() => {
    const ext = filename.split('.').pop()?.toLowerCase() || '';
    const name = filename.toLowerCase();

    if (ext === 'xml' || name.includes('strings')) {
      const format = EXPORT_FORMATS.find(f => f.id === 'android_xml');
      if (format) setSelectedFormat(format);
    } else if (ext === 'xliff' || ext === 'xlf') {
      const format = EXPORT_FORMATS.find(f => f.id === 'xliff');
      if (format) setSelectedFormat(format);
    } else if (ext === 'json') {
      const format = EXPORT_FORMATS.find(f => f.id === 'json');
      if (format) setSelectedFormat(format);
    } else if (ext === 'srt') {
      const format = EXPORT_FORMATS.find(f => f.id === 'srt');
      if (format) setSelectedFormat(format);
    }
  }, [filename]);

  const handleSelectPath = async () => {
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
      }
    } catch (error) {
      console.error('Failed to open save dialog:', error);
    }
  };

  const handleExport = async () => {
    if (!outputPath) {
      // If no path selected, prompt for one
      await handleSelectPath();
      return;
    }

    setIsExporting(true);
    try {
      await fileApi.export(fileId, outputPath, selectedFormat.id);
      addNotification({
        type: 'success',
        title: 'Export successful',
        message: `File exported to ${outputPath.split(/[/\\]/).pop()}`,
      });
      onClose();
    } catch (err) {
      addNotification({
        type: 'error',
        title: 'Export failed',
        message: err instanceof Error ? err.message : 'Unknown error occurred',
      });
    } finally {
      setIsExporting(false);
    }
  };

  return (
    <Modal isOpen title="Export file" size="lg" onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} variant="secondary">
            Cancel
          </Button>
          <Button
            onClick={handleExport}
            disabled={isExporting}
            variant="primary"
            loading={isExporting}
          >
            {isExporting ? 'Exporting...' : 'Export'}
          </Button>
        </>
      }
    >
        {/* Content */}
        <div>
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
            <DescriptionOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-text-subtle)' }} />
            <div style={{ flex: 1, minWidth: 0 }}>
              <p
                style={{
                  fontSize: '14px',
                  fontWeight: 500,
                  margin: 0,
                }}
              >
                Source file
              </p>
              <p
                style={{
                  fontSize: '14px',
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
            <Select
              label="Export format"
              value={selectedFormat.id}
              onChange={(value) => {
                const format = EXPORT_FORMATS.find(item => item.id === value);
                if (format) setSelectedFormat(format);
              }}
              options={EXPORT_FORMATS.map(format => ({ value: format.id, label: `${format.name} — ${format.description}` }))}
              fullWidth
            />
          </div>

          {/* Output path */}
          <div>
            <h3
              style={{
                fontSize: '11px',
                fontWeight: 600,
                textTransform: 'uppercase',
                letterSpacing: '0.04em',
                marginBottom: '8px',
              }}
            >
              Save location
            </h3>
            <Button
              onClick={handleSelectPath}
              variant="outline"
              size="lg"
              fullWidth
              leftIcon={<FolderOutlinedIcon aria-hidden="true" size={20} />}
            >
              {outputPath ? (
                <span
                  style={{
                    fontSize: '14px',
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
                  }}
                >
                  Click to choose save location...
                </span>
              )}
            </Button>
          </div>
        </div>

    </Modal>
  );
}
