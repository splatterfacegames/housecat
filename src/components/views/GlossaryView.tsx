/**
 * Glossary Management View
 * 
 * Full-page view for managing glossaries.
 */

import { useState } from 'react';
import { useUIStore } from '../../stores/uiStore';
import {
  PlusIcon,
  MagnifyingGlassIcon,
} from '@heroicons/react/24/outline';

export function GlossaryView() {
  const { openNewGlossaryModal } = useUIStore();
  const [searchQuery, setSearchQuery] = useState('');

  // TODO: Implement glossary store and load glossaries

  return (
    <div className="h-full flex">
      {/* Glossary List */}
      <div className="w-80 border-r border-[var(--border-color)] flex flex-col">
        {/* Header */}
        <div className="p-4 border-b border-[var(--border-color)]">
          <div className="flex items-center justify-between mb-3">
            <h2 className="text-lg font-medium text-[var(--text-primary)]">
              Glossaries
            </h2>
            <button
              onClick={openNewGlossaryModal}
              className="p-2 rounded hover:bg-[var(--bg-hover)] text-[var(--accent-primary)]"
              title="Create new glossary"
            >
              <PlusIcon className="w-5 h-5" />
            </button>
          </div>

          {/* Search */}
          <div className="relative">
            <MagnifyingGlassIcon className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-[var(--text-muted)]" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search glossaries..."
              className="w-full pl-9 pr-3 py-2 bg-[var(--bg-tertiary)] border border-[var(--border-color)] rounded text-sm focus:outline-none focus:border-[var(--accent-primary)]"
            />
          </div>
        </div>

        {/* Glossary List */}
        <div className="flex-1 overflow-y-auto p-2">
          <div className="text-center text-[var(--text-muted)] py-8">
            <p>No glossaries</p>
            <button
              onClick={openNewGlossaryModal}
              className="mt-2 text-[var(--accent-primary)] hover:underline text-sm"
            >
              Create one
            </button>
          </div>
        </div>
      </div>

      {/* Glossary Details */}
      <div className="flex-1 p-6 flex items-center justify-center text-[var(--text-muted)]">
        Select a glossary to view and edit entries
      </div>
    </div>
  );
}
