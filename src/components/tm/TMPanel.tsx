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
import { runEditorIntent } from '../../lib/editorCommands';
import type { TmMatch, TranslationUnit, TmSourceType } from '../../types';

// Icons
import {
  Search as SearchOutlinedIcon,
  ClipboardPaste as ContentPasteOutlinedIcon,
  Sparkles as AutoAwesomeOutlinedIcon,
  Diamond as DiamondOutlinedIcon,
  Folder as FolderOutlinedIcon,
  Bot as SmartToyOutlinedIcon,
  UserRound as PersonOutlinedIcon,
  BookOpen as MenuBookOutlinedIcon,
  Link as LinkOutlinedIcon,
  MicOff as VoiceOverOffOutlinedIcon,
  Speech as RecordVoiceOverOutlinedIcon,
} from 'lucide-react';

export function TMPanel() {
  const [concordanceQuery, setConcordanceQuery] = useState('');
  const concordanceInputRef = useRef<HTMLInputElement>(null);

  const { currentMatches, matchesContext, concordanceResults, isSearching, concordanceSearch } = useTmStore();
  const [insertError, setInsertError] = useState<string | null>(null);
  const { currentProject } = useProjectStore();
  const { tmPanelTab, setTmPanelTab } = useUIStore();

  const insertMatch = async (text: string) => {
    setInsertError(null);
    try {
      if (!matchesContext) throw new Error('Search again for the current segment before inserting a result.');
      await runEditorIntent({ type: 'insert-text', text }, matchesContext);
    } catch (error) {
      setInsertError(error instanceof Error ? error.message : 'Unable to insert this match.');
    }
  };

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
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      backgroundColor: 'var(--hc-bg-card)',
      color: 'var(--hc-text)',
    }}>
      {/* Tab header */}
      <div style={{
        display: 'flex',
        borderBottom: '1px solid var(--hc-border)',
        backgroundColor: 'var(--hc-bg-subtle)',
        fontSize: '12px',
        fontWeight: 600,
        textTransform: 'uppercase',
        letterSpacing: '0.05em',
      }}>
        <button
          onClick={() => setTmPanelTab('matches')}
          style={{
            flex: 1,
            padding: '14px 16px',
            transition: 'all 0.15s ease',
            border: 'none',
            cursor: 'pointer',
            backgroundColor: tmPanelTab === 'matches' ? 'var(--hc-bg-card)' : 'transparent',
            color: tmPanelTab === 'matches' ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
            borderBottom: tmPanelTab === 'matches' ? '2px solid var(--hc-primary)' : '2px solid transparent',
          }}
        >
          Matches ({currentMatches.length})
        </button>
        <button
          onClick={() => setTmPanelTab('concordance')}
          style={{
            flex: 1,
            padding: '14px 16px',
            transition: 'all 0.15s ease',
            border: 'none',
            cursor: 'pointer',
            backgroundColor: tmPanelTab === 'concordance' ? 'var(--hc-bg-card)' : 'transparent',
            color: tmPanelTab === 'concordance' ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
            borderBottom: tmPanelTab === 'concordance' ? '2px solid var(--hc-primary)' : '2px solid transparent',
          }}
        >
          Concordance
        </button>
      </div>

      {/* Content */}
      {insertError && <div role="alert" style={{ padding: '12px', color: 'var(--hc-error)' }}>{insertError}</div>}
      <div style={{ flex: 1, overflow: 'hidden' }}>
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
      <div style={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        height: '256px',
        color: 'var(--hc-text-subtle)',
        fontSize: '14px',
      }}>
        <AutoAwesomeOutlinedIcon aria-hidden="true" size={32} style={{ flexShrink: 0, opacity: 0.3, marginBottom: '12px' }} />
        <p>No TM matches found</p>
      </div>
    );
  }

  return (
    <div style={{
      height: '100%',
      overflowY: 'auto',
      padding: '12px',
      display: 'flex',
      flexDirection: 'column',
      gap: '8px',
    }}>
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
  const [isHovered, setIsHovered] = useState(false);

  const isOutOfVoice = match.match_type === 'exact_out_of_voice';
  const restingBorder = isOutOfVoice ? 'var(--hc-warning)' : 'var(--hc-border)';

  return (
    <div
      style={{
        borderRadius: '16px',
        border: `1px solid ${isHovered ? 'var(--hc-primary)' : restingBorder}`,
        backgroundColor: 'var(--hc-bg-card)',
        boxShadow: isHovered ? '0 4px 12px rgba(0,0,0,0.1)' : 'none',
        transition: 'all 0.15s ease',
        overflow: 'hidden',
        cursor: 'pointer',
      }}
      onClick={() => onInsert(match.tu.target)}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
    >
      {/* Match header */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        padding: '10px 16px',
        backgroundColor: 'var(--hc-bg-subtle)',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <span style={{
            fontSize: '10px',
            fontFamily: 'monospace',
            color: 'var(--hc-text-subtle)',
            width: '16px',
          }}>
            {index + 1}
          </span>
          <TmSourceIcon tmSource={match.tm_source} fromProjectTm={match.from_project_tm} matchType={match.match_type} />
          <MatchBadge
            type={match.match_type}
            percentage={match.match_percentage}
            originalPercentage={match.original_percentage}
            penalty={match.penalty_applied}
          />
          <VoiceScopeTag tu={match.tu} />
          {match.tu.metadata.filename && (
            <span style={{
              fontSize: '10px',
              color: 'var(--hc-text-subtle)',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
              maxWidth: '120px',
              fontFamily: 'monospace',
            }} title={`from: ${match.tu.metadata.filename}`}>
              {match.tu.metadata.filename}
            </span>
          )}
        </div>
        <button
          style={{
            color: 'var(--hc-text-subtle)',
            opacity: isHovered ? 1 : 0,
            transition: 'opacity 0.15s ease',
            padding: '4px',
            borderRadius: '50%',
            backgroundColor: 'transparent',
            border: 'none',
            cursor: 'pointer',
          }}
          title="Insert (Ctrl+Num)"
          onClick={(e) => {
            e.stopPropagation();
            onInsert(match.tu.target);
          }}
        >
          <ContentPasteOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
        </button>
      </div>

      <div style={{ padding: '16px', fontSize: '14px' }}>
        {/* Source with diff highlighting */}
        <div style={{
          color: 'var(--hc-text-subtle)',
          marginBottom: '8px',
          lineHeight: 1.6,
        }}>
          {match.diff ? (
            <DiffDisplay chunks={match.diff.source_diff} />
          ) : (
            match.tu.source
          )}
        </div>

        {/* Target */}
        <div style={{
          color: 'var(--hc-text)',
          lineHeight: 1.6,
          paddingLeft: '12px',
          borderLeft: '2px solid var(--hc-primary)',
        }}>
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
  // A 100% text match whose stored voice conflicts with this segment's
  // speaker/phase. Demoted, not dropped: the translator must still see that the
  // words match, so it stays in the list — but it must never read as a safe
  // 100%, and it must never auto-apply.
  const isOutOfVoice = type === 'exact_out_of_voice';

  const getColor = () => {
    // Fixed, because the badge always draws white text on it and the rest of
    // this scale is theme-independent too.
    if (isOutOfVoice) return '#c2410c';
    if (percentage >= 100 && type === 'context_102') return 'var(--hc-match-102)';
    if (percentage >= 100 && type === 'context_101') return 'var(--hc-match-101)';
    if (percentage >= 100) return 'var(--hc-match-100)';
    if (percentage >= 90) return 'var(--hc-secondary)';
    if (percentage >= 80) return 'var(--hc-secondary-700)';
    if (type === 'mt') return 'var(--hc-match-mt)';
    return 'var(--hc-secondary-600)';
  };

  const getLabel = () => {
    if (isOutOfVoice) return `${originalPercentage ?? 100}% — wrong phase`;
    if (type === 'mt') return 'MT';
    if (type === 'context_102') return '102%';
    if (type === 'context_101') return '101%';
    return `${percentage}%`;
  };

  const isContextMatch = type === 'context_101' || type === 'context_102';
  const hasPenalty = penalty && penalty > 0 && originalPercentage;

  const tooltip = isOutOfVoice
    ? `The source text matches exactly, but this translation was recorded in a different character or phase. ` +
      `Scored ${percentage}% instead of ${originalPercentage ?? 100}%${penalty ? ` (-${penalty})` : ''}; it will never auto-apply.`
    : hasPenalty
    ? `Original: ${originalPercentage}%, Penalty: -${penalty}%`
    : isContextMatch
    ? `Context match: ${type === 'context_102' ? 'before + after' : 'before only'}`
    : undefined;

  return (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: '4px',
        padding: '2px 10px',
        fontSize: '10px',
        fontWeight: 700,
        color: 'white',
        borderRadius: '9999px',
        backgroundColor: getColor(),
      }}
      title={tooltip}
    >
      {isContextMatch && <LinkOutlinedIcon aria-hidden="true" size={10} style={{ flexShrink: 0 }} />}
      {isOutOfVoice && <VoiceOverOffOutlinedIcon aria-hidden="true" size={10} style={{ flexShrink: 0 }} />}
      {getLabel()}
      {!isOutOfVoice && hasPenalty && (
        <span style={{ opacity: 0.7, fontSize: '8px' }}>(-{penalty})</span>
      )}
    </span>
  );
}

/**
 * The voice a stored translation unit was recorded in.
 *
 * Shown for any scoped TU, but it earns its place on an out-of-voice match:
 * it is the answer to "wrong phase — whose, then?".
 */
function VoiceScopeTag({ tu }: { tu: TranslationUnit }) {
  const characterKey = tu.voice_character_key;
  if (!characterKey) return null;

  const label = tu.voice_phase_key ? `${characterKey} / ${tu.voice_phase_key}` : characterKey;

  return (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: '3px',
        fontSize: '10px',
        fontFamily: 'var(--hc-font-mono)',
        color: 'var(--hc-text-subtle)',
        overflow: 'hidden',
        textOverflow: 'ellipsis',
        whiteSpace: 'nowrap',
        maxWidth: '160px',
      }}
      title={`Recorded in voice: ${label}`}
    >
      <RecordVoiceOverOutlinedIcon aria-hidden="true" size={11} style={{ flexShrink: 0 }} />
      {label}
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
        <span title="Machine Translation" style={{ color: 'var(--hc-match-mt)' }}>
          <SmartToyOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
        </span>
      );

    case 'client':
      return (
        <span title="Client TM (quarantined)" style={{ color: 'var(--hc-warning)' }}>
          <PersonOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
        </span>
      );

    case 'project':
      return (
        <span title="Project TM" style={{ color: 'var(--hc-secondary)' }}>
          <FolderOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
        </span>
      );

    case 'reference':
      return (
        <span title="Reference TM (read-only)" style={{ color: 'var(--hc-text-subtle)' }}>
          <MenuBookOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
        </span>
      );

    case 'master':
    default:
      return (
        <span title="Master TM (your career corpus)" style={{ color: 'var(--hc-success)' }}>
          <DiamondOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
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
          style={
            chunk.type === 'added'
              ? {
                  backgroundColor: 'var(--hc-success-container)',
                  color: 'var(--hc-success)',
                  borderRadius: '2px',
                  padding: '0 2px',
                }
              : chunk.type === 'removed'
              ? {
                  backgroundColor: 'var(--hc-error-container)',
                  color: 'var(--hc-error)',
                  textDecoration: 'line-through',
                  borderRadius: '2px',
                  padding: '0 2px',
                }
              : {}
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
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      {/* Search input */}
      <div style={{
        padding: '12px',
        borderBottom: '1px solid var(--hc-border)',
        backgroundColor: 'var(--hc-bg-subtle)',
      }}>
        <div style={{ position: 'relative' }}>
          <SearchOutlinedIcon aria-hidden="true"
            size={18} style={{ flexShrink: 0, position: 'absolute',
              left: '12px',
              top: '50%',
              transform: 'translateY(-50%)',
              color: 'var(--hc-text-subtle)', }}
          />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Search TM..."
            style={{
              width: '100%',
              paddingLeft: '40px',
              paddingRight: '16px',
              paddingTop: '10px',
              paddingBottom: '10px',
              backgroundColor: 'var(--hc-bg-card)',
              border: '1px solid var(--hc-border)',
              borderRadius: '9999px',
              fontSize: '14px',
              color: 'var(--hc-text)',
              outline: 'none',
            }}
          />
        </div>
      </div>

      {/* Results */}
      <div style={{
        flex: 1,
        overflowY: 'auto',
        padding: '12px',
        display: 'flex',
        flexDirection: 'column',
        gap: '8px',
      }}>
        {isSearching ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
            fontSize: '12px',
          }}>
            Searching...
          </div>
        ) : results.length === 0 ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
            fontSize: '12px',
          }}>
            {query ? 'No results found' : 'Enter a search term'}
          </div>
        ) : (
          results.map((tu) => (
            <div key={tu.id} style={{
              padding: '16px',
              borderRadius: '16px',
              border: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg-card)',
              fontSize: '14px',
              transition: 'box-shadow 0.15s ease',
            }}>
              {tu.metadata.filename && (
                <div style={{
                  fontSize: '10px',
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '8px',
                  fontFamily: 'monospace',
                }}>
                  from: {tu.metadata.filename}
                </div>
              )}
              <div style={{ color: 'var(--hc-text-subtle)', marginBottom: '8px' }}>
                {highlightQuery(tu.source, query)}
              </div>
              <div style={{
                color: 'var(--hc-text)',
                paddingLeft: '12px',
                borderLeft: '2px solid var(--hc-border)',
              }}>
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
      <mark key={index} style={{
        backgroundColor: 'var(--hc-primary-100)',
        color: 'var(--hc-primary)',
        borderRadius: '2px',
        padding: '0 2px',
        fontWeight: 500,
      }}>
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
