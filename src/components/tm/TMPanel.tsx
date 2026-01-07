/**
 * TM Panel Component
 * 
 * Displays TM matches and concordance search for the current segment.
 */

import { useState } from 'react';
import { useTmStore } from '../../stores/tmStore';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { MagnifyingGlassIcon } from '@heroicons/react/24/outline';
import type { TmMatch, TranslationUnit } from '../../types';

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
    <div className="h-full flex flex-col">
      {/* Tab header */}
      <div className="flex border-b border-[var(--border-color)]">
        <button
          onClick={() => setActiveTab('matches')}
          className={`flex-1 px-4 py-2 text-sm font-medium transition-colors ${
            activeTab === 'matches'
              ? 'text-[var(--accent-primary)] border-b-2 border-[var(--accent-primary)]'
              : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
          }`}
        >
          Matches ({currentMatches.length})
        </button>
        <button
          onClick={() => setActiveTab('concordance')}
          className={`flex-1 px-4 py-2 text-sm font-medium transition-colors ${
            activeTab === 'concordance'
              ? 'text-[var(--accent-primary)] border-b-2 border-[var(--accent-primary)]'
              : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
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
  if (matches.length === 0) {
    return (
      <div className="flex items-center justify-center h-32 text-[var(--text-muted)] text-sm">
        No matches found
      </div>
    );
  }

  return (
    <div className="h-full overflow-y-auto divide-y divide-[var(--border-color)]">
      {matches.map((match, index) => (
        <div
          key={match.tu.id}
          className="p-3 hover:bg-[var(--bg-hover)] cursor-pointer"
          onClick={() => onInsert(match.tu.target)}
        >
          {/* Match header */}
          <div className="flex items-center justify-between mb-2">
            <div className="flex items-center gap-2">
              <span className="text-xs text-[var(--text-muted)]">
                {index + 1}
              </span>
              <MatchBadge type={match.match_type} percentage={match.match_percentage} />
            </div>
            <span className="text-xs text-[var(--text-muted)]">
              Ctrl+{index + 1}
            </span>
          </div>

          {/* Source with diff */}
          <div className="text-sm text-[var(--text-secondary)] mb-2">
            {match.diff ? (
              <DiffDisplay chunks={match.diff.source_diff} />
            ) : (
              match.tu.source
            )}
          </div>

          {/* Target */}
          <div className="text-sm text-[var(--text-primary)]">
            {match.tu.target}
          </div>

          {/* Origin */}
          {match.tu.metadata.project && (
            <div className="text-xs text-[var(--text-muted)] mt-1">
              From: {match.tu.metadata.project}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}

function MatchBadge({ type, percentage }: { type: string; percentage: number }) {
  const getColor = () => {
    if (percentage >= 100 && type === 'context_102') return 'bg-[var(--match-102)]';
    if (percentage >= 100 && type === 'context_101') return 'bg-[var(--match-101)]';
    if (percentage >= 100) return 'bg-[var(--match-100)]';
    if (percentage >= 90) return 'bg-[var(--match-fuzzy-high)]';
    if (percentage >= 80) return 'bg-[var(--match-fuzzy-mid)]';
    if (type === 'mt') return 'bg-[var(--match-mt)]';
    return 'bg-[var(--match-fuzzy-low)]';
  };

  const getLabel = () => {
    if (type === 'context_102') return '102%';
    if (type === 'context_101') return '101%';
    return `${percentage}%`;
  };

  return (
    <span className={`px-2 py-0.5 text-xs text-white rounded ${getColor()}`}>
      {getLabel()}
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
              ? 'diff-added'
              : chunk.type === 'removed'
              ? 'diff-removed'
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
      <div className="p-3 border-b border-[var(--border-color)]">
        <div className="relative">
          <MagnifyingGlassIcon className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-[var(--text-muted)]" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Search in TM..."
            className="w-full pl-9 pr-3 py-2 bg-[var(--bg-tertiary)] border border-[var(--border-color)] rounded text-sm focus:outline-none focus:border-[var(--accent-primary)]"
          />
        </div>
      </div>

      {/* Results */}
      <div className="flex-1 overflow-y-auto">
        {isSearching ? (
          <div className="flex items-center justify-center h-32 text-[var(--text-muted)] text-sm">
            Searching...
          </div>
        ) : results.length === 0 ? (
          <div className="flex items-center justify-center h-32 text-[var(--text-muted)] text-sm">
            {query ? 'No results found' : 'Enter a search term'}
          </div>
        ) : (
          <div className="divide-y divide-[var(--border-color)]">
            {results.map((tu) => (
              <div key={tu.id} className="p-3">
                <div className="text-sm text-[var(--text-secondary)] mb-1">
                  {highlightQuery(tu.source, query)}
                </div>
                <div className="text-sm text-[var(--text-primary)]">
                  {highlightQuery(tu.target, query)}
                </div>
              </div>
            ))}
          </div>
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
      <mark key={index} className="bg-yellow-500 bg-opacity-30 text-inherit">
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
