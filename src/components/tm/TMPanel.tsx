/**
 * TM Panel Component
 * 
 * Google Blue styled TM and Concordance search panel.
 * Features fuzzy diff highlighting for non-exact matches.
 * Supports both light and dark modes.
 */

import { useState, useMemo, useEffect, useRef } from 'react';
import { useTmStore } from '../../stores/tmStore';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { generateFuzzyDiff } from '../../lib/diff';
import type { TmMatch, TranslationUnit, TmSourceType } from '../../types';

// MUI Icons
import SearchOutlinedIcon from '@mui/icons-material/SearchOutlined';
import ContentPasteOutlinedIcon from '@mui/icons-material/ContentPasteOutlined';
import AutoAwesomeOutlinedIcon from '@mui/icons-material/AutoAwesomeOutlined';
import DiamondOutlinedIcon from '@mui/icons-material/DiamondOutlined';
import FolderOutlinedIcon from '@mui/icons-material/FolderOutlined';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import PersonOutlinedIcon from '@mui/icons-material/PersonOutlined';
import MenuBookOutlinedIcon from '@mui/icons-material/MenuBookOutlined';
import LinkOutlinedIcon from '@mui/icons-material/LinkOutlined';

export function TMPanel() {
  const [concordanceQuery, setConcordanceQuery] = useState('');
  const concordanceInputRef = useRef<HTMLInputElement>(null);
  
  const { currentMatches, concordanceResults, isSearching, concordanceSearch } = useTmStore();
  const { insertMatch } = useEditorStore();
  const { currentProject } = useProjectStore();
  const { tmPanelTab, setTmPanelTab } = useUIStore();
  
  // Focus concordance input when switching to concordance tab
  useEffect(() => {
    if (tmPanelTab === 'concordance') {
      setTimeout(() => concordanceInputRef.current?.focus(), 50);
    }
  }, [tmPanelTab]);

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
    <div className="h-full flex flex-col bg-surface dark:bg-surface-900 text-surface-900 dark:text-surface-100">
      {/* Tab header */}
      <div className="flex border-b border-surface-400 dark:border-surface-600 bg-surface-100 dark:bg-surface-700 text-xs font-semibold uppercase tracking-wide">
        <button
          onClick={() => setTmPanelTab('matches')}
          className={`flex-1 px-4 py-3.5 transition-colors ${
            tmPanelTab === 'matches'
              ? 'text-primary dark:text-primary-300 border-b-2 border-primary dark:border-primary-300 bg-surface dark:bg-surface-800'
              : 'text-surface-800 dark:text-surface-400 hover:text-surface-900 dark:hover:text-surface-200 hover:bg-surface-200 dark:hover:bg-surface-600'
          }`}
        >
          Matches ({currentMatches.length})
        </button>
        <button
          onClick={() => setTmPanelTab('concordance')}
          className={`flex-1 px-4 py-3.5 transition-colors ${
            tmPanelTab === 'concordance'
              ? 'text-primary dark:text-primary-300 border-b-2 border-primary dark:border-primary-300 bg-surface dark:bg-surface-800'
              : 'text-surface-800 dark:text-surface-400 hover:text-surface-900 dark:hover:text-surface-200 hover:bg-surface-200 dark:hover:bg-surface-600'
          }`}
        >
          Concordance
        </button>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-hidden">
        {tmPanelTab === 'matches' ? (
          <MatchList matches={currentMatches} onInsert={insertMatch} />
        ) : (
          <ConcordancePanel
            query={concordanceQuery}
            setQuery={setConcordanceQuery}
            results={concordanceResults}
            isSearching={isSearching}
            onSearch={handleConcordanceSearch}
            inputRef={concordanceInputRef}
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
      <div className="flex flex-col items-center justify-center h-64 text-surface-700 dark:text-surface-500 text-sm">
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
      className="group rounded-2xl border border-surface-400 dark:border-surface-600 bg-surface dark:bg-surface-800 hover:border-primary dark:hover:border-primary-300 hover:shadow-md transition-all overflow-hidden cursor-pointer"
      onClick={() => onInsert(match.tu.target)}
    >
      {/* Match header */}
      <div className="flex items-center justify-between px-4 py-2.5 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600">
        <div className="flex items-center gap-2">
          <span className="text-[10px] font-mono text-surface-700 dark:text-surface-500 w-4">
            {index + 1}
          </span>
          <TmSourceIcon tmSource={match.tm_source} fromProjectTm={match.from_project_tm} matchType={match.match_type} />
          <MatchBadge 
            type={match.match_type} 
            percentage={match.match_percentage} 
            originalPercentage={match.original_percentage}
            penalty={match.penalty_applied}
          />
          {match.tu.metadata.project && (
            <span className="text-[10px] text-surface-700 dark:text-surface-500 truncate max-w-[100px]" title={match.tu.metadata.project}>
              {match.tu.metadata.project}
            </span>
          )}
        </div>
        <button 
          className="text-surface-800 dark:text-surface-400 hover:text-primary dark:hover:text-primary-300 opacity-0 group-hover:opacity-100 transition-opacity p-1 rounded-full hover:bg-primary-100 dark:hover:bg-primary-800"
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
        <div className="text-surface-800 dark:text-surface-400 mb-2 leading-relaxed">
          {match.diff ? (
            <DiffDisplay chunks={match.diff.source_diff} />
          ) : (
            match.tu.source
          )}
        </div>

        {/* Target */}
        <div className="text-surface-900 dark:text-surface-100 leading-relaxed pl-3 border-l-2 border-primary dark:border-primary-300">
          {match.tu.target}
        </div>
      </div>
    </div>
  );
}

function MatchBadge({ type, percentage, originalPercentage, penalty }: { 
  type: string; 
  percentage: number;
  originalPercentage?: number | undefined;
  penalty?: number | undefined;
}) {
  const getColor = () => {
    if (percentage >= 100 && type === 'context_102') return 'bg-match-102';
    if (percentage >= 100 && type === 'context_101') return 'bg-match-101';
    if (percentage >= 100) return 'bg-match-100';
    if (percentage >= 90) return 'bg-secondary-dark';
    if (percentage >= 80) return 'bg-secondary-700';
    if (type === 'mt') return 'bg-match-mt';
    return 'bg-secondary-600';
  };

  const getLabel = () => {
    if (type === 'mt') return 'MT';
    if (type === 'context_102') return '102%';
    if (type === 'context_101') return '101%';
    return `${percentage}%`;
  };

  const isContextMatch = type === 'context_101' || type === 'context_102';
  const hasPenalty = penalty && penalty > 0 && originalPercentage;

  const tooltip = hasPenalty 
    ? `Original: ${originalPercentage}%, Penalty: -${penalty}%`
    : isContextMatch 
    ? `Context match: ${type === 'context_102' ? 'before + after' : 'before only'}` 
    : undefined;

  return (
    <span 
      className={`inline-flex items-center gap-1 px-2.5 py-0.5 text-[10px] font-bold text-white rounded-full ${getColor()}`}
      title={tooltip}
    >
      {isContextMatch && <LinkOutlinedIcon sx={{ fontSize: 10 }} />}
      {getLabel()}
      {hasPenalty && (
        <span className="opacity-70 text-[8px]">(-{penalty})</span>
      )}
    </span>
  );
}

/** TM Source Icon - indicates where the match came from */
function TmSourceIcon({ tmSource, fromProjectTm, matchType }: { 
  tmSource: TmSourceType | undefined; 
  fromProjectTm: boolean | undefined; 
  matchType: string;
}) {
  // Use explicit tm_source if available, otherwise fall back to legacy logic
  const source = tmSource ?? (matchType === 'mt' ? 'mt' : fromProjectTm ? 'project' : 'master');
  
  switch (source) {
    case 'mt':
      return (
        <span title="Machine Translation" className="text-match-mt">
          <SmartToyOutlinedIcon sx={{ fontSize: 14 }} />
        </span>
      );
    
    case 'client':
      return (
        <span title="Client TM (quarantined)" className="text-warning">
          <PersonOutlinedIcon sx={{ fontSize: 14 }} />
        </span>
      );
    
    case 'project':
      return (
        <span title="Project TM" className="text-secondary">
          <FolderOutlinedIcon sx={{ fontSize: 14 }} />
        </span>
      );
    
    case 'reference':
      return (
        <span title="Reference TM (read-only)" className="text-surface-600 dark:text-surface-400">
          <MenuBookOutlinedIcon sx={{ fontSize: 14 }} />
        </span>
      );
    
    case 'master':
    default:
      return (
        <span title="Master TM (your career corpus)" className="text-success">
          <DiamondOutlinedIcon sx={{ fontSize: 14 }} />
        </span>
      );
  }
}

function DiffDisplay({ chunks }: { chunks: { text: string; type: string }[] }) {
  return (
    <>
      {chunks.map((chunk, index) => (
        <span
          key={index}
          className={
            chunk.type === 'added'
              ? 'bg-success-container dark:bg-success-dark/30 text-success dark:text-success-light rounded px-0.5'
              : chunk.type === 'removed'
              ? 'bg-error-container dark:bg-error-dark/30 text-error dark:text-error-light line-through decoration-error dark:decoration-error-light rounded px-0.5'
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
  inputRef?: React.RefObject<HTMLInputElement | null>;
}

function ConcordancePanel({
  query,
  setQuery,
  results,
  isSearching,
  onSearch,
  inputRef,
}: ConcordancePanelProps) {
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      onSearch();
    }
  };

  return (
    <div className="h-full flex flex-col">
      {/* Search input */}
      <div className="p-3 border-b border-surface-300 dark:border-surface-600 bg-surface-100 dark:bg-surface-700">
        <div className="relative">
          <SearchOutlinedIcon sx={{ fontSize: 18 }} className="absolute left-3 top-1/2 -translate-y-1/2 text-surface-700 dark:text-surface-500" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Search TM..."
            className="w-full pl-10 pr-4 py-2.5 bg-surface dark:bg-surface-800 border border-surface-400 dark:border-surface-600 rounded-full text-sm focus:outline-none focus:border-primary dark:focus:border-primary-300 focus:ring-2 focus:ring-primary-100 dark:focus:ring-primary-800 transition-all"
          />
        </div>
      </div>

      {/* Results */}
      <div className="flex-1 overflow-y-auto p-3 space-y-2">
        {isSearching ? (
          <div className="flex items-center justify-center h-32 text-surface-700 dark:text-surface-500 text-xs">
            Searching...
          </div>
        ) : results.length === 0 ? (
          <div className="flex items-center justify-center h-32 text-surface-700 dark:text-surface-500 text-xs">
            {query ? 'No results found' : 'Enter a search term'}
          </div>
        ) : (
          results.map((tu) => (
            <div key={tu.id} className="p-4 rounded-2xl border border-surface-400 dark:border-surface-600 bg-surface dark:bg-surface-800 text-sm hover:shadow-md transition-shadow">
              <div className="text-surface-800 dark:text-surface-400 mb-2">
                {highlightQuery(tu.source, query)}
              </div>
              <div className="text-surface-900 dark:text-surface-100 pl-3 border-l-2 border-surface-400 dark:border-surface-600">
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
      <mark key={index} className="bg-primary-100 dark:bg-primary-800 text-primary dark:text-primary-300 rounded px-0.5 font-medium">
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
