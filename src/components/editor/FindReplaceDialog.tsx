/**
 * Find and Replace Dialog
 *
 * Project-wide find and replace functionality with:
 * - Plain text and regex search
 * - Case sensitivity options
 * - Source/target field selection
 * - Preview before replacing
 * - Match highlighting
 */

import { useState, useCallback, useEffect, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { Button } from '../ui/Button';
import { Input } from '../ui/Input';
import { Checkbox } from '../ui/Checkbox';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { segmentApi } from '../../lib/api';
import type { FindReplaceSettings, FindMatch, FindReplaceResult } from '../../types';

// Icons
import {
  Search as SearchOutlinedIcon,
  Replace as FindReplaceOutlinedIcon,
  RefreshCw as RefreshOutlinedIcon,
  CircleCheck as CheckCircleOutlineIcon,
  TriangleAlert as WarningAmberOutlinedIcon,
  ChevronRight as NavigateNextOutlinedIcon,
} from 'lucide-react';

interface FindReplaceDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

const DEFAULT_SETTINGS: FindReplaceSettings = {
  find_text: '',
  replace_text: '',
  use_regex: false,
  case_sensitive: false,
  search_in_source: false,
  search_in_target: true,
  only_untranslated: false,
  preview_only: true,
};

type DialogMode = 'find' | 'replace';
type DialogState = 'idle' | 'searching' | 'results' | 'replacing' | 'done';

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '20px',
};

const modeToggleStyle: CSSProperties = {
  display: 'flex',
  gap: '8px',
};

const errorContainerStyle: CSSProperties = {
  padding: '12px',
  backgroundColor: 'var(--hc-error-bg)',
  color: 'var(--hc-error)',
  borderRadius: '8px',
  fontSize: '14px',
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const fieldsContainerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '12px',
};

const optionsGridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: '12px',
};

const resultsContainerStyle: CSSProperties = {
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  overflow: 'hidden',
};

const resultsHeaderStyle: CSSProperties = {
  padding: '8px 16px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderBottom: '1px solid var(--hc-border)',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
};

const resultsHeaderTextStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const successTextStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  color: 'var(--hc-success)',
};

const matchListStyle: CSSProperties = {
  maxHeight: '192px',
  overflowY: 'auto',
};

const matchItemStyle: CSSProperties = {
  width: '100%',
  padding: '8px 16px',
  textAlign: 'left',
  borderBottom: '1px solid var(--hc-border)',
  backgroundColor: 'transparent',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const matchItemActiveStyle: CSSProperties = {
  ...matchItemStyle,
  backgroundColor: 'var(--hc-primary-subtle)',
};

const matchHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  marginBottom: '4px',
};

const matchSegmentStyle: CSSProperties = {
  fontSize: '12px',
  fontWeight: 500,
  color: 'var(--hc-primary)',
};

const matchFieldBadgeStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  backgroundColor: 'var(--hc-bg-hover)',
  padding: '2px 6px',
  borderRadius: '4px',
};

const matchTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
};

const matchContextStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
};

const matchHighlightStyle: CSSProperties = {
  backgroundColor: 'var(--hc-secondary-subtle)',
  color: 'var(--hc-secondary)',
  padding: '0 4px',
  borderRadius: '4px',
};

const matchMoreStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
  textAlign: 'center',
};

const noMatchesStyle: CSSProperties = {
  padding: '32px 16px',
  textAlign: 'center',
  color: 'var(--hc-text-muted)',
};

const loadingStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  padding: '32px',
  color: 'var(--hc-text-muted)',
};

const spinnerStyle: CSSProperties = {
  animation: 'spin 1s linear infinite',
  marginRight: '8px',
};

const actionsContainerStyle: CSSProperties = {
  display: 'flex',
  justifyContent: 'flex-end',
  gap: '12px',
  paddingTop: '16px',
  borderTop: '1px solid var(--hc-border)',
};

export function FindReplaceDialog({ isOpen, onClose }: FindReplaceDialogProps) {
  const { currentProject } = useProjectStore();
  const { selectSegmentById } = useEditorStore();

  const [mode, setMode] = useState<DialogMode>('find');
  const [state, setState] = useState<DialogState>('idle');
  const [settings, setSettings] = useState<FindReplaceSettings>(DEFAULT_SETTINGS);
  const [result, setResult] = useState<FindReplaceResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selectedMatch, setSelectedMatch] = useState<number>(0);

  // Reset on open
  useEffect(() => {
    if (isOpen) {
      setState('idle');
      setResult(null);
      setError(null);
      setSelectedMatch(0);
    }
  }, [isOpen]);

  const updateSetting = useCallback(<K extends keyof FindReplaceSettings>(
    key: K,
    value: FindReplaceSettings[K]
  ) => {
    setSettings(prev => ({ ...prev, [key]: value }));
  }, []);

  const handleFind = useCallback(async () => {
    if (!currentProject || !settings.find_text.trim()) return;

    setState('searching');
    setError(null);

    try {
      const result = await segmentApi.findInProject(currentProject.id, settings);
      setResult(result);
      setState('results');
      setSelectedMatch(0);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Search failed');
      setState('idle');
    }
  }, [currentProject, settings]);

  const handleReplace = useCallback(async () => {
    if (!currentProject || !settings.find_text.trim()) return;

    setState('replacing');
    setError(null);

    try {
      const result = await segmentApi.replaceInProject(currentProject.id, settings);
      setResult(result);
      setState('done');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Replace failed');
      setState('results');
    }
  }, [currentProject, settings]);

  const goToMatch = useCallback((match: FindMatch) => {
    selectSegmentById(match.segment_id);
  }, [selectSegmentById]);

  const nextMatch = useCallback(() => {
    if (result && result.matches.length > 0) {
      const next = (selectedMatch + 1) % result.matches.length;
      setSelectedMatch(next);
      const match = result.matches[next];
      if (match) {
        goToMatch(match);
      }
    }
  }, [result, selectedMatch, goToMatch]);

  const handleClose = useCallback(() => {
    setState('idle');
    setResult(null);
    setError(null);
    onClose();
  }, [onClose]);

  const isDisabled = !settings.find_text.trim() || state === 'searching';

  return (
    <Modal
      isOpen={isOpen}
      onClose={handleClose}
      title={mode === 'find' ? 'Find in Project' : 'Find and Replace'}
      size="lg"
    >
      <div style={containerStyle}>
        {/* Mode Toggle */}
        <div style={modeToggleStyle}>
          <Button variant={mode === "find" ? "primary" : "secondary"} aria-pressed={mode === "find"}
            onClick={() => setMode('find')}
          >
            <SearchOutlinedIcon aria-hidden="true" size={18} />
            Find
          </Button>
          <Button variant={mode === "replace" ? "primary" : "secondary"} aria-pressed={mode === "replace"}
            onClick={() => setMode('replace')}
          >
            <FindReplaceOutlinedIcon aria-hidden="true" size={18} />
            Replace
          </Button>
        </div>

        {/* Error */}
        {error && (
          <div style={errorContainerStyle}>
            <WarningAmberOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            {error}
          </div>
        )}

        {/* Search Fields */}
        <div style={fieldsContainerStyle}>
          <div>

            <Input fullWidth
              type="text"
              label="Find" value={settings.find_text}
              onChange={(e) => updateSetting('find_text', e.target.value)}
              placeholder="Enter text to find..."
              autoFocus
            />
          </div>

          {mode === 'replace' && (
            <div>

              <Input fullWidth
                type="text"
                label="Replace with" value={settings.replace_text}
                onChange={(e) => updateSetting('replace_text', e.target.value)}
                placeholder="Enter replacement text..."
                />
            </div>
          )}
        </div>

        {/* Options */}
        <div style={optionsGridStyle}>
          <Checkbox label="Regular expression" checked={settings.use_regex} onChange={e => updateSetting('use_regex', e.target.checked)} />

          <Checkbox label="Case sensitive" checked={settings.case_sensitive} onChange={e => updateSetting('case_sensitive', e.target.checked)} />

          <Checkbox label="Search in source" checked={settings.search_in_source} onChange={e => updateSetting('search_in_source', e.target.checked)} />

          <Checkbox label="Search in target" checked={settings.search_in_target} onChange={e => updateSetting('search_in_target', e.target.checked)} />

          <Checkbox label="Only untranslated segments" checked={settings.only_untranslated} onChange={e => updateSetting('only_untranslated', e.target.checked)} />
        </div>

        {/* Results */}
        {(state === 'results' || state === 'done') && result && (
          <div style={resultsContainerStyle}>
            {/* Results Header */}
            <div style={resultsHeaderStyle}>
              <span style={resultsHeaderTextStyle}>
                {state === 'done' ? (
                  <span style={successTextStyle}>
                    <CheckCircleOutlineIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                    Replaced {result.replaced_count} matches in {result.segments_affected} segments
                  </span>
                ) : (
                  `Found ${result.total_matches} matches in ${result.segments_affected} segments`
                )}
              </span>
              {state === 'results' && result.matches.length > 0 && (
                <Button variant="ghost"
                  onClick={nextMatch}
                >
                  <NavigateNextOutlinedIcon aria-hidden="true" size={16} />
                  Next
                </Button>
              )}
            </div>

            {/* Match List */}
            {result.matches.length > 0 && state === 'results' && (
              <div style={matchListStyle}>
                {result.matches.slice(0, 50).map((match, idx) => (
                  <FindMatchRow key={`${match.segment_id}-${idx}`} match={match} selected={idx === selectedMatch}
                    onSelect={() => { setSelectedMatch(idx); goToMatch(match); }} />
                ))}
                {result.matches.length > 50 && (
                  <div style={matchMoreStyle}>
                    Showing first 50 of {result.matches.length} matches
                  </div>
                )}
              </div>
            )}

            {result.matches.length === 0 && (
              <div style={noMatchesStyle}>
                No matches found
              </div>
            )}
          </div>
        )}

        {/* Searching State */}
        {state === 'searching' && (
          <div style={loadingStyle}>
            <RefreshOutlinedIcon aria-hidden="true" size={24} style={{ flexShrink: 0, ...spinnerStyle }} />
            Searching...
          </div>
        )}

        {/* Replacing State */}
        {state === 'replacing' && (
          <div style={loadingStyle}>
            <RefreshOutlinedIcon aria-hidden="true" size={24} style={{ flexShrink: 0, ...spinnerStyle }} />
            Replacing...
          </div>
        )}

        {/* Actions */}
        <div style={actionsContainerStyle}>
          <Button variant="secondary"
            onClick={handleClose}
          >
            {state === 'done' ? 'Close' : 'Cancel'}
          </Button>

          {state !== 'done' && (
            <>
              <Button variant="secondary"
                onClick={handleFind}
                disabled={isDisabled}
              >
                <SearchOutlinedIcon aria-hidden="true" size={18} />
                Find
              </Button>

              {mode === 'replace' && (
                <Button variant="primary"
                  onClick={handleReplace}
                  disabled={isDisabled || state === 'replacing'}
                >
                  <FindReplaceOutlinedIcon aria-hidden="true" size={18} />
                  Replace All
                </Button>
              )}
            </>
          )}
        </div>
      </div>
    </Modal>
  );
}

// A domain result row keeps its multiline match context and selection treatment.
function FindMatchRow({ match, selected, onSelect }: { match: FindMatch; selected: boolean; onSelect: () => void }) {
  return (
                  <button
                    onClick={onSelect}
                    style={selected ? matchItemActiveStyle : matchItemStyle}
                    onMouseEnter={(e) => {
                      if (!selected) {
                        e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                      }
                    }}
                    onMouseLeave={(e) => {
                      if (!selected) {
                        e.currentTarget.style.backgroundColor = 'transparent';
                      }
                    }}
                  >
                    <div style={matchHeaderStyle}>
                      <span style={{...matchSegmentStyle, fontFamily: 'monospace', fontSize: '11px'}}>
                        {Number.isFinite(match.segment_number) ? `#${match.segment_number + 1}` : match.segment_id.slice(0, 8)}
                      </span>
                      <span style={matchFieldBadgeStyle}>
                        {match.field}
                      </span>
                    </div>
                    <div style={matchTextStyle}>
                      <span style={matchContextStyle}>{match.context_before}</span>
                      <span style={matchHighlightStyle}>
                        {match.match_text}
                      </span>
                      <span style={matchContextStyle}>{match.context_after}</span>
                    </div>
                  </button>
  );
}

export default FindReplaceDialog;
