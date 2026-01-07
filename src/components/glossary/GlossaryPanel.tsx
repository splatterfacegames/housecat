/**
 * Glossary Panel Component
 * 
 * Displays matching glossary terms for the current segment.
 */

import { useState, useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { glossaryApi } from '../../lib/api';
import type { GlossaryEntry } from '../../types';
import { BookOpenIcon, MagnifyingGlassIcon } from '@heroicons/react/24/outline';

export function GlossaryPanel() {
  const { currentSegment } = useEditorStore();
  const { currentProject } = useProjectStore();
  const [matchingTerms, setMatchingTerms] = useState<GlossaryEntry[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [searchResults, setSearchResults] = useState<GlossaryEntry[]>([]);

  // Find matching terms when segment changes
  useEffect(() => {
    if (currentSegment && currentProject?.settings.glossary_ids?.length) {
      findMatchingTerms();
    } else {
      setMatchingTerms([]);
    }
  }, [currentSegment?.source, currentProject?.settings.glossary_ids]);

  const findMatchingTerms = async () => {
    if (!currentSegment || !currentProject?.settings.glossary_ids?.length) return;
    
    setIsLoading(true);
    try {
      const terms = await glossaryApi.findMatchingTerms(
        currentSegment.source,
        currentProject.settings.glossary_ids
      );
      setMatchingTerms(terms);
    } catch (error) {
      console.error('Failed to find matching terms:', error);
    } finally {
      setIsLoading(false);
    }
  };

  const handleSearch = async () => {
    if (!searchQuery.trim() || !currentProject?.settings.glossary_ids?.length) {
      setSearchResults([]);
      return;
    }

    try {
      const terms = await glossaryApi.findMatchingTerms(
        searchQuery,
        currentProject.settings.glossary_ids
      );
      setSearchResults(terms);
    } catch (error) {
      console.error('Search failed:', error);
    }
  };

  return (
    <div className="h-full flex flex-col">
      {/* Header */}
      <div className="p-3 border-b border-[var(--border-color)]">
        <div className="flex items-center justify-between mb-2">
          <span className="text-sm font-medium text-[var(--text-primary)]">
            Glossary
          </span>
          {matchingTerms.length > 0 && (
            <span className="px-2 py-0.5 text-xs bg-[var(--accent-primary)] bg-opacity-20 text-[var(--accent-primary)] rounded">
              {matchingTerms.length} terms
            </span>
          )}
        </div>
        
        {/* Search */}
        <div className="relative">
          <MagnifyingGlassIcon className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-[var(--text-muted)]" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && handleSearch()}
            placeholder="Search glossary..."
            className="w-full pl-9 pr-3 py-2 bg-[var(--bg-tertiary)] border border-[var(--border-color)] rounded text-sm focus:outline-none focus:border-[var(--accent-primary)]"
          />
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto">
        {isLoading ? (
          <div className="flex items-center justify-center h-32 text-[var(--text-muted)] text-sm">
            Loading...
          </div>
        ) : searchQuery && searchResults.length > 0 ? (
          <TermList terms={searchResults} title="Search Results" />
        ) : matchingTerms.length > 0 ? (
          <TermList terms={matchingTerms} title="Matching Terms" />
        ) : (
          <div className="flex flex-col items-center justify-center h-32 text-[var(--text-muted)]">
            <BookOpenIcon className="w-8 h-8 mb-2 opacity-50" />
            <span className="text-sm">No glossary terms found</span>
          </div>
        )}
      </div>
    </div>
  );
}

interface TermListProps {
  terms: GlossaryEntry[];
  title: string;
}

function TermList({ terms, title }: TermListProps) {
  return (
    <div>
      <div className="px-3 py-2 text-xs text-[var(--text-muted)] uppercase">
        {title}
      </div>
      <div className="divide-y divide-[var(--border-color)]">
        {terms.map((term) => (
          <div key={term.id} className="p-3 hover:bg-[var(--bg-hover)]">
            <div className="flex items-center justify-between">
              <span className="text-sm font-medium text-[var(--text-primary)]">
                {term.source_term}
              </span>
              <span className={`text-xs px-1.5 py-0.5 rounded ${
                term.status === 'approved'
                  ? 'bg-[var(--accent-success)] bg-opacity-20 text-[var(--accent-success)]'
                  : term.status === 'pending'
                  ? 'bg-[var(--accent-warning)] bg-opacity-20 text-[var(--accent-warning)]'
                  : 'bg-[var(--text-muted)] bg-opacity-20 text-[var(--text-muted)]'
              }`}>
                {term.status}
              </span>
            </div>
            <div className="text-sm text-[var(--accent-primary)] mt-1">
              → {term.target_term}
            </div>
            {term.definition && (
              <div className="text-xs text-[var(--text-secondary)] mt-1">
                {term.definition}
              </div>
            )}
            {term.notes && (
              <div className="text-xs text-[var(--text-muted)] mt-1 italic">
                {term.notes}
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
