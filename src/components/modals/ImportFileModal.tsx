/**
 * Import File Modal
 *
 * Dialog for importing translation files (Web version with file input).
 */

import { useState, useRef } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { XMarkIcon, DocumentPlusIcon, DocumentTextIcon } from '@heroicons/react/24/outline';

const SUPPORTED_FORMATS = [
  { ext: 'txt', name: 'Plain Text' },
  { ext: 'xliff', name: 'XLIFF' },
  { ext: 'json', name: 'JSON (i18n)' },
  { ext: 'srt', name: 'Subtitles (SRT)' },
];

export function ImportFileModal() {
  const { currentProject, importFile, isLoading, error } = useProjectStore();
  const { closeImportFileModal, addNotification } = useUIStore();
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [selectedFile, setSelectedFile] = useState<File | null>(null);
  const [fileContent, setFileContent] = useState<string>('');
  const [pasteMode, setPasteMode] = useState(false);
  const [pastedText, setPastedText] = useState('');

  const handleFileSelect = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (file) {
      setSelectedFile(file);

      // Read file content
      const reader = new FileReader();
      reader.onload = (event) => {
        setFileContent(event.target?.result as string || '');
      };
      reader.readAsText(file);
    }
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    const file = e.dataTransfer.files?.[0];
    if (file) {
      setSelectedFile(file);
      const reader = new FileReader();
      reader.onload = (event) => {
        setFileContent(event.target?.result as string || '');
      };
      reader.readAsText(file);
    }
  };

  const handleImport = async () => {
    if (!currentProject) return;

    const content = pasteMode ? pastedText : fileContent;
    const filename = pasteMode ? 'pasted-content.txt' : selectedFile?.name || 'imported.txt';

    if (!content.trim()) return;

    try {
      const result = await importFile(content, filename);
      addNotification({
        type: 'success',
        title: 'File imported',
        message: `Imported ${result.segment_count} segments`,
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

  const hasContent = pasteMode ? pastedText.trim() : fileContent.trim();

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[#202124]/60 backdrop-blur-sm"
      onClick={(e) => e.target === e.currentTarget && closeImportFileModal()}
    >
      <div className="w-full max-w-lg bg-white rounded-2xl shadow-2xl overflow-hidden mx-4">
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-[#E8EAED]">
          <h2 className="text-lg font-semibold text-[#202124]">
            Import File
          </h2>
          <button
            onClick={closeImportFileModal}
            className="p-2 rounded-full hover:bg-[#F1F3F4] text-[#5F6368] transition-colors"
          >
            <XMarkIcon className="w-5 h-5" />
          </button>
        </div>

        {/* Mode Toggle */}
        <div className="flex border-b border-[#E8EAED]">
          <button
            onClick={() => setPasteMode(false)}
            className={`flex-1 py-3 text-sm font-medium transition-colors ${
              !pasteMode
                ? 'text-[#1A73E8] border-b-2 border-[#1A73E8] bg-[#E8F0FE]'
                : 'text-[#5F6368] hover:bg-[#F1F3F4]'
            }`}
          >
            Upload File
          </button>
          <button
            onClick={() => setPasteMode(true)}
            className={`flex-1 py-3 text-sm font-medium transition-colors ${
              pasteMode
                ? 'text-[#1A73E8] border-b-2 border-[#1A73E8] bg-[#E8F0FE]'
                : 'text-[#5F6368] hover:bg-[#F1F3F4]'
            }`}
          >
            Paste Text
          </button>
        </div>

        {/* Content */}
        <div className="p-6 space-y-4">
          {/* Error message */}
          {error && (
            <div className="p-3 bg-red-50 border border-red-200 rounded-xl text-sm text-red-700">
              {error}
            </div>
          )}

          {pasteMode ? (
            /* Paste text area */
            <div>
              <label className="block text-sm font-medium text-[#5F6368] mb-1.5">
                Paste your source text (one segment per line)
              </label>
              <textarea
                value={pastedText}
                onChange={(e) => setPastedText(e.target.value)}
                placeholder="Enter text to translate...&#10;Each line will become a segment."
                rows={10}
                className="w-full px-4 py-3 bg-[#F1F3F4] border border-[#DADCE0] rounded-xl text-sm text-[#202124] placeholder-[#80868B] focus:outline-none focus:border-[#1A73E8] focus:ring-2 focus:ring-[#D2E3FC] transition-all resize-none font-mono"
                autoFocus
              />
              <p className="text-xs text-[#80868B] mt-2">
                {pastedText.split('\n').filter(l => l.trim()).length} segments detected
              </p>
            </div>
          ) : (
            /* File selection */
            <>
              <input
                ref={fileInputRef}
                type="file"
                accept=".txt,.xliff,.xlf,.json,.srt"
                onChange={handleFileSelect}
                className="hidden"
              />
              <div
                onClick={() => fileInputRef.current?.click()}
                onDragOver={(e) => e.preventDefault()}
                onDrop={handleDrop}
                className={`p-8 border-2 border-dashed rounded-2xl cursor-pointer transition-all text-center ${
                  selectedFile
                    ? 'border-[#1A73E8] bg-[#E8F0FE]'
                    : 'border-[#DADCE0] hover:border-[#1A73E8] hover:bg-[#F8F9FA]'
                }`}
              >
                {selectedFile ? (
                  <div>
                    <DocumentTextIcon className="w-12 h-12 mx-auto text-[#1A73E8] mb-3" />
                    <p className="text-sm font-medium text-[#202124] truncate">
                      {selectedFile.name}
                    </p>
                    <p className="text-xs text-[#5F6368] mt-1">
                      {(selectedFile.size / 1024).toFixed(1)} KB
                    </p>
                    <p className="text-xs text-[#1A73E8] mt-2">
                      Click to change
                    </p>
                  </div>
                ) : (
                  <div>
                    <DocumentPlusIcon className="w-12 h-12 mx-auto text-[#80868B] mb-3" />
                    <p className="text-sm font-medium text-[#202124]">
                      Click to select a file
                    </p>
                    <p className="text-xs text-[#80868B] mt-1">
                      or drag and drop
                    </p>
                  </div>
                )}
              </div>

              {/* Supported formats */}
              <div className="pt-2">
                <p className="text-xs text-[#80868B] mb-2">
                  Supported formats:
                </p>
                <div className="flex flex-wrap gap-2">
                  {SUPPORTED_FORMATS.map((format) => (
                    <span
                      key={format.ext}
                      className="px-2.5 py-1 text-xs bg-[#F1F3F4] text-[#5F6368] rounded-full"
                    >
                      {format.name}
                    </span>
                  ))}
                </div>
              </div>
            </>
          )}
        </div>

        {/* Footer */}
        <div className="flex justify-end gap-3 px-6 py-4 border-t border-[#E8EAED] bg-[#F8F9FA]">
          <button
            onClick={closeImportFileModal}
            className="px-5 py-2.5 text-sm font-medium text-[#5F6368] hover:text-[#202124] hover:bg-[#E8EAED] rounded-xl transition-all"
          >
            Cancel
          </button>
          <button
            onClick={handleImport}
            disabled={!hasContent || isLoading}
            className="px-5 py-2.5 text-sm font-medium bg-[#1A73E8] text-white rounded-xl hover:bg-[#1557B0] disabled:opacity-50 disabled:cursor-not-allowed transition-all"
          >
            {isLoading ? 'Importing...' : 'Import'}
          </button>
        </div>
      </div>
    </div>
  );
}
