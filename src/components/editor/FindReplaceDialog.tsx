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

import { useState, useCallback, useEffect, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { segmentApi } from '../../lib/api';
import type { FindReplaceSettings, FindMatch, FindReplaceResult } from '../../types';

// MUI Icons
import SearchOutlinedIcon from '@mui/icons-material/SearchOutlined';
import FindReplaceOutlinedIcon from '@mui/icons-material/FindReplaceOutlined';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import NavigateNextOutlinedIcon from '@mui/icons-material/NavigateNextOutlined';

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

const modeButtonStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  padding: '8px 16px',
  fontSize: '14px',
  borderRadius: '8px',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const modeButtonActiveStyle: CSSProperties = {
  ...modeButtonStyle,
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
};

const modeButtonInactiveStyle: CSSProperties = {
  ...modeButtonStyle,
  backgroundColor: 'var(--hc-bg-secondary)',
  color: 'var(--hc-text-muted)',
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

const fieldLabelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
  marginBottom: '4px',
};

const inputStyle: CSSProperties = {
  width: '100%',
  padding: '8px 12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  fontSize: '14px',
  color: 'var(--hc-text)',
  outline: 'none',
  boxSizing: 'border-box',
};

const optionsGridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: '12px',
};

const checkboxLabelStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  cursor: 'pointer',
};

const checkboxStyle: CSSProperties = {
  width: '16px',
  height: '16px',
  accentColor: 'var(--hc-primary)',
};

const checkboxTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
};

const checkboxLabelFullStyle: CSSProperties = {
  ...checkboxLabelStyle,
  gridColumn: '1 / -1',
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

const nextButtonStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '4px',
  padding: '4px 8px',
  fontSize: '14px',
  color: 'var(--hc-primary)',
  backgroundColor: 'transparent',
  border: 'none',
  borderRadius: '4px',
  cursor: 'pointer',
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

const cancelButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  color: 'var(--hc-text)',
  backgroundColor: 'transparent',
  border: 'none',
  borderRadius: '8px',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const findButtonStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  padding: '8px 16px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-secondary)',
  color: 'var(--hc-text)',
  border: 'none',
  borderRadius: '8px',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const replaceButtonStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  padding: '8px 16px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
  border: 'none',
  borderRadius: '8px',
  cursor: 'pointer',
  transition: 'opacity 0.15s',
};

const disabledStyle: CSSProperties = {
  opacity: 0.5,
  cursor: 'not-allowed',
};

export function FindReplaceDialog({ isOpen, onClose }: FindReplaceDialogProps) {
  const { currentProject, getProjectSessionToken } = useProjectStore();
  const { segments, selectionGeneration, selectSegmentById, awaitProjectMutations, reconcileProjectSegments } = useEditorStore();

  const [mode, setMode] = useState<DialogMode>('find');
  const [state, setState] = useState<DialogState>('idle');
  const [settings, setSettings] = useState<FindReplaceSettings>(DEFAULT_SETTINGS);
  const [result, setResult] = useState<FindReplaceResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selectedMatch, setSelectedMatch] = useState<number>(0);
  const [resultRevision, setResultRevision] = useState(0);
  const requestRef = useRef(0);

  const ownerForSegment = useCallback((segmentId: string) => {
    const candidates = segments.filter(segment =>
      segment.id === segmentId &&
      (!currentProject || segment.project_id === currentProject.id)
    );
    return candidates.length === 1
      ? { projectId: candidates[0]!.project_id, fileId: candidates[0]!.file_id }
      : null;
  }, [segments, currentProject]);

  // Reset on open
  useEffect(() => {
    requestRef.current += 1;
    if (isOpen) {
      setState('idle');
      setResult(null);
      setError(null);
      setSelectedMatch(0);
    }
  }, [isOpen, currentProject?.id]);

  const updateSetting = useCallback(<K extends keyof FindReplaceSettings>(
    key: K,
    value: FindReplaceSettings[K]
  ) => {
    requestRef.current += 1;
    setResult(null);
    setError(null);
    setSelectedMatch(0);
    setState('idle');
    setSettings(prev => ({ ...prev, [key]: value }));
  }, []);

  const handleFind = useCallback(async () => {
    if (!currentProject || !settings.find_text.trim()) return;

    const requestId = ++requestRef.current;
    setResult(null);
    setState('searching');
    setError(null);

    try {
      const result = await segmentApi.findInProject(currentProject.id, settings);
      if (requestId !== requestRef.current || useProjectStore.getState().currentProject?.id !== currentProject.id) return;
      setResult(result);
      setResultRevision(requestId);
      setState('results');
      setSelectedMatch(0);
    } catch (err) {
      if (requestId !== requestRef.current || useProjectStore.getState().currentProject?.id !== currentProject.id) return;
      setError(err instanceof Error ? err.message : 'Search failed');
      setState('idle');
    }
  }, [currentProject, settings]);

  const handleReplace = useCallback(async () => {
    if (!currentProject || !settings.find_text.trim()) return;

    const requestId = ++requestRef.current;
    const ownerProjectId = currentProject.id;
    const ownerSessionToken = typeof getProjectSessionToken === 'function' ? getProjectSessionToken() : 0;
    const ownerSelectionGeneration = selectionGeneration;
    setResult(null);
    setState('replacing');
    setError(null);

    try {
      // A replacement must follow any editor writes already in flight for
      // this project. Otherwise a stale save can reach the backend after the
      // durable Replace All and silently restore the old target.
      if (typeof awaitProjectMutations === 'function') await awaitProjectMutations(ownerProjectId);
      if (requestId !== requestRef.current || useProjectStore.getState().currentProject?.id !== ownerProjectId || getProjectSessionToken() !== ownerSessionToken || useEditorStore.getState().selectionGeneration !== ownerSelectionGeneration) return;
      const result = await segmentApi.replaceInProject(ownerProjectId, settings);
      if (requestId !== requestRef.current || useProjectStore.getState().currentProject?.id !== ownerProjectId || getProjectSessionToken() !== ownerSessionToken || useEditorStore.getState().selectionGeneration !== ownerSelectionGeneration) return;
      // Reconcile durable replacements into canonical editor rows while
      // preserving a newer live draft on the selected row. This avoids a
      // stale editor save reintroducing text that Replace All removed.
      if (typeof reconcileProjectSegments === 'function') {
        await reconcileProjectSegments(ownerProjectId, { selectionGeneration: ownerSelectionGeneration, sessionToken: ownerSessionToken });
      }
      if (requestId !== requestRef.current || useProjectStore.getState().currentProject?.id !== ownerProjectId || getProjectSessionToken() !== ownerSessionToken || useEditorStore.getState().selectionGeneration !== ownerSelectionGeneration) return;
      setResult(result);
      setResultRevision(requestId);
      setState('done');
    } catch (err) {
      if (requestId !== requestRef.current || useProjectStore.getState().currentProject?.id !== ownerProjectId || getProjectSessionToken() !== ownerSessionToken) return;
      setError(err instanceof Error ? err.message : 'Replace failed');
      setState('results');
    }
  }, [currentProject, settings, selectionGeneration, getProjectSessionToken, awaitProjectMutations, reconcileProjectSegments]);

  const goToMatch = useCallback((match: FindMatch) => {
    if (resultRevision !== requestRef.current) return;
    const owner = ownerForSegment(match.segment_id);
    if (owner) void selectSegmentById(match.segment_id, owner);
  }, [ownerForSegment, selectSegmentById, resultRevision]);

  const nextMatch = useCallback(() => {
    if (resultRevision === requestRef.current && result && result.matches.length > 0) {
      const next = (selectedMatch + 1) % result.matches.length;
      setSelectedMatch(next);
      const match = result.matches[next];
      if (match) {
        goToMatch(match);
      }
    }
  }, [result, resultRevision, selectedMatch, goToMatch]);

  const handleClose = useCallback(() => {
    requestRef.current += 1;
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
          <button
            onClick={() => { requestRef.current += 1; setResult(null); setState('idle'); setMode('find'); }}
            style={mode === 'find' ? modeButtonActiveStyle : modeButtonInactiveStyle}
            onMouseEnter={(e) => {
              if (mode !== 'find') {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
              }
            }}
            onMouseLeave={(e) => {
              if (mode !== 'find') {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
              }
            }}
          >
            <SearchOutlinedIcon sx={{ fontSize: 18 }} />
            Find
          </button>
          <button
            onClick={() => { requestRef.current += 1; setResult(null); setState('idle'); setMode('replace'); }}
            style={mode === 'replace' ? modeButtonActiveStyle : modeButtonInactiveStyle}
            onMouseEnter={(e) => {
              if (mode !== 'replace') {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
              }
            }}
            onMouseLeave={(e) => {
              if (mode !== 'replace') {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
              }
            }}
          >
            <FindReplaceOutlinedIcon sx={{ fontSize: 18 }} />
            Replace
          </button>
        </div>

        {/* Error */}
        {error && (
          <div style={errorContainerStyle}>
            <WarningAmberOutlinedIcon sx={{ fontSize: 18 }} />
            {error}
          </div>
        )}

        {/* Search Fields */}
        <div style={fieldsContainerStyle}>
          <div>
            <label style={fieldLabelStyle}>Find</label>
            <input
              type="text"
              value={settings.find_text}
              onChange={(e) => updateSetting('find_text', e.target.value)}
              placeholder="Enter text to find..."
              style={inputStyle}
              autoFocus
            />
          </div>

          {mode === 'replace' && (
            <div>
              <label style={fieldLabelStyle}>Replace with</label>
              <input
                type="text"
                value={settings.replace_text}
                onChange={(e) => updateSetting('replace_text', e.target.value)}
                placeholder="Enter replacement text..."
                style={inputStyle}
              />
            </div>
          )}
        </div>

        {/* Options */}
        <div style={optionsGridStyle}>
          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.use_regex}
              onChange={(e) => updateSetting('use_regex', e.target.checked)}
              style={checkboxStyle}
            />
            <span style={checkboxTextStyle}>Regular expression</span>
          </label>

          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.case_sensitive}
              onChange={(e) => updateSetting('case_sensitive', e.target.checked)}
              style={checkboxStyle}
            />
            <span style={checkboxTextStyle}>Case sensitive</span>
          </label>

          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.search_in_source}
              onChange={(e) => updateSetting('search_in_source', e.target.checked)}
              style={checkboxStyle}
            />
            <span style={checkboxTextStyle}>Search in source</span>
          </label>

          <label style={checkboxLabelStyle}>
            <input
              type="checkbox"
              checked={settings.search_in_target}
              onChange={(e) => updateSetting('search_in_target', e.target.checked)}
              style={checkboxStyle}
            />
            <span style={checkboxTextStyle}>Search in target</span>
          </label>

          <label style={checkboxLabelFullStyle}>
            <input
              type="checkbox"
              checked={settings.only_untranslated}
              onChange={(e) => updateSetting('only_untranslated', e.target.checked)}
              style={checkboxStyle}
            />
            <span style={checkboxTextStyle}>Only untranslated segments</span>
          </label>
        </div>

        {/* Results */}
        {(state === 'results' || state === 'done') && result && (
          <div style={resultsContainerStyle}>
            {/* Results Header */}
            <div style={resultsHeaderStyle}>
              <span style={resultsHeaderTextStyle}>
                {state === 'done' ? (
                  <span style={successTextStyle}>
                    <CheckCircleOutlineIcon sx={{ fontSize: 18 }} />
                    Replaced {result.replaced_count} matches in {result.segments_affected} segments
                  </span>
                ) : (
                  `Found ${result.total_matches} matches in ${result.segments_affected} segments`
                )}
              </span>
              {state === 'results' && result.matches.length > 0 && (
                <button
                  onClick={nextMatch}
                  style={nextButtonStyle}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.backgroundColor = 'var(--hc-primary-subtle)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.backgroundColor = 'transparent';
                  }}
                >
                  <NavigateNextOutlinedIcon sx={{ fontSize: 16 }} />
                  Next
                </button>
              )}
            </div>

            {/* Match List */}
            {result.matches.length > 0 && state === 'results' && (
              <div style={matchListStyle}>
                {result.matches.slice(0, 50).map((match, idx) => (
                  <button
                    key={`${match.segment_id}-${idx}`}
                    onClick={() => {
                      setSelectedMatch(idx);
                      goToMatch(match);
                    }}
                    style={idx === selectedMatch ? matchItemActiveStyle : matchItemStyle}
                    onMouseEnter={(e) => {
                      if (idx !== selectedMatch) {
                        e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                      }
                    }}
                    onMouseLeave={(e) => {
                      if (idx !== selectedMatch) {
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
            <RefreshOutlinedIcon sx={{ fontSize: 24 }} style={spinnerStyle} />
            Searching...
          </div>
        )}

        {/* Replacing State */}
        {state === 'replacing' && (
          <div style={loadingStyle}>
            <RefreshOutlinedIcon sx={{ fontSize: 24 }} style={spinnerStyle} />
            Replacing...
          </div>
        )}

        {/* Actions */}
        <div style={actionsContainerStyle}>
          <button
            onClick={handleClose}
            style={cancelButtonStyle}
            onMouseEnter={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = 'transparent';
            }}
          >
            {state === 'done' ? 'Close' : 'Cancel'}
          </button>

          {state !== 'done' && (
            <>
              <button
                onClick={handleFind}
                disabled={isDisabled}
                style={isDisabled ? { ...findButtonStyle, ...disabledStyle } : findButtonStyle}
                onMouseEnter={(e) => {
                  if (!isDisabled) {
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                  }
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
                }}
              >
                <SearchOutlinedIcon sx={{ fontSize: 18 }} />
                Find
              </button>

              {mode === 'replace' && (
                <button
                  onClick={handleReplace}
                  disabled={isDisabled || state === 'replacing'}
                  style={(isDisabled || state === 'replacing') ? { ...replaceButtonStyle, ...disabledStyle } : replaceButtonStyle}
                  onMouseEnter={(e) => {
                    if (!isDisabled && state !== 'replacing') {
                      e.currentTarget.style.opacity = '0.9';
                    }
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.opacity = (isDisabled || state === 'replacing') ? '0.5' : '1';
                  }}
                >
                  <FindReplaceOutlinedIcon sx={{ fontSize: 18 }} />
                  Replace All
                </button>
              )}
            </>
          )}
        </div>
      </div>
    </Modal>
  );
}

export default FindReplaceDialog;
