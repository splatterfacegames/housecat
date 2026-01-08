/**
 * Pre-Translation Dialog
 * 
 * Allows batch application of TM matches and optionally MT to untranslated segments.
 * Features:
 * - Configurable TM threshold
 * - Options for exact, fuzzy, and MT matches
 * - Progress tracking
 * - Result summary
 */

import { useState, useCallback } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import { projectApi } from '../../lib/api';
import type { PreTranslationSettings, PreTranslationResult } from '../../types';

// MUI Icons
import AutoAwesomeOutlinedIcon from '@mui/icons-material/AutoAwesomeOutlined';
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import PlayArrowOutlinedIcon from '@mui/icons-material/PlayArrowOutlined';
import CloseOutlinedIcon from '@mui/icons-material/CloseOutlined';

interface PreTranslationDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

const DEFAULT_SETTINGS: PreTranslationSettings = {
  tm_threshold: 75,
  apply_exact_matches: true,
  apply_fuzzy_matches: true,
  apply_mt: false,
  only_untranslated: true,
  lock_after: false,
  target_status: 'draft',
};

type DialogState = 'settings' | 'running' | 'complete';

export function PreTranslationDialog({ isOpen, onClose }: PreTranslationDialogProps) {
  const { currentProject } = useProjectStore();
  const { tms } = useTmStore();
  
  const [settings, setSettings] = useState<PreTranslationSettings>(DEFAULT_SETTINGS);
  const [selectedTmIds, setSelectedTmIds] = useState<string[]>([]);
  const [state, setState] = useState<DialogState>('settings');
  const [result, setResult] = useState<PreTranslationResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Initialize selected TMs from project settings
  const projectTmIds = currentProject?.settings.tm_ids || [];
  
  const handleClose = useCallback(() => {
    if (state === 'running') return; // Don't close while running
    setState('settings');
    setResult(null);
    setError(null);
    onClose();
  }, [state, onClose]);

  const handleRun = useCallback(async () => {
    if (!currentProject) return;
    
    // Use project TMs if none selected
    const tmIds = selectedTmIds.length > 0 ? selectedTmIds : projectTmIds;
    
    if (tmIds.length === 0) {
      setError('Please select at least one Translation Memory');
      return;
    }
    
    setState('running');
    setError(null);
    
    try {
      const result = await projectApi.pretranslate(currentProject.id, tmIds, settings);
      setResult(result);
      setState('complete');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Pre-translation failed');
      setState('settings');
    }
  }, [currentProject, selectedTmIds, projectTmIds, settings]);

  const toggleTm = useCallback((tmId: string) => {
    setSelectedTmIds(prev => 
      prev.includes(tmId) 
        ? prev.filter(id => id !== tmId)
        : [...prev, tmId]
    );
  }, []);

  const updateSetting = useCallback(<K extends keyof PreTranslationSettings>(
    key: K,
    value: PreTranslationSettings[K]
  ) => {
    setSettings(prev => ({ ...prev, [key]: value }));
  }, []);

  // Filter TMs by project languages
  const compatibleTms = tms.filter(tm => 
    tm.source_lang === currentProject?.source_lang &&
    tm.target_lang === currentProject?.target_lang
  );

  return (
    <Modal
      isOpen={isOpen}
      onClose={handleClose}
      title="Pre-translate Project"
      size="md"
    >
      <div className="space-y-6">
        {/* Header */}
        <div className="flex items-center gap-2 text-surface-onSurfaceVariant">
          <AutoAwesomeOutlinedIcon sx={{ fontSize: 20 }} />
          <span className="text-sm">
            Apply TM matches to untranslated segments
          </span>
        </div>

        {/* Error */}
        {error && (
          <div className="p-3 bg-error-container text-error-onContainer rounded-lg text-sm flex items-center gap-2">
            <WarningAmberOutlinedIcon sx={{ fontSize: 18 }} />
            {error}
          </div>
        )}

        {/* Settings View */}
        {state === 'settings' && (
          <>
            {/* TM Selection */}
            <div>
              <label className="block text-sm font-medium text-surface-onSurface mb-2">
                Translation Memories
              </label>
              {compatibleTms.length === 0 ? (
                <div className="text-sm text-surface-onSurfaceVariant p-3 bg-surface-container rounded-lg">
                  No compatible TMs found for this language pair.
                </div>
              ) : (
                <div className="space-y-2 max-h-32 overflow-y-auto">
                  {compatibleTms.map(tm => (
                    <label
                      key={tm.id}
                      className="flex items-center gap-3 p-2 hover:bg-surface-container rounded-lg cursor-pointer"
                    >
                      <input
                        type="checkbox"
                        checked={selectedTmIds.includes(tm.id) || projectTmIds.includes(tm.id)}
                        onChange={() => toggleTm(tm.id)}
                        className="w-4 h-4 text-primary rounded"
                      />
                      <span className="text-sm text-surface-onSurface">{tm.name}</span>
                      <span className="text-xs text-surface-onSurfaceVariant ml-auto">
                        {tm.entry_count} entries
                      </span>
                    </label>
                  ))}
                </div>
              )}
            </div>

            {/* Match Settings */}
            <div className="space-y-4">
              <div>
                <label className="block text-sm font-medium text-surface-onSurface mb-2">
                  Fuzzy Threshold: {settings.tm_threshold}%
                </label>
                <input
                  type="range"
                  min="50"
                  max="99"
                  value={settings.tm_threshold}
                  onChange={(e) => updateSetting('tm_threshold', parseInt(e.target.value))}
                  className="w-full h-2 bg-surface-containerHigh rounded-lg appearance-none cursor-pointer accent-primary"
                />
                <div className="flex justify-between text-xs text-surface-onSurfaceVariant mt-1">
                  <span>50%</span>
                  <span>75%</span>
                  <span>99%</span>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-4">
                <label className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={settings.apply_exact_matches}
                    onChange={(e) => updateSetting('apply_exact_matches', e.target.checked)}
                    className="w-4 h-4 text-primary rounded"
                  />
                  <span className="text-sm">100% Exact Matches</span>
                </label>

                <label className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={settings.apply_fuzzy_matches}
                    onChange={(e) => updateSetting('apply_fuzzy_matches', e.target.checked)}
                    className="w-4 h-4 text-primary rounded"
                  />
                  <span className="text-sm">Fuzzy Matches</span>
                </label>

                <label className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={settings.only_untranslated}
                    onChange={(e) => updateSetting('only_untranslated', e.target.checked)}
                    className="w-4 h-4 text-primary rounded"
                  />
                  <span className="text-sm">Only Untranslated</span>
                </label>

                <label className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={settings.lock_after}
                    onChange={(e) => updateSetting('lock_after', e.target.checked)}
                    className="w-4 h-4 text-primary rounded"
                  />
                  <span className="text-sm flex items-center gap-1">
                    <LockOutlinedIcon sx={{ fontSize: 14 }} />
                    Lock After
                  </span>
                </label>
              </div>

              <div>
                <label className="block text-sm font-medium text-surface-onSurface mb-2">
                  Set Status To
                </label>
                <select
                  value={settings.target_status}
                  onChange={(e) => updateSetting('target_status', e.target.value)}
                  className="w-full p-2 bg-surface-container border border-outline-variant rounded-lg text-sm"
                >
                  <option value="draft">Draft</option>
                  <option value="translated">Translated</option>
                  <option value="reviewed">Reviewed</option>
                </select>
              </div>
            </div>

            {/* Actions */}
            <div className="flex justify-end gap-3 pt-4 border-t border-outline-variant">
              <button
                onClick={handleClose}
                className="px-4 py-2 text-sm text-surface-onSurface hover:bg-surface-container rounded-lg transition-colors"
              >
                Cancel
              </button>
              <button
                onClick={handleRun}
                disabled={compatibleTms.length === 0}
                className="flex items-center gap-2 px-4 py-2 text-sm bg-primary text-primary-onPrimary rounded-lg hover:bg-primary/90 transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
              >
                <PlayArrowOutlinedIcon sx={{ fontSize: 18 }} />
                Run Pre-translation
              </button>
            </div>
          </>
        )}

        {/* Running View */}
        {state === 'running' && (
          <div className="flex flex-col items-center justify-center py-12">
            <div className="animate-spin mb-4">
              <TranslateOutlinedIcon sx={{ fontSize: 48 }} className="text-primary" />
            </div>
            <p className="text-lg font-medium text-surface-onSurface">Pre-translating...</p>
            <p className="text-sm text-surface-onSurfaceVariant mt-2">
              This may take a moment for large projects
            </p>
          </div>
        )}

        {/* Complete View */}
        {state === 'complete' && result && (
          <>
            <div className="flex items-center gap-3 p-4 bg-green-50 dark:bg-green-900/20 rounded-xl">
              <CheckCircleOutlineIcon sx={{ fontSize: 24 }} className="text-green-600" />
              <div>
                <p className="font-medium text-green-800 dark:text-green-200">
                  Pre-translation Complete
                </p>
                <p className="text-sm text-green-700 dark:text-green-300">
                  {result.processed_segments} of {result.total_segments} segments processed
                </p>
              </div>
            </div>

            {/* Results Breakdown */}
            <div className="grid grid-cols-2 gap-4">
              <div className="bg-surface-container rounded-lg p-4">
                <div className="text-2xl font-bold text-green-600">{result.exact_matches}</div>
                <div className="text-sm text-surface-onSurfaceVariant">100% Matches</div>
              </div>
              <div className="bg-surface-container rounded-lg p-4">
                <div className="text-2xl font-bold text-blue-600">{result.fuzzy_matches}</div>
                <div className="text-sm text-surface-onSurfaceVariant">Fuzzy Matches</div>
              </div>
              <div className="bg-surface-container rounded-lg p-4">
                <div className="text-2xl font-bold text-purple-600">{result.mt_translations}</div>
                <div className="text-sm text-surface-onSurfaceVariant">MT Translations</div>
              </div>
              <div className="bg-surface-container rounded-lg p-4">
                <div className="text-2xl font-bold text-gray-500">{result.skipped_segments}</div>
                <div className="text-sm text-surface-onSurfaceVariant">Skipped</div>
              </div>
            </div>

            {/* Errors */}
            {result.errors.length > 0 && (
              <div className="bg-error-container rounded-lg p-3 max-h-24 overflow-y-auto">
                <p className="text-sm font-medium text-error-onContainer mb-2">
                  {result.errors.length} error(s):
                </p>
                {result.errors.slice(0, 5).map((err, i) => (
                  <p key={i} className="text-xs text-error-onContainer">{err}</p>
                ))}
                {result.errors.length > 5 && (
                  <p className="text-xs text-error-onContainer">
                    ...and {result.errors.length - 5} more
                  </p>
                )}
              </div>
            )}

            {/* Actions */}
            <div className="flex justify-end pt-4 border-t border-outline-variant">
              <button
                onClick={handleClose}
                className="flex items-center gap-2 px-4 py-2 text-sm bg-primary text-primary-onPrimary rounded-lg hover:bg-primary/90 transition-colors"
              >
                <CloseOutlinedIcon sx={{ fontSize: 18 }} />
                Close
              </button>
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

export default PreTranslationDialog;
