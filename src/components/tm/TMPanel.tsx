/**
 * TM Panel Component
 * 
 * Material Design 3 styled TM and Concordance search panel.
 * Features fuzzy diff highlighting for non-exact matches.
 */

import { useState, useMemo } from 'react';
import { useTmStore } from '../../stores/tmStore';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { generateFuzzyDiff } from '../../lib/diff';
import type { TmMatch, TranslationUnit } from '../../types';

// MUI Icons
import SearchOutlinedIcon from '@mui/icons-material/SearchOutlined';
import ContentPasteOutlinedIcon from '@mui/icons-material/ContentPasteOutlined';
import AutoAwesomeOutlinedIcon from '@mui/icons-material/AutoAwesomeOutlined';
import DiamondOutlinedIcon from '@mui/icons-material/DiamondOutlined';
import FolderOutlinedIcon from '@mui/icons-material/FolderOutlined';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';

export function TMPanel() {
  const [activeTab, setActiveTab] = useState<'matches' | 'concordance'>('matches');
  const [concordanceQuery, setConcordanceQuery] = useState('');
  
  const { currentMatches, concordanceResults, isSearching, concordanceSearch } = useTmStore();
  const { insertMatch } = useEditorStore();
  const { currentProject } = useProjectStore();

  const handleConcordanceSearch = () => {
    if (!currentProject || !concordanceQuery.trim()) return;
    
    const tmIds = currentProject.settings.tm_ids || [];
    concordanceSearch(
      concordanceQuery,
      currentProject.source_lang,
      currentProject.target_lang,
      tmIds
    );
  };

  return (
    <div className="h-full flex flex-col bg-[#FFFBFE] text-[#1D1B20]">
      {/* Tab header */}
      <div className="flex border-b border-[#CAC4D0] bg-[#F7F2FA] text-xs font-semibold uppercase tracking-wide">
        <button
          onClick={() => setActiveTab('matches')}
          className={`flex-1 px-4 py-3.5 transition-colors ${
            activeTab === 'matches'
              ? 'text-[#6750A4] border-b-2 border-[#6750A4] bg-[#FFFBFE]'
              : 'text-[#49454F] hover:text-[#1D1B20] hover:bg-[#E6E0E9]'
          }`}
        >
          Matches ({currentMatches.length})
        </button>
        <button
          onClick={() => setActiveTab('concordance')}
          className={`flex-1 px-4 py-3.5 transition-colors ${
            activeTab === 'concordance'
              ? 'text-[#6750A4] border-b-2 border-[#6750A4] bg-[#FFFBFE]'
              : 'text-[#49454F] hover:text-[#1D1B20] hover:bg-[#E6E0E9]'
          }`}
        >
          Concordance
        </button>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-hidden">
        {activeTab === 'matches' ? (
          <MatchList matches={currentMatches} onInsert={insertMatch} />
        ) : (
          <ConcordancePanel
            query={concordanceQuery}
            setQuery={setConcordanceQuery}
            results={concordanceResults}
            isSearching={isSearching}
            onSearch={handleConcordanceSearch}
          />
        )}
      </div>
    </div>
  );
}

interface MatchListProps {
  matches: TmMatch[];
  onInsert: (target: string) => void;
}

function MatchList({ matches, onInsert }: MatchListProps) {
  const { currentSegment } = useEditorStore();
  const currentSource = currentSegment?.source || '';

  // Compute diffs for all fuzzy matches that don't have server-provided diffs
  const matchesWithDiffs = useMemo(() => {
    return matches.map(match => {
      // Skip if already has diff or is exact match
      if (match.diff || match.match_percentage >= 100) {
        return match;
      }
      
      // Generate client-side diff for fuzzy matches
      const diffChunks = generateFuzzyDiff(currentSource, {
        source: match.tu.source,
        match_percentage: match.match_percentage,
      });
      
      if (diffChunks) {
        return {
          ...match,
          diff: {
            source_diff: diffChunks,
            target_suggestion: match.tu.target,
          },
        };
      }
      
      return match;
    });
  }, [matches, currentSource]);

  if (matchesWithDiffs.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center h-64 text-[#79747E] text-sm">
        <AutoAwesomeOutlinedIcon sx={{ fontSize: 32, opacity: 0.3 }} className="mb-3" />
        <p>No TM matches found</p>
      </div>
    );
  }

  return (
    <div className="h-full overflow-y-auto p-3 space-y-2">
      {matchesWithDiffs.map((match, index) => (
        <MatchCard 
          key={match.tu.id}
          match={match}
          index={index}
          onInsert={onInsert}
        />
      ))}
    </div>
  );
}

interface MatchCardProps {
  match: TmMatch;
  index: number;
  onInsert: (target: string) => void;
}

function MatchCard({ match, index, onInsert }: MatchCardProps) {
  return (
    <div
      className="group rounded-2xl border border-[#CAC4D0] bg-[#FFFBFE] hover:border-[#6750A4] hover:shadow-md transition-all overflow-hidden cursor-pointer"
      onClick={() => onInsert(match.tu.target)}
    >
      {/* Match header */}
      <div className="flex items-center justify-between px-4 py-2.5 bg-[#F7F2FA] border-b border-[#E6E0E9]">
        <div className="flex items-center gap-2">
          <span className="text-[10px] font-mono text-[#79747E] w-4">
            {index + 1}
          </span>
          <TmSourceIcon fromProjectTm={match.from_project_tm} matchType={match.match_type} />
          <MatchBadge type={match.match_type} percentage={match.match_percentage} />
          {match.tu.metadata.project && (
            <span className="text-[10px] text-[#79747E] truncate max-w-[100px]" title={match.tu.metadata.project}>
              {match.tu.metadata.project}
            </span>
          )}
        </div>
        <button 
          className="text-[#49454F] hover:text-[#6750A4] opacity-0 group-hover:opacity-100 transition-opacity p-1 rounded-full hover:bg-[#E8DEF8]"
          title="Insert (Ctrl+Num)"
          onClick={(e) => {
            e.stopPropagation();
            onInsert(match.tu.target);
          }}
        >
          <ContentPasteOutlinedIcon sx={{ fontSize: 16 }} />
        </button>
      </div>

      <div className="p-4 text-sm">
        {/* Source with diff highlighting */}
        <div className="text-[#49454F] mb-2 leading-relaxed">
          {match.diff ? (
            <DiffDisplay chunks={match.diff.source_diff} />
          ) : (
            match.tu.source
          )}
        </div>

        {/* Target */}
        <div className="text-[#1D1B20] leading-relaxed pl-3 border-l-2 border-[#6750A4]">
          {match.tu.target}
        </div>
      </div>
    </div>
  );
}

function MatchBadge({ type, percentage }: { type: string; percentage: number }) {
  const getColor = () => {
    if (percentage >= 100 && type === 'context_102') return 'bg-[#0F5C0F]';
    if (percentage >= 100 && type === 'context_101') return 'bg-[#166616]';
    if (percentage >= 100) return 'bg-[#1E6F1E]';
    if (percentage >= 90) return 'bg-[#7D5700]';
    if (percentage >= 80) return 'bg-[#8B6914]';
    if (type === 'mt') return 'bg-[#6750A4]';
    return 'bg-[#B45309]';
  };

  const getLabel = () => {
    if (type === 'mt') return 'MT';
    if (type === 'context_102') return '102%';
    if (type === 'context_101') return '101%';
    return `${percentage}%`;
  };

  return (
    <span className={`px-2.5 py-0.5 text-[10px] font-bold text-white rounded-full ${getColor()}`}>
      {getLabel()}
    </span>
  );
}

/** TM Source Icon - indicates where the match came from */
function TmSourceIcon({ fromProjectTm, matchType }: { fromProjectTm: boolean | undefined; matchType: string }) {
  // MT matches get their own icon
  if (matchType === 'mt') {
    return (
      <span title="Machine Translation" className="text-[#6750A4]">
        <SmartToyOutlinedIcon sx={{ fontSize: 14 }} />
      </span>
    );
  }
  
  // Project TM (client work)
  if (fromProjectTm) {
    return (
      <span title="Project TM" className="text-[#E37400]">
        <FolderOutlinedIcon sx={{ fontSize: 14 }} />
      </span>
    );
  }
  
  // Master TM (your proprietary asset)
  return (
    <span title="Master TM" className="text-[#1E6F1E]">
      <DiamondOutlinedIcon sx={{ fontSize: 14 }} />
    </span>
  );
}

function DiffDisplay({ chunks }: { chunks: { text: string; type: string }[] }) {
  return (
    <>
      {chunks.map((chunk, index) => (
        <span
          key={index}
          className={
            chunk.type === 'added'
              ? 'bg-[#D3E8D3] text-[#1E6F1E] rounded px-0.5'
              : chunk.type === 'removed'
              ? 'bg-[#F9DEDC] text-[#B3261E] line-through decoration-[#B3261E] rounded px-0.5'
              : ''
          }
        >
          {chunk.text}
        </span>
      ))}
    </>
  );
}

interface ConcordancePanelProps {
  query: string;
  setQuery: (query: string) => void;
  results: TranslationUnit[];
  isSearching: boolean;
  onSearch: () => void;
}

function ConcordancePanel({
  query,
  setQuery,
  results,
  isSearching,
  onSearch,
}: ConcordancePanelProps) {
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      onSearch();
    }
  };

  return (
    <div className="h-full flex flex-col">
      {/* Search input */}
      <div className="p-3 border-b border-[#E6E0E9] bg-[#F7F2FA]">
        <div className="relative">
          <SearchOutlinedIcon sx={{ fontSize: 18 }} className="absolute left-3 top-1/2 -translate-y-1/2 text-[#79747E]" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Search TM..."
            className="w-full pl-10 pr-4 py-2.5 bg-[#FFFBFE] border border-[#CAC4D0] rounded-full text-sm focus:outline-none focus:border-[#6750A4] focus:ring-2 focus:ring-[#E8DEF8] transition-all"
          />
        </div>
      </div>

      {/* Results */}
      <div className="flex-1 overflow-y-auto p-3 space-y-2">
        {isSearching ? (
          <div className="flex items-center justify-center h-32 text-[#79747E] text-xs">
            Searching...
          </div>
        ) : results.length === 0 ? (
          <div className="flex items-center justify-center h-32 text-[#79747E] text-xs">
            {query ? 'No results found' : 'Enter a search term'}
          </div>
        ) : (
          results.map((tu) => (
            <div key={tu.id} className="p-4 rounded-2xl border border-[#CAC4D0] bg-[#FFFBFE] text-sm hover:shadow-md transition-shadow">
              <div className="text-[#49454F] mb-2">
                {highlightQuery(tu.source, query)}
              </div>
              <div className="text-[#1D1B20] pl-3 border-l-2 border-[#CAC4D0]">
                {highlightQuery(tu.target, query)}
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}

function highlightQuery(text: string, query: string): React.ReactNode {
  if (!query) return text;
  
  const regex = new RegExp(`(${escapeRegex(query)})`, 'gi');
  const parts = text.split(regex);
  
  return parts.map((part, index) =>
    part.toLowerCase() === query.toLowerCase() ? (
      <mark key={index} className="bg-[#E8DEF8] text-[#6750A4] rounded px-0.5 font-medium">
        {part}
      </mark>
    ) : (
      part
    )
  );
}

function escapeRegex(string: string): string {
  return string.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}
