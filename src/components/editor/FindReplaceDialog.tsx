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

import { useState, useCallback, useEffect } from 'react';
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

  return (
    <Modal
      isOpen={isOpen}
      onClose={handleClose}
      title={mode === 'find' ? 'Find in Project' : 'Find and Replace'}
      size="lg"
    >
      <div className="space-y-5">
        {/* Mode Toggle */}
        <div className="flex gap-2">
          <button
            onClick={() => setMode('find')}
            className={`flex items-center gap-2 px-4 py-2 text-sm rounded-lg transition-colors ${
              mode === 'find'
                ? 'bg-[var(--hc-primary)] text-[var(--hc-on-primary)]'
                : 'bg-[var(--hc-surface-container)] text-[var(--hc-on-surface-variant)] hover:bg-[var(--hc-surface-container-high)]'
            }`}
          >
            <SearchOutlinedIcon sx={{ fontSize: 18 }} />
            Find
          </button>
          <button
            onClick={() => setMode('replace')}
            className={`flex items-center gap-2 px-4 py-2 text-sm rounded-lg transition-colors ${
              mode === 'replace'
                ? 'bg-[var(--hc-primary)] text-[var(--hc-on-primary)]'
                : 'bg-[var(--hc-surface-container)] text-[var(--hc-on-surface-variant)] hover:bg-[var(--hc-surface-container-high)]'
            }`}
          >
            <FindReplaceOutlinedIcon sx={{ fontSize: 18 }} />
            Replace
          </button>
        </div>

        {/* Error */}
        {error && (
          <div className="p-3 bg-[var(--hc-error-container)] text-[var(--hc-on-error-container)] rounded-lg text-sm flex items-center gap-2">
            <WarningAmberOutlinedIcon sx={{ fontSize: 18 }} />
            {error}
          </div>
        )}

        {/* Search Fields */}
        <div className="space-y-3">
          <div>
            <label className="block text-sm font-medium text-[var(--hc-on-surface)] mb-1">
              Find
            </label>
            <input
              type="text"
              value={settings.find_text}
              onChange={(e) => updateSetting('find_text', e.target.value)}
              placeholder="Enter text to find..."
              className="w-full px-3 py-2 bg-[var(--hc-surface-container)] border border-[var(--hc-outline-variant)] rounded-lg text-sm text-[var(--hc-on-surface)] focus:outline-none focus:border-[var(--hc-primary)]"
              autoFocus
            />
          </div>

          {mode === 'replace' && (
            <div>
              <label className="block text-sm font-medium text-[var(--hc-on-surface)] mb-1">
                Replace with
              </label>
              <input
                type="text"
                value={settings.replace_text}
                onChange={(e) => updateSetting('replace_text', e.target.value)}
                placeholder="Enter replacement text..."
                className="w-full px-3 py-2 bg-[var(--hc-surface-container)] border border-[var(--hc-outline-variant)] rounded-lg text-sm text-[var(--hc-on-surface)] focus:outline-none focus:border-[var(--hc-primary)]"
              />
            </div>
          )}
        </div>

        {/* Options */}
        <div className="grid grid-cols-2 gap-3">
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.use_regex}
              onChange={(e) => updateSetting('use_regex', e.target.checked)}
              className="w-4 h-4 text-[var(--hc-primary)] rounded"
            />
            <span className="text-sm text-[var(--hc-on-surface)]">Regular expression</span>
          </label>

          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.case_sensitive}
              onChange={(e) => updateSetting('case_sensitive', e.target.checked)}
              className="w-4 h-4 text-[var(--hc-primary)] rounded"
            />
            <span className="text-sm text-[var(--hc-on-surface)]">Case sensitive</span>
          </label>

          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.search_in_source}
              onChange={(e) => updateSetting('search_in_source', e.target.checked)}
              className="w-4 h-4 text-[var(--hc-primary)] rounded"
            />
            <span className="text-sm text-[var(--hc-on-surface)]">Search in source</span>
          </label>

          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={settings.search_in_target}
              onChange={(e) => updateSetting('search_in_target', e.target.checked)}
              className="w-4 h-4 text-[var(--hc-primary)] rounded"
            />
            <span className="text-sm text-[var(--hc-on-surface)]">Search in target</span>
          </label>

          <label className="flex items-center gap-2 cursor-pointer col-span-2">
            <input
              type="checkbox"
              checked={settings.only_untranslated}
              onChange={(e) => updateSetting('only_untranslated', e.target.checked)}
              className="w-4 h-4 text-[var(--hc-primary)] rounded"
            />
            <span className="text-sm text-[var(--hc-on-surface)]">Only untranslated segments</span>
          </label>
        </div>

        {/* Results */}
        {(state === 'results' || state === 'done') && result && (
          <div className="border border-[var(--hc-outline-variant)] rounded-lg overflow-hidden">
            {/* Results Header */}
            <div className="px-4 py-2 bg-[var(--hc-surface-container)] border-b border-[var(--hc-outline-variant)] flex items-center justify-between">
              <span className="text-sm font-medium text-[var(--hc-on-surface)]">
                {state === 'done' ? (
                  <span className="flex items-center gap-2 text-[var(--hc-success)]">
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
                  className="flex items-center gap-1 px-2 py-1 text-sm text-[var(--hc-primary)] hover:bg-[var(--hc-primary-container)] rounded"
                >
                  <NavigateNextOutlinedIcon sx={{ fontSize: 16 }} />
                  Next
                </button>
              )}
            </div>

            {/* Match List */}
            {result.matches.length > 0 && state === 'results' && (
              <div className="max-h-48 overflow-y-auto">
                {result.matches.slice(0, 50).map((match, idx) => (
                  <button
                    key={`${match.segment_id}-${idx}`}
                    onClick={() => {
                      setSelectedMatch(idx);
                      goToMatch(match);
                    }}
                    className={`w-full px-4 py-2 text-left border-b border-[var(--hc-outline-variant)] last:border-b-0 hover:bg-[var(--hc-surface-container)] transition-colors ${
                      idx === selectedMatch ? 'bg-[var(--hc-primary-container)]' : ''
                    }`}
                  >
                    <div className="flex items-center gap-2 mb-1">
                      <span className="text-xs font-medium text-[var(--hc-primary)]">
                        #{match.segment_number + 1}
                      </span>
                      <span className="text-xs text-[var(--hc-on-surface-variant)] bg-[var(--hc-surface-container-high)] px-1.5 py-0.5 rounded">
                        {match.field}
                      </span>
                    </div>
                    <div className="text-sm text-[var(--hc-on-surface)]">
                      <span className="text-[var(--hc-on-surface-variant)]">{match.context_before}</span>
                      <span className="bg-[var(--hc-secondary-container)] text-[var(--hc-secondary)] px-1 rounded">
                        {match.match_text}
                      </span>
                      <span className="text-[var(--hc-on-surface-variant)]">{match.context_after}</span>
                    </div>
                  </button>
                ))}
                {result.matches.length > 50 && (
                  <div className="px-4 py-2 text-sm text-[var(--hc-on-surface-variant)] text-center">
                    Showing first 50 of {result.matches.length} matches
                  </div>
                )}
              </div>
            )}

            {result.matches.length === 0 && (
              <div className="px-4 py-8 text-center text-[var(--hc-on-surface-variant)]">
                No matches found
              </div>
            )}
          </div>
        )}

        {/* Searching State */}
        {state === 'searching' && (
          <div className="flex items-center justify-center py-8 text-[var(--hc-on-surface-variant)]">
            <RefreshOutlinedIcon sx={{ fontSize: 24 }} className="animate-spin mr-2" />
            Searching...
          </div>
        )}

        {/* Replacing State */}
        {state === 'replacing' && (
          <div className="flex items-center justify-center py-8 text-[var(--hc-on-surface-variant)]">
            <RefreshOutlinedIcon sx={{ fontSize: 24 }} className="animate-spin mr-2" />
            Replacing...
          </div>
        )}

        {/* Actions */}
        <div className="flex justify-end gap-3 pt-4 border-t border-[var(--hc-outline-variant)]">
          <button
            onClick={handleClose}
            className="px-4 py-2 text-sm text-[var(--hc-on-surface)] hover:bg-[var(--hc-surface-container)] rounded-lg transition-colors"
          >
            {state === 'done' ? 'Close' : 'Cancel'}
          </button>
          
          {state !== 'done' && (
            <>
              <button
                onClick={handleFind}
                disabled={!settings.find_text.trim() || state === 'searching'}
                className="flex items-center gap-2 px-4 py-2 text-sm bg-[var(--hc-surface-container)] text-[var(--hc-on-surface)] rounded-lg hover:bg-[var(--hc-surface-container-high)] transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
              >
                <SearchOutlinedIcon sx={{ fontSize: 18 }} />
                Find
              </button>
              
              {mode === 'replace' && (
                <button
                  onClick={handleReplace}
                  disabled={!settings.find_text.trim() || state === 'searching' || state === 'replacing'}
                  className="flex items-center gap-2 px-4 py-2 text-sm bg-[var(--hc-primary)] text-[var(--hc-on-primary)] rounded-lg hover:opacity-90 transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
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
