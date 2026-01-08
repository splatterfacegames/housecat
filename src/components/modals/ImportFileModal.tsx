/**
 * Import File Modal
 * 
 * Atlassian/Jira-style dialog for importing translation files.
 * Supports Android XML (strings.xml), XLIFF, DOCX, JSON, and more.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { 
  XMarkIcon, 
  DocumentPlusIcon, 
  FolderOpenIcon,
  DocumentTextIcon,
  DevicePhoneMobileIcon,
  CodeBracketIcon,
  FilmIcon,
  CheckCircleIcon,
} from '@heroicons/react/24/outline';
import { open } from '@tauri-apps/plugin-dialog';

interface FileFormat {
  id: string;
  name: string;
  description: string;
  extensions: string[];
  icon: React.ComponentType<{ className?: string }>;
  color: string;
}

const SUPPORTED_FORMATS: FileFormat[] = [
  { 
    id: 'android', 
    name: 'Android XML', 
    description: 'strings.xml, arrays.xml, plurals.xml',
    extensions: ['xml'],
    icon: DevicePhoneMobileIcon,
    color: 'bg-green-500',
  },
  { 
    id: 'xliff', 
    name: 'XLIFF', 
    description: 'Industry standard bilingual format',
    extensions: ['xliff', 'xlf', 'sdlxliff'],
    icon: CodeBracketIcon,
    color: 'bg-blue-500',
  },
  { 
    id: 'docx', 
    name: 'Word Document', 
    description: 'Microsoft Word files',
    extensions: ['docx'],
    icon: DocumentTextIcon,
    color: 'bg-indigo-500',
  },
  { 
    id: 'json', 
    name: 'JSON (i18n)', 
    description: 'Localization JSON files',
    extensions: ['json'],
    icon: CodeBracketIcon,
    color: 'bg-yellow-500',
  },
  { 
    id: 'srt', 
    name: 'Subtitles', 
    description: 'SRT subtitle files',
    extensions: ['srt'],
    icon: FilmIcon,
    color: 'bg-purple-500',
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
      const selected = await open({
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
    <div className="fixed inset-0 z-50 flex items-center justify-center">
      {/* Backdrop */}
      <div 
        className="absolute inset-0 bg-slate-900/60 backdrop-blur-sm"
        onClick={closeImportFileModal}
      />
      
      {/* Modal */}
      <div className="relative w-full max-w-lg bg-white rounded-lg shadow-2xl animate-fade-in">
        {/* Header - Jira style */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-200">
          <div className="flex items-center gap-3">
            <div className="p-2 bg-blue-50 rounded-lg">
              <DocumentPlusIcon className="w-5 h-5 text-blue-600" />
            </div>
            <div>
              <h2 className="text-lg font-semibold text-slate-900">
                Import File
              </h2>
              <p className="text-sm text-slate-500">
                Add a file to translate
              </p>
            </div>
          </div>
          <button
            onClick={closeImportFileModal}
            className="p-2 rounded-lg hover:bg-slate-100 text-slate-400 hover:text-slate-600 transition-colors"
          >
            <XMarkIcon className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 space-y-6">
          {/* Error message - Jira style */}
          {error && (
            <div className="flex items-start gap-3 p-4 bg-red-50 border border-red-200 rounded-lg">
              <div className="flex-shrink-0 w-5 h-5 mt-0.5 text-red-500">
                <svg viewBox="0 0 20 20" fill="currentColor">
                  <path fillRule="evenodd" d="M10 18a8 8 0 100-16 8 8 0 000 16zM8.707 7.293a1 1 0 00-1.414 1.414L8.586 10l-1.293 1.293a1 1 0 101.414 1.414L10 11.414l1.293 1.293a1 1 0 001.414-1.414L11.414 10l1.293-1.293a1 1 0 00-1.414-1.414L10 8.586 8.707 7.293z" clipRule="evenodd" />
                </svg>
              </div>
              <div>
                <h4 className="text-sm font-medium text-red-800">Import Error</h4>
                <p className="text-sm text-red-600 mt-1">{error}</p>
              </div>
            </div>
          )}

          {/* File drop zone - Jira/Atlassian style */}
          <div
            onClick={handleSelectFile}
            onDragOver={handleDragOver}
            onDragLeave={handleDragLeave}
            onDrop={handleDrop}
            className={`
              relative p-8 border-2 border-dashed rounded-lg cursor-pointer transition-all duration-200
              ${isDragging 
                ? 'border-blue-400 bg-blue-50' 
                : selectedFile 
                  ? 'border-green-300 bg-green-50' 
                  : 'border-slate-300 hover:border-blue-400 hover:bg-slate-50'
              }
            `}
          >
            {selectedFile ? (
              <div className="flex items-center gap-4">
                <div className={`p-3 rounded-lg ${detectedFormat?.color || 'bg-slate-500'}`}>
                  {detectedFormat?.icon ? (
                    <detectedFormat.icon className="w-6 h-6 text-white" />
                  ) : (
                    <DocumentTextIcon className="w-6 h-6 text-white" />
                  )}
                </div>
                <div className="flex-1 min-w-0">
                  <p className="text-sm font-medium text-slate-900 truncate">
                    {filename}
                  </p>
                  <p className="text-sm text-slate-500">
                    {detectedFormat?.name || 'Unknown format'} • Click to change
                  </p>
                </div>
                <CheckCircleIcon className="w-6 h-6 text-green-500 flex-shrink-0" />
              </div>
            ) : (
              <div className="text-center">
                <FolderOpenIcon className="w-12 h-12 mx-auto text-slate-400 mb-3" />
                <p className="text-sm font-medium text-slate-700">
                  Click to select a file
                </p>
                <p className="text-xs text-slate-500 mt-1">
                  or drag and drop here
                </p>
              </div>
            )}
          </div>

          {/* Supported formats grid - Jira card style */}
          <div>
            <h3 className="text-sm font-medium text-slate-700 mb-3">
              Supported formats
            </h3>
            <div className="grid grid-cols-2 gap-2">
              {SUPPORTED_FORMATS.map((format) => (
                <div
                  key={format.id}
                  className={`
                    flex items-center gap-3 p-3 rounded-lg border transition-colors
                    ${detectedFormat?.id === format.id 
                      ? 'border-blue-300 bg-blue-50' 
                      : 'border-slate-200 hover:border-slate-300 hover:bg-slate-50'
                    }
                  `}
                >
                  <div className={`p-1.5 rounded ${format.color}`}>
                    <format.icon className="w-4 h-4 text-white" />
                  </div>
                  <div className="min-w-0">
                    <p className="text-sm font-medium text-slate-700 truncate">
                      {format.name}
                    </p>
                    <p className="text-xs text-slate-500 truncate">
                      {format.description}
                    </p>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>

        {/* Footer - Jira style buttons */}
        <div className="flex items-center justify-end gap-3 px-6 py-4 border-t border-slate-200 bg-slate-50 rounded-b-lg">
          <button
            onClick={closeImportFileModal}
            className="px-4 py-2 text-sm font-medium text-slate-700 hover:text-slate-900 hover:bg-slate-200 rounded-lg transition-colors"
          >
            Cancel
          </button>
          <button
            onClick={handleImport}
            disabled={!selectedFile || isLoading}
            className={`
              px-4 py-2 text-sm font-medium rounded-lg transition-all duration-200
              ${!selectedFile || isLoading
                ? 'bg-slate-100 text-slate-400 cursor-not-allowed'
                : 'bg-blue-600 text-white hover:bg-blue-700 shadow-sm hover:shadow'
              }
            `}
          >
            {isLoading ? (
              <span className="flex items-center gap-2">
                <svg className="animate-spin w-4 h-4" viewBox="0 0 24 24">
                  <circle className="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" strokeWidth="4" fill="none" />
                  <path className="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z" />
                </svg>
                Importing...
              </span>
            ) : (
              'Import File'
            )}
          </button>
        </div>
      </div>
    </div>
  );
}
