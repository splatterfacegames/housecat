/**
 * New Project Modal
 * 
 * Dialog for creating a new translation project.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { XMarkIcon, FolderIcon } from '@heroicons/react/24/outline';
import { open } from '@tauri-apps/plugin-dialog';

// Common language codes
const LANGUAGES = [
  { code: 'en', name: 'English' },
  { code: 'de', name: 'German' },
  { code: 'fr', name: 'French' },
  { code: 'es', name: 'Spanish' },
  { code: 'it', name: 'Italian' },
  { code: 'pt', name: 'Portuguese' },
  { code: 'nl', name: 'Dutch' },
  { code: 'pl', name: 'Polish' },
  { code: 'ru', name: 'Russian' },
  { code: 'ja', name: 'Japanese' },
  { code: 'zh', name: 'Chinese' },
  { code: 'ko', name: 'Korean' },
  { code: 'ar', name: 'Arabic' },
];

export function NewProjectModal() {
  const { createProject, isLoading, error } = useProjectStore();
  const { closeNewProjectModal } = useUIStore();

  const [name, setName] = useState('');
  const [sourceLang, setSourceLang] = useState('en');
  const [targetLang, setTargetLang] = useState('de');
  const [path, setPath] = useState('');

  const handleSelectPath = async () => {
    try {
      const selected = await open({
        directory: true,
        title: 'Select project folder',
      });
      if (selected) {
        setPath(selected as string);
      }
    } catch (error) {
      console.error('Failed to open folder dialog:', error);
    }
  };

  const handleCreate = async () => {
    if (!name.trim() || !path) return;

    try {
      await createProject(name, sourceLang, targetLang, path);
      closeNewProjectModal();
    } catch {
      // Error is handled by the store
    }
  };

  const isValid = name.trim() && path && sourceLang !== targetLang;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black bg-opacity-50">
      <div className="w-full max-w-md bg-surface-100 dark:bg-surface-700 rounded-lg shadow-xl">
        {/* Header */}
        <div className="flex items-center justify-between p-4 border-b border-surface-300 dark:border-surface-600">
          <h2 className="text-lg font-medium text-surface-900 dark:text-surface-100">
            New Project
          </h2>
          <button
            onClick={closeNewProjectModal}
            className="p-1 rounded hover:bg-surface-200 dark:hover:bg-surface-600 text-surface-700 dark:text-surface-300"
          >
            <XMarkIcon className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 space-y-4">
          {/* Error message */}
          {error && (
            <div className="p-3 bg-red-500/10 dark:bg-red-500/10 border border-red-500 dark:border-red-500 rounded text-sm text-red-600 dark:text-red-400">
              {error}
            </div>
          )}

          {/* Project name */}
          <div>
            <label className="block text-sm font-medium text-surface-900 dark:text-surface-100 mb-1">
              Project Name
            </label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="My Translation Project"
              className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
              autoFocus
            />
          </div>

          {/* Language pair */}
          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="block text-sm font-medium text-surface-900 dark:text-surface-100 mb-1">
                Source Language
              </label>
              <select
                value={sourceLang}
                onChange={(e) => setSourceLang(e.target.value)}
                className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
              >
                {LANGUAGES.map((lang) => (
                  <option key={lang.code} value={lang.code}>
                    {lang.name} ({lang.code})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="block text-sm font-medium text-surface-900 dark:text-surface-100 mb-1">
                Target Language
              </label>
              <select
                value={targetLang}
                onChange={(e) => setTargetLang(e.target.value)}
                className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
              >
                {LANGUAGES.map((lang) => (
                  <option key={lang.code} value={lang.code}>
                    {lang.name} ({lang.code})
                  </option>
                ))}
              </select>
            </div>
          </div>

          {sourceLang === targetLang && (
            <p className="text-xs text-amber-500 dark:text-amber-400">
              Source and target language must be different
            </p>
          )}

          {/* Project folder */}
          <div>
            <label className="block text-sm font-medium text-surface-900 dark:text-surface-100 mb-1">
              Project Folder
            </label>
            <div className="flex gap-2">
              <input
                type="text"
                value={path}
                onChange={(e) => setPath(e.target.value)}
                placeholder="Select a folder..."
                className="flex-1 px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
                readOnly
              />
              <button
                onClick={handleSelectPath}
                className="px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded hover:bg-surface-300 dark:hover:bg-surface-600 transition-colors"
              >
                <FolderIcon className="w-5 h-5 text-surface-700 dark:text-surface-300" />
              </button>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="flex justify-end gap-2 p-4 border-t border-surface-300 dark:border-surface-600">
          <button
            onClick={closeNewProjectModal}
            className="px-4 py-2 text-sm text-surface-700 dark:text-surface-300 hover:text-surface-900 dark:hover:text-surface-100"
          >
            Cancel
          </button>
          <button
            onClick={handleCreate}
            disabled={!isValid || isLoading}
            className="px-4 py-2 text-sm bg-primary dark:bg-primary-300 text-white rounded hover:opacity-90 disabled:opacity-50"
          >
            {isLoading ? 'Creating...' : 'Create Project'}
          </button>
        </div>
      </div>
    </div>
  );
}
