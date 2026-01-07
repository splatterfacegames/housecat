/**
 * Glossary Panel Component
 * 
 * Material Design 3 styled terminology management.
 */

import { useState, useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { glossaryApi } from '../../lib/api';
import type { GlossaryEntry } from '../../types';

// MUI Icons
import MenuBookOutlinedIcon from '@mui/icons-material/MenuBookOutlined';
import SearchOutlinedIcon from '@mui/icons-material/SearchOutlined';

export function GlossaryPanel() {
  const { currentSegment } = useEditorStore();
  const { currentProject } = useProjectStore();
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
    <div className="h-full flex flex-col bg-[#FFFBFE]">
      {/* Header */}
      <div className="p-4 border-b border-[#CAC4D0] bg-[#F7F2FA]">
        <div className="flex items-center justify-between mb-3">
          <span className="text-xs font-semibold text-[#1D1B20] uppercase tracking-wide">
            Glossary
          </span>
          {matchingTerms.length > 0 && (
            <span className="px-2 py-0.5 text-[10px] bg-[#6750A4] text-white rounded-full font-semibold">
              {matchingTerms.length}
            </span>
          )}
        </div>
        
        {/* Search */}
        <div className="relative">
          <SearchOutlinedIcon sx={{ fontSize: 18 }} className="absolute left-3 top-1/2 -translate-y-1/2 text-[#79747E]" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && handleSearch()}
            placeholder="Search terms..."
            className="w-full pl-10 pr-4 py-2.5 bg-[#FFFBFE] border border-[#CAC4D0] rounded-full text-xs text-[#1D1B20] focus:outline-none focus:border-[#6750A4] focus:ring-2 focus:ring-[#E8DEF8] transition-all"
          />
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto">
        {isLoading ? (
          <div className="flex items-center justify-center h-32 text-[#79747E] text-xs">
            Loading...
          </div>
        ) : searchQuery && searchResults.length > 0 ? (
          <TermList terms={searchResults} title="Search Results" />
        ) : matchingTerms.length > 0 ? (
          <TermList terms={matchingTerms} title="Matched Terms" />
        ) : (
          <div className="flex flex-col items-center justify-center h-48 text-[#79747E]">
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
      <div className="px-4 py-2.5 text-[10px] font-bold text-[#49454F] uppercase tracking-wider bg-[#F3EDF7]">
        {title}
      </div>
      <div className="divide-y divide-[#E6E0E9]">
        {terms.map((term) => (
          <div key={term.id} className="p-4 hover:bg-[#F7F2FA] transition-colors">
            <div className="flex items-baseline justify-between mb-2">
              <span className="text-sm font-medium text-[#1D1B20]">
                {term.source_term}
              </span>
              <span className={`text-[10px] px-2.5 py-0.5 rounded-full uppercase tracking-wide font-semibold ${
                term.status === 'approved'
                  ? 'bg-[#D3E8D3] text-[#1E6F1E]'
                  : term.status === 'pending'
                  ? 'bg-[#FEE9C2] text-[#7D5700]'
                  : 'bg-[#E6E0E9] text-[#49454F]'
              }`}>
                {term.status}
              </span>
            </div>
            
            <div className="flex items-center gap-2 text-sm text-[#6750A4] font-medium pl-3 border-l-2 border-[#6750A4] mb-1.5">
              {term.target_term}
            </div>
            
            {term.definition && (
              <div className="text-xs text-[#49454F] mt-2 leading-relaxed">
                {term.definition}
              </div>
            )}
            
            {term.notes && (
              <div className="text-[10px] text-[#79747E] mt-2 italic border-t border-[#E6E0E9] pt-2">
                Note: {term.notes}
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
