/**
 * Import File Modal
 * 
 * Dialog for importing translation files.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { XMarkIcon, DocumentPlusIcon } from '@heroicons/react/24/outline';
import { open } from '@tauri-apps/plugin-dialog';

const SUPPORTED_FORMATS = [
  { ext: 'xliff', name: 'XLIFF', pattern: '*.xliff,*.xlf' },
  { ext: 'sdlxliff', name: 'SDL XLIFF', pattern: '*.sdlxliff' },
  { ext: 'docx', name: 'Word Document', pattern: '*.docx' },
  { ext: 'json', name: 'JSON (i18n)', pattern: '*.json' },
  { ext: 'srt', name: 'Subtitles (SRT)', pattern: '*.srt' },
  { ext: 'txt', name: 'Plain Text', pattern: '*.txt' },
];

export function ImportFileModal() {
  const { currentProject, importFile, isLoading, error } = useProjectStore();
  const { closeImportFileModal, addNotification } = useUIStore();

  const [selectedFile, setSelectedFile] = useState<string>('');

  const handleSelectFile = async () => {
    try {
      const selected = await open({
        multiple: false,
        title: 'Select file to import',
        filters: [
          {
            name: 'Supported Files',
            extensions: ['xliff', 'xlf', 'sdlxliff', 'docx', 'json', 'srt', 'txt'],
          },
          { name: 'XLIFF', extensions: ['xliff', 'xlf'] },
          { name: 'SDL XLIFF', extensions: ['sdlxliff'] },
          { name: 'Word Document', extensions: ['docx'] },
          { name: 'JSON', extensions: ['json'] },
          { name: 'Subtitles', extensions: ['srt'] },
          { name: 'All Files', extensions: ['*'] },
        ],
      });
      if (selected) {
        setSelectedFile(selected as string);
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
        title: 'File imported',
        message: `Imported ${result.segment_count} segments from ${result.filename}`,
      });
      closeImportFileModal();
    } catch (err) {
      addNotification({
        type: 'error',
        title: 'Import failed',
        message: err instanceof Error ? err.message : 'Unknown error',
      });
    }
  };

  if (!currentProject) {
    return null;
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black bg-opacity-50">
      <div className="w-full max-w-md bg-[var(--bg-secondary)] rounded-lg shadow-xl">
        {/* Header */}
        <div className="flex items-center justify-between p-4 border-b border-[var(--border-color)]">
          <h2 className="text-lg font-medium text-[var(--text-primary)]">
            Import File
          </h2>
          <button
            onClick={closeImportFileModal}
            className="p-1 rounded hover:bg-[var(--bg-hover)] text-[var(--text-secondary)]"
          >
            <XMarkIcon className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 space-y-4">
          {/* Error message */}
          {error && (
            <div className="p-3 bg-[var(--accent-error)] bg-opacity-10 border border-[var(--accent-error)] rounded text-sm text-[var(--accent-error)]">
              {error}
            </div>
          )}

          {/* File selection */}
          <div
            onClick={handleSelectFile}
            className="p-8 border-2 border-dashed border-[var(--border-color)] rounded-lg cursor-pointer hover:border-[var(--accent-primary)] transition-colors text-center"
          >
            {selectedFile ? (
              <div>
                <DocumentPlusIcon className="w-12 h-12 mx-auto text-[var(--accent-primary)] mb-2" />
                <p className="text-sm text-[var(--text-primary)] truncate">
                  {selectedFile.split(/[/\\]/).pop()}
                </p>
                <p className="text-xs text-[var(--text-muted)] mt-1">
                  Click to change
                </p>
              </div>
            ) : (
              <div>
                <DocumentPlusIcon className="w-12 h-12 mx-auto text-[var(--text-muted)] mb-2" />
                <p className="text-sm text-[var(--text-primary)]">
                  Click to select a file
                </p>
                <p className="text-xs text-[var(--text-muted)] mt-1">
                  or drag and drop
                </p>
              </div>
            )}
          </div>

          {/* Supported formats */}
          <div>
            <p className="text-xs text-[var(--text-muted)] mb-2">
              Supported formats:
            </p>
            <div className="flex flex-wrap gap-1">
              {SUPPORTED_FORMATS.map((format) => (
                <span
                  key={format.ext}
                  className="px-2 py-0.5 text-xs bg-[var(--bg-tertiary)] rounded"
                >
                  {format.name}
                </span>
              ))}
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="flex justify-end gap-2 p-4 border-t border-[var(--border-color)]">
          <button
            onClick={closeImportFileModal}
            className="px-4 py-2 text-sm text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            Cancel
          </button>
          <button
            onClick={handleImport}
            disabled={!selectedFile || isLoading}
            className="px-4 py-2 text-sm bg-[var(--accent-primary)] text-white rounded hover:opacity-90 disabled:opacity-50"
          >
            {isLoading ? 'Importing...' : 'Import'}
          </button>
        </div>
      </div>
    </div>
  );
}
