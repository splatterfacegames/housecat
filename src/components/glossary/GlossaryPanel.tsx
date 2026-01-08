/**
 * Glossary Panel Component
 * 
 * Google Blue styled terminology management.
 * Supports both light and dark modes.
 */

import { useState, useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { glossaryApi } from '../../lib/api';
import type { GlossaryEntry } from '../../types';

// MUI Icons
import MenuBookOutlinedIcon from '@mui/icons-material/MenuBookOutlined';
import SearchOutlinedIcon from '@mui/icons-material/SearchOutlined';
import AddOutlinedIcon from '@mui/icons-material/AddOutlined';

export function GlossaryPanel() {
  const { currentSegment } = useEditorStore();
  const { currentProject } = useProjectStore();
  const { openAddGlossaryTermModal } = useUIStore();
  const [matchingTerms, setMatchingTerms] = useState<GlossaryEntry[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [searchResults, setSearchResults] = useState<GlossaryEntry[]>([]);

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
    <div className="h-full flex flex-col bg-surface dark:bg-surface-900">
      {/* Header */}
      <div className="p-4 border-b border-surface-400 dark:border-surface-600 bg-surface-100 dark:bg-surface-700">
        <div className="flex items-center justify-between mb-3">
          <span className="text-xs font-semibold text-surface-900 dark:text-surface-100 uppercase tracking-wide">
            Glossary
          </span>
          <div className="flex items-center gap-2">
            {matchingTerms.length > 0 && (
              <span className="px-2 py-0.5 text-[10px] bg-primary dark:bg-primary-300 text-white dark:text-primary-900 rounded-full font-semibold">
                {matchingTerms.length}
              </span>
            )}
            <button
              onClick={openAddGlossaryTermModal}
              className="p-1.5 rounded-full text-surface-700 dark:text-surface-400 hover:text-primary dark:hover:text-primary-300 hover:bg-primary-100 dark:hover:bg-primary-800 transition-colors"
              title="Add new term (Ctrl+Shift+G)"
            >
              <AddOutlinedIcon sx={{ fontSize: 18 }} />
            </button>
          </div>
        </div>
        
        {/* Search */}
        <div className="relative">
          <SearchOutlinedIcon sx={{ fontSize: 18 }} className="absolute left-3 top-1/2 -translate-y-1/2 text-surface-700 dark:text-surface-500" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && handleSearch()}
            placeholder="Search terms..."
            className="w-full pl-10 pr-4 py-2.5 bg-surface dark:bg-surface-800 border border-surface-400 dark:border-surface-600 rounded-full text-xs text-surface-900 dark:text-surface-100 focus:outline-none focus:border-primary dark:focus:border-primary-300 focus:ring-2 focus:ring-primary-100 dark:focus:ring-primary-800 transition-all"
          />
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto">
        {isLoading ? (
          <div className="flex items-center justify-center h-32 text-surface-700 dark:text-surface-500 text-xs">
            Loading...
          </div>
        ) : searchQuery && searchResults.length > 0 ? (
          <TermList terms={searchResults} title="Search Results" />
        ) : matchingTerms.length > 0 ? (
          <TermList terms={matchingTerms} title="Matched Terms" />
        ) : (
          <div className="flex flex-col items-center justify-center h-48 text-surface-700 dark:text-surface-500">
            <MenuBookOutlinedIcon sx={{ fontSize: 40, opacity: 0.3 }} className="mb-3" />
            <span className="text-sm">No terms found</span>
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
      <div className="px-4 py-2.5 text-[10px] font-bold text-surface-800 dark:text-surface-400 uppercase tracking-wider bg-surface-200 dark:bg-surface-700">
        {title}
      </div>
      <div className="divide-y divide-surface-300 dark:divide-surface-600">
        {terms.map((term) => (
          <div key={term.id} className="p-4 hover:bg-surface-100 dark:hover:bg-surface-800 transition-colors">
            <div className="flex items-baseline justify-between mb-2">
              <span className="text-sm font-medium text-surface-900 dark:text-surface-100">
                {term.source_term}
              </span>
              <span className={`text-[10px] px-2.5 py-0.5 rounded-full uppercase tracking-wide font-semibold ${
                term.status === 'approved'
                  ? 'bg-success-container dark:bg-success-dark/30 text-success dark:text-success-light'
                  : term.status === 'pending'
                  ? 'bg-warning-container dark:bg-warning-dark/30 text-warning-dark dark:text-warning-light'
                  : 'bg-surface-300 dark:bg-surface-600 text-surface-800 dark:text-surface-400'
              }`}>
                {term.status}
              </span>
            </div>
            
            <div className="flex items-center gap-2 text-sm text-primary dark:text-primary-300 font-medium pl-3 border-l-2 border-primary dark:border-primary-300 mb-1.5">
              {term.target_term}
            </div>
            
            {term.definition && (
              <div className="text-xs text-surface-800 dark:text-surface-400 mt-2 leading-relaxed">
                {term.definition}
              </div>
            )}
            
            {term.notes && (
              <div className="text-[10px] text-surface-700 dark:text-surface-500 mt-2 italic border-t border-surface-300 dark:border-surface-600 pt-2">
                Note: {term.notes}
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
