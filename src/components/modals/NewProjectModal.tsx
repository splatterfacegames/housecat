/**
 * New Project Modal
 *
 * Clean Atlassian-style dialog for creating a new translation project.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import CloseIcon from '@mui/icons-material/Close';
import FolderOutlinedIcon from '@mui/icons-material/FolderOutlined';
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
    <div className="fixed inset-0 z-50 flex items-center justify-center">
      {/* Backdrop */}
      <div
        className="absolute inset-0"
        style={{ backgroundColor: 'rgba(9, 30, 66, 0.54)' }}
        onClick={closeNewProjectModal}
      />

      {/* Modal */}
      <div
        className="relative w-full max-w-md"
        style={{
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '3px',
          boxShadow: 'var(--hc-shadow-xl)',
        }}
      >
        {/* Header */}
        <div
          className="flex items-center justify-between px-6 py-4"
          style={{ borderBottom: '1px solid var(--hc-border)' }}
        >
          <h2
            className="text-lg font-semibold"
            style={{ color: 'var(--hc-text)' }}
          >
            Create project
          </h2>
          <button
            onClick={closeNewProjectModal}
            className="icon-btn"
          >
            <CloseIcon sx={{ fontSize: 20 }} />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 space-y-5">
          {/* Error message */}
          {error && (
            <div
              className="p-3 rounded text-sm"
              style={{
                backgroundColor: 'var(--hc-danger-subtle)',
                color: 'var(--hc-red-700)',
                border: '1px solid var(--hc-red-400)',
              }}
            >
              {error}
            </div>
          )}

          {/* Project name */}
          <div>
            <label className="label">Project Name</label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="My Translation Project"
              className="input"
              autoFocus
            />
          </div>

          {/* Language pair */}
          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="label">Source Language</label>
              <select
                value={sourceLang}
                onChange={(e) => setSourceLang(e.target.value)}
                className="input select"
              >
                {LANGUAGES.map((lang) => (
                  <option key={lang.code} value={lang.code}>
                    {lang.name} ({lang.code})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="label">Target Language</label>
              <select
                value={targetLang}
                onChange={(e) => setTargetLang(e.target.value)}
                className="input select"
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
            <p
              className="text-xs"
              style={{ color: 'var(--hc-warning)' }}
            >
              Source and target language must be different
            </p>
          )}

          {/* Project folder */}
          <div>
            <label className="label">Project Folder</label>
            <div className="flex gap-2">
              <input
                type="text"
                value={path}
                placeholder="Select a folder..."
                className="input flex-1"
                readOnly
              />
              <button
                onClick={handleSelectPath}
                className="btn btn-secondary"
                title="Browse folders"
              >
                <FolderOutlinedIcon sx={{ fontSize: 20 }} />
              </button>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div
          className="flex justify-end gap-2 px-6 py-4"
          style={{
            borderTop: '1px solid var(--hc-border)',
            backgroundColor: 'var(--hc-n10)',
          }}
        >
          <button
            onClick={closeNewProjectModal}
            className="btn btn-subtle"
          >
            Cancel
          </button>
          <button
            onClick={handleCreate}
            disabled={!isValid || isLoading}
            className="btn btn-primary"
          >
            {isLoading ? 'Creating...' : 'Create project'}
          </button>
        </div>
      </div>
    </div>
  );
}
