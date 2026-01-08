/**
 * Export File Modal
 * 
 * Atlassian/Jira-style dialog for exporting translated files.
 * Supports Android XML, XLIFF, JSON, and more.
 */

import { useState, useEffect } from 'react';
import { useUIStore } from '../../stores/uiStore';
import { 
  XMarkIcon, 
  ArrowDownTrayIcon,
  DocumentTextIcon,
  DevicePhoneMobileIcon,
  CodeBracketIcon,
  FilmIcon,
  FolderIcon,
  CheckIcon,
} from '@heroicons/react/24/outline';
import { save } from '@tauri-apps/plugin-dialog';
import { fileApi } from '../../lib/api';

interface ExportFormat {
  id: string;
  name: string;
  description: string;
  extension: string;
  icon: React.ComponentType<{ className?: string }>;
  color: string;
}

const EXPORT_FORMATS: ExportFormat[] = [
  { 
    id: 'android_xml', 
    name: 'Android XML', 
    description: 'Export as strings.xml for Android',
    extension: 'xml',
    icon: DevicePhoneMobileIcon,
    color: 'bg-green-500',
  },
  { 
    id: 'xliff', 
    name: 'XLIFF', 
    description: 'Industry standard bilingual format',
    extension: 'xliff',
    icon: CodeBracketIcon,
    color: 'bg-blue-500',
  },
  { 
    id: 'json', 
    name: 'JSON', 
    description: 'Localization JSON file',
    extension: 'json',
    icon: CodeBracketIcon,
    color: 'bg-yellow-500',
  },
  { 
    id: 'srt', 
    name: 'Subtitles', 
    description: 'SRT subtitle file',
    extension: 'srt',
    icon: FilmIcon,
    color: 'bg-purple-500',
  },
];

interface ExportFileModalProps {
  fileId: string;
  filename: string;
  onClose: () => void;
}

// Default format is Android XML - verified to exist
const DEFAULT_FORMAT: ExportFormat = {
  id: 'android_xml', 
  name: 'Android XML', 
  description: 'Export as strings.xml for Android',
  extension: 'xml',
  icon: DevicePhoneMobileIcon,
  color: 'bg-green-500',
};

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
      const selected = await save({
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
    <div className="fixed inset-0 z-50 flex items-center justify-center">
      {/* Backdrop */}
      <div 
        className="absolute inset-0 bg-slate-900/60 backdrop-blur-sm"
        onClick={onClose}
      />
      
      {/* Modal */}
      <div className="relative w-full max-w-lg bg-white rounded-lg shadow-2xl animate-fade-in">
        {/* Header - Jira style */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-200">
          <div className="flex items-center gap-3">
            <div className="p-2 bg-green-50 rounded-lg">
              <ArrowDownTrayIcon className="w-5 h-5 text-green-600" />
            </div>
            <div>
              <h2 className="text-lg font-semibold text-slate-900">
                Export File
              </h2>
              <p className="text-sm text-slate-500">
                Save translated content
              </p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="p-2 rounded-lg hover:bg-slate-100 text-slate-400 hover:text-slate-600 transition-colors"
          >
            <XMarkIcon className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 space-y-6">
          {/* Source file info */}
          <div className="flex items-center gap-3 p-4 bg-slate-50 rounded-lg border border-slate-200">
            <DocumentTextIcon className="w-5 h-5 text-slate-500" />
            <div className="flex-1 min-w-0">
              <p className="text-sm font-medium text-slate-700">Source file</p>
              <p className="text-sm text-slate-500 truncate">{filename}</p>
            </div>
          </div>

          {/* Format selection - Jira radio card style */}
          <div>
            <h3 className="text-sm font-medium text-slate-700 mb-3">
              Export format
            </h3>
            <div className="space-y-2">
              {EXPORT_FORMATS.map((format) => (
                <label
                  key={format.id}
                  className={`
                    flex items-center gap-4 p-4 rounded-lg border cursor-pointer transition-all
                    ${selectedFormat.id === format.id 
                      ? 'border-blue-400 bg-blue-50 ring-2 ring-blue-100' 
                      : 'border-slate-200 hover:border-slate-300 hover:bg-slate-50'
                    }
                  `}
                >
                  <input
                    type="radio"
                    name="format"
                    value={format.id}
                    checked={selectedFormat.id === format.id}
                    onChange={() => setSelectedFormat(format)}
                    className="sr-only"
                  />
                  <div className={`p-2 rounded-lg ${format.color}`}>
                    <format.icon className="w-5 h-5 text-white" />
                  </div>
                  <div className="flex-1 min-w-0">
                    <p className="text-sm font-medium text-slate-900">
                      {format.name}
                    </p>
                    <p className="text-xs text-slate-500">
                      {format.description}
                    </p>
                  </div>
                  {selectedFormat.id === format.id && (
                    <div className="p-1 bg-blue-500 rounded-full">
                      <CheckIcon className="w-4 h-4 text-white" />
                    </div>
                  )}
                </label>
              ))}
            </div>
          </div>

          {/* Output path */}
          <div>
            <h3 className="text-sm font-medium text-slate-700 mb-2">
              Save location
            </h3>
            <button
              onClick={handleSelectPath}
              className="w-full flex items-center gap-3 p-4 border border-slate-300 border-dashed rounded-lg hover:border-blue-400 hover:bg-slate-50 transition-colors text-left"
            >
              <FolderIcon className="w-5 h-5 text-slate-400" />
              {outputPath ? (
                <span className="text-sm text-slate-700 truncate flex-1">
                  {outputPath.split(/[/\\]/).pop()}
                </span>
              ) : (
                <span className="text-sm text-slate-500">
                  Click to choose save location...
                </span>
              )}
            </button>
          </div>
        </div>

        {/* Footer - Jira style buttons */}
        <div className="flex items-center justify-end gap-3 px-6 py-4 border-t border-slate-200 bg-slate-50 rounded-b-lg">
          <button
            onClick={onClose}
            className="px-4 py-2 text-sm font-medium text-slate-700 hover:text-slate-900 hover:bg-slate-200 rounded-lg transition-colors"
          >
            Cancel
          </button>
          <button
            onClick={handleExport}
            disabled={isExporting}
            className={`
              px-4 py-2 text-sm font-medium rounded-lg transition-all duration-200
              ${isExporting
                ? 'bg-slate-100 text-slate-400 cursor-not-allowed'
                : 'bg-blue-600 text-white hover:bg-blue-700 shadow-sm hover:shadow'
              }
            `}
          >
            {isExporting ? (
              <span className="flex items-center gap-2">
                <svg className="animate-spin w-4 h-4" viewBox="0 0 24 24">
                  <circle className="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" strokeWidth="4" fill="none" />
                  <path className="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z" />
                </svg>
                Exporting...
              </span>
            ) : (
              'Export'
            )}
          </button>
        </div>
      </div>
    </div>
  );
}
