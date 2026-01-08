/**
 * TM Management View
 * 
 * Full-page view for managing translation memories.
 */

import { useEffect, useState } from 'react';
import { useTmStore } from '../../stores/tmStore';
import { useUIStore } from '../../stores/uiStore';
import type { TranslationMemory } from '../../types';
import {
  PlusIcon,
  TrashIcon,
  ArrowDownTrayIcon,
  ArrowUpTrayIcon,
  MagnifyingGlassIcon,
} from '@heroicons/react/24/outline';
import { TMImportModal } from '../tm/TMImportModal';

export function TMView() {
  const { tms, loadTms, deleteTm, isLoading } = useTmStore();
  const { openNewTmModal } = useUIStore();
  const [selectedTm, setSelectedTm] = useState<TranslationMemory | null>(null);
  const [searchQuery, setSearchQuery] = useState('');
  const [importModalOpen, setImportModalOpen] = useState(false);

  useEffect(() => {
    loadTms();
  }, [loadTms]);

  const filteredTms = tms.filter(
    (tm) =>
      tm.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
      tm.source_lang.toLowerCase().includes(searchQuery.toLowerCase()) ||
      tm.target_lang.toLowerCase().includes(searchQuery.toLowerCase())
  );

  const handleDelete = async (id: string) => {
    if (confirm('Are you sure you want to delete this translation memory?')) {
      await deleteTm(id);
      if (selectedTm?.id === id) {
        setSelectedTm(null);
      }
    }
  };

  return (
    <div className="h-full flex">
      {/* TM List */}
      <div className="w-80 border-r border-surface-300 dark:border-surface-600 flex flex-col">
        {/* Header */}
        <div className="p-4 border-b border-surface-300 dark:border-surface-600">
          <div className="flex items-center justify-between mb-3">
            <h2 className="text-lg font-medium text-surface-900 dark:text-surface-100">
              Translation Memories
            </h2>
            <button
              onClick={openNewTmModal}
              className="p-2 rounded hover:bg-surface-200 dark:hover:bg-surface-600 text-primary dark:text-primary-300"
              title="Create new TM"
            >
              <PlusIcon className="w-5 h-5" />
            </button>
          </div>

          {/* Search */}
          <div className="relative">
            <MagnifyingGlassIcon className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-surface-500 dark:text-surface-500" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search TMs..."
              className="w-full pl-9 pr-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300"
            />
          </div>
        </div>

        {/* TM List */}
        <div className="flex-1 overflow-y-auto p-2">
          {isLoading ? (
            <div className="flex items-center justify-center h-32 text-surface-500 dark:text-surface-500">
              Loading...
            </div>
          ) : filteredTms.length === 0 ? (
            <div className="text-center text-surface-500 dark:text-surface-500 py-8">
              <p>No translation memories</p>
              <button
                onClick={openNewTmModal}
                className="mt-2 text-primary dark:text-primary-300 hover:underline text-sm"
              >
                Create one
              </button>
            </div>
          ) : (
            <div className="space-y-1">
              {filteredTms.map((tm) => (
                <button
                  key={tm.id}
                  onClick={() => setSelectedTm(tm)}
                  className={`w-full text-left p-3 rounded transition-colors ${
                    selectedTm?.id === tm.id
                      ? 'bg-primary/20 dark:bg-primary-300/20 border border-primary dark:border-primary-300'
                      : 'hover:bg-surface-200 dark:hover:bg-surface-600 border border-transparent'
                  }`}
                >
                  <div className="flex items-center justify-between">
                    <span className="font-medium text-surface-900 dark:text-surface-100">
                      {tm.name}
                    </span>
                    <span className={`text-xs px-2 py-0.5 rounded ${
                      tm.tm_type === 'master'
                        ? 'bg-primary/20 dark:bg-primary-300/20 text-primary dark:text-primary-300'
                        : 'bg-green-500/20 dark:bg-green-400/20 text-green-600 dark:text-green-400'
                    }`}>
                      {tm.tm_type}
                    </span>
                  </div>
                  <div className="text-sm text-surface-700 dark:text-surface-300 mt-1">
                    {tm.source_lang} → {tm.target_lang}
                  </div>
                  <div className="text-xs text-surface-500 dark:text-surface-500 mt-1">
                    {tm.entry_count.toLocaleString()} entries
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* TM Details */}
      <div className="flex-1 p-6">
        {selectedTm ? (
          <div className="max-w-2xl">
            <div className="flex items-start justify-between mb-6">
              <div>
                <h1 className="text-2xl font-bold text-surface-900 dark:text-surface-100">
                  {selectedTm.name}
                </h1>
                <p className="text-surface-700 dark:text-surface-300 mt-1">
                  {selectedTm.source_lang} → {selectedTm.target_lang}
                </p>
              </div>

              <div className="flex gap-2">
                <button
                  onClick={() => setImportModalOpen(true)}
                  className="flex items-center gap-1.5 px-3 py-1.5 text-sm border border-surface-300 dark:border-surface-600 rounded hover:bg-surface-200 dark:hover:bg-surface-600"
                  title="Import TMX"
                >
                  <ArrowDownTrayIcon className="w-4 h-4" />
                  Import
                </button>
                <button
                  className="flex items-center gap-1.5 px-3 py-1.5 text-sm border border-surface-300 dark:border-surface-600 rounded hover:bg-surface-200 dark:hover:bg-surface-600"
                  title="Export TMX"
                >
                  <ArrowUpTrayIcon className="w-4 h-4" />
                  Export
                </button>
                <button
                  onClick={() => handleDelete(selectedTm.id)}
                  className="flex items-center gap-1.5 px-3 py-1.5 text-sm text-red-600 dark:text-red-400 border border-red-600 dark:border-red-400 rounded hover:bg-red-600/10 dark:hover:bg-red-400/10"
                >
                  <TrashIcon className="w-4 h-4" />
                  Delete
                </button>
              </div>
            </div>

            {/* Stats */}
            <div className="grid grid-cols-3 gap-4 mb-8">
              <div className="p-4 bg-surface-100 dark:bg-surface-700 rounded-lg">
                <div className="text-2xl font-bold text-surface-900 dark:text-surface-100">
                  {selectedTm.entry_count.toLocaleString()}
                </div>
                <div className="text-sm text-surface-700 dark:text-surface-300">
                  Translation Units
                </div>
              </div>
              <div className="p-4 bg-surface-100 dark:bg-surface-700 rounded-lg">
                <div className="text-2xl font-bold text-surface-900 dark:text-surface-100 capitalize">
                  {selectedTm.tm_type}
                </div>
                <div className="text-sm text-surface-700 dark:text-surface-300">
                  TM Type
                </div>
              </div>
              <div className="p-4 bg-surface-100 dark:bg-surface-700 rounded-lg">
                <div className="text-2xl font-bold text-surface-900 dark:text-surface-100">
                  {new Date(selectedTm.created_at).toLocaleDateString()}
                </div>
                <div className="text-sm text-surface-700 dark:text-surface-300">
                  Created
                </div>
              </div>
            </div>

            {/* Info */}
            <div className="bg-surface-100 dark:bg-surface-700 rounded-lg p-4">
              <h3 className="font-medium text-surface-900 dark:text-surface-100 mb-2">
                About {selectedTm.tm_type === 'master' ? 'Master' : 'Project'} TMs
              </h3>
              {selectedTm.tm_type === 'master' ? (
                <p className="text-sm text-surface-700 dark:text-surface-300">
                  Master TMs are your personal translation memories that are never shared with clients.
                  They accumulate your translations over time and help maintain consistency across all projects.
                </p>
              ) : (
                <p className="text-sm text-surface-700 dark:text-surface-300">
                  Project TMs are client-specific and can be exported when delivering work.
                  They only contain translations from the associated project or client.
                </p>
              )}
            </div>
          </div>
        ) : (
          <div className="h-full flex items-center justify-center text-surface-500 dark:text-surface-500">
            Select a translation memory to view details
          </div>
        )}
      </div>

      {/* Import Modal */}
      {selectedTm && (
        <TMImportModal
          isOpen={importModalOpen}
          onClose={() => setImportModalOpen(false)}
          tmId={selectedTm.id}
          tmName={selectedTm.name}
          onImportComplete={() => {
            loadTms(); // Refresh the TM list to show updated count
          }}
        />
      )}
    </div>
  );
}
