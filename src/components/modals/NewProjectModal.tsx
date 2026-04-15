/**
 * New Project Modal
 *
 * Dialog for creating a new translation project (Web version).
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { XMarkIcon } from '@heroicons/react/24/outline';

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

  const handleCreate = async () => {
    if (!name.trim()) return;

    try {
      await createProject(name, sourceLang, targetLang, '');
      closeNewProjectModal();
    } catch {
      // Error is handled by the store
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      closeNewProjectModal();
    } else if (e.key === 'Enter' && isValid && !isLoading) {
      handleCreate();
    }
  };

  const isValid = name.trim() && sourceLang !== targetLang;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[#202124]/60 backdrop-blur-sm"
      onClick={(e) => e.target === e.currentTarget && closeNewProjectModal()}
      onKeyDown={handleKeyDown}
    >
      <div className="w-full max-w-md bg-white rounded-2xl shadow-2xl overflow-hidden mx-4">
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-[#E8EAED]">
          <h2 className="text-lg font-semibold text-[#202124]">
            New Project
          </h2>
          <button
            onClick={closeNewProjectModal}
            className="p-2 rounded-full hover:bg-[#F1F3F4] text-[#5F6368] transition-colors"
          >
            <XMarkIcon className="w-5 h-5" />
          </button>
        </div>

        {/* Content */}
        <div className="p-6 space-y-5">
          {/* Error message */}
          {error && (
            <div className="p-3 bg-red-50 border border-red-200 rounded-xl text-sm text-red-700">
              {error}
            </div>
          )}

          {/* Project name */}
          <div>
            <label className="block text-sm font-medium text-[#5F6368] mb-1.5">
              Project Name
            </label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="My Translation Project"
              className="w-full px-4 py-2.5 bg-[#F1F3F4] border border-[#DADCE0] rounded-xl text-sm text-[#202124] placeholder-[#80868B] focus:outline-none focus:border-[#1A73E8] focus:ring-2 focus:ring-[#D2E3FC] transition-all"
              autoFocus
            />
          </div>

          {/* Language pair */}
          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="block text-sm font-medium text-[#5F6368] mb-1.5">
                Source Language
              </label>
              <select
                value={sourceLang}
                onChange={(e) => setSourceLang(e.target.value)}
                className="w-full px-4 py-2.5 bg-[#F1F3F4] border border-[#DADCE0] rounded-xl text-sm text-[#202124] focus:outline-none focus:border-[#1A73E8] focus:ring-2 focus:ring-[#D2E3FC] transition-all cursor-pointer"
              >
                {LANGUAGES.map((lang) => (
                  <option key={lang.code} value={lang.code}>
                    {lang.name} ({lang.code})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="block text-sm font-medium text-[#5F6368] mb-1.5">
                Target Language
              </label>
              <select
                value={targetLang}
                onChange={(e) => setTargetLang(e.target.value)}
                className="w-full px-4 py-2.5 bg-[#F1F3F4] border border-[#DADCE0] rounded-xl text-sm text-[#202124] focus:outline-none focus:border-[#1A73E8] focus:ring-2 focus:ring-[#D2E3FC] transition-all cursor-pointer"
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
            <p className="text-xs text-amber-600">
              Source and target language must be different
            </p>
          )}
        </div>

        {/* Footer */}
        <div className="flex justify-end gap-3 px-6 py-4 border-t border-[#E8EAED] bg-[#F8F9FA]">
          <button
            onClick={closeNewProjectModal}
            className="px-5 py-2.5 text-sm font-medium text-[#5F6368] hover:text-[#202124] hover:bg-[#E8EAED] rounded-xl transition-all"
          >
            Cancel
          </button>
          <button
            onClick={handleCreate}
            disabled={!isValid || isLoading}
            className="px-5 py-2.5 text-sm font-medium bg-[#1A73E8] text-white rounded-xl hover:bg-[#1557B0] disabled:opacity-50 disabled:cursor-not-allowed transition-all"
          >
            {isLoading ? 'Creating...' : 'Create Project'}
          </button>
        </div>
      </div>
    </div>
  );
}
