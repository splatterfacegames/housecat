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

import { useEffect, useMemo, useState, useCallback, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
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

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '24px',
};

const headerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  color: 'var(--hc-text-muted)',
  fontSize: '14px',
};

const errorContainerStyle: CSSProperties = {
  padding: '12px',
  backgroundColor: 'rgba(239, 68, 68, 0.1)',
  color: 'var(--hc-error)',
  borderRadius: '8px',
  fontSize: '14px',
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const sectionLabelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
  marginBottom: '8px',
};

const emptyTmStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
  padding: '12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '8px',
};

const tmListStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
  maxHeight: '128px',
  overflowY: 'auto',
};

const tmItemStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  padding: '8px',
  borderRadius: '8px',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const checkboxStyle: CSSProperties = {
  width: '16px',
  height: '16px',
  accentColor: 'var(--hc-primary)',
};

const tmNameStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
};

const tmCountStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  marginLeft: 'auto',
};

const rangeContainerStyle: CSSProperties = {
  marginBottom: '16px',
};

const rangeStyle: CSSProperties = {
  width: '100%',
  height: '8px',
  accentColor: 'var(--hc-primary)',
  cursor: 'pointer',
};

const rangeLabelsStyle: CSSProperties = {
  display: 'flex',
  justifyContent: 'space-between',
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  marginTop: '4px',
};

const optionsGridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: '16px',
};

const checkboxLabelStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  cursor: 'pointer',
};

const checkboxTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
};

const selectStyle: CSSProperties = {
  width: '100%',
  padding: '8px 12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  fontSize: '14px',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  outline: 'none',
};

const footerStyle: CSSProperties = {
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

const primaryButtonStyle: CSSProperties = {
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
  transition: 'background-color 0.15s',
};

const disabledStyle: CSSProperties = {
  opacity: 0.5,
  cursor: 'not-allowed',
};

const runningContainerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'center',
  justifyContent: 'center',
  padding: '48px 0',
};

const spinnerStyle: CSSProperties = {
  animation: 'spin 1s linear infinite',
  marginBottom: '16px',
};

const runningTitleStyle: CSSProperties = {
  fontSize: '18px',
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const runningSubtitleStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
  marginTop: '8px',
};

const successBoxStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  padding: '16px',
  backgroundColor: 'rgba(34, 197, 94, 0.1)',
  borderRadius: '12px',
};

const successTextStyle: CSSProperties = {
  fontWeight: 500,
  color: '#16a34a',
};

const successSubtextStyle: CSSProperties = {
  fontSize: '14px',
  color: '#15803d',
};

const resultsGridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: '16px',
};

const resultCardStyle: CSSProperties = {
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '8px',
  padding: '16px',
};

const resultNumberStyle: CSSProperties = {
  fontSize: '24px',
  fontWeight: 700,
};

const resultLabelStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
};

const errorsContainerStyle: CSSProperties = {
  backgroundColor: 'rgba(239, 68, 68, 0.1)',
  borderRadius: '8px',
  padding: '12px',
  maxHeight: '96px',
  overflowY: 'auto',
};

const errorsHeaderStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-error)',
  marginBottom: '8px',
};

const errorItemStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-error)',
};

export function PreTranslationDialog({ isOpen, onClose }: PreTranslationDialogProps) {
  const { currentProject, currentFile, refreshStats, getProjectSessionToken } = useProjectStore();
  const { tms, loadTms } = useTmStore();
  const { loadSegments, loadProjectSegments } = useEditorStore();
  const { addNotification } = useUIStore();

  const [settings, setSettings] = useState<PreTranslationSettings>(DEFAULT_SETTINGS);
  const [selectedTmIds, setSelectedTmIds] = useState<string[]>([]);
  const [state, setState] = useState<DialogState>('settings');
  const [result, setResult] = useState<PreTranslationResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const runTokenRef = useRef(0);
  const projectSessionToken = typeof getProjectSessionToken === 'function' ? getProjectSessionToken() : 0;

  useEffect(() => {
    runTokenRef.current += 1;
    // A project/file/session owner change invalidates any result that may
    // still be awaiting segment reload or statistics reconciliation.
    setResult(null);
    setError(null);
    if (isOpen) setState('settings');
  }, [isOpen, currentProject?.id, currentFile?.id, projectSessionToken]);

  // Initialize selected TMs from project settings
  const projectTmIds = useMemo(
    () => currentProject?.settings.tm_ids ?? [],
    [currentProject?.settings.tm_ids]
  );

  useEffect(() => {
    if (isOpen) {
      loadTms();
    }
  }, [isOpen, loadTms]);

  const handleClose = useCallback(() => {
    if (state === 'running') return; // Don't close while running
    setState('settings');
    setResult(null);
    setError(null);
    onClose();
  }, [state, onClose]);

  const handleRun = useCallback(async () => {
    if (!currentProject) return;
    const runToken = ++runTokenRef.current;
    const owner = {
      projectId: currentProject.id,
      fileId: currentFile?.id ?? null,
      sessionToken: projectSessionToken,
    };
    const ownsRun = () => {
      const latest = useProjectStore.getState();
      return runToken === runTokenRef.current && latest.currentProject?.id === owner.projectId &&
        (typeof latest.getProjectSessionToken !== 'function' || latest.getProjectSessionToken() === owner.sessionToken) &&
        (owner.fileId === null ? latest.currentFile === null : latest.currentFile?.id === owner.fileId && latest.currentFile.project_id === owner.projectId);
    };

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
      if (!ownsRun()) return;
      setResult(result);
      setState('complete');
      if (currentFile) {
        await loadSegments(currentFile.id);
      } else {
        await loadProjectSegments(currentProject.id);
      }
      if (!ownsRun()) return;
      await refreshStats();
      if (!ownsRun()) return;
      const processed = result.processed_segments;
      const total = result.total_segments;
      if (result.errors.length > 0) {
        addNotification({
          type: processed > 0 ? 'warning' : 'error',
          title: processed > 0 ? 'Pre-translation partially completed' : 'Pre-translation failed',
          message: `${processed} of ${total} segments processed; ${result.errors.length} error(s).`,
        });
      } else {
        addNotification({
          type: 'success',
          title: 'Pre-translation complete',
          message: `${processed} of ${total} segments processed.`,
        });
      }
    } catch (err) {
      if (!ownsRun()) return;
      setError(err instanceof Error ? err.message : 'Pre-translation failed');
      setState('settings');
    }
  }, [
    currentProject,
    currentFile,
    selectedTmIds,
    projectTmIds,
    settings,
    loadSegments,
    loadProjectSegments,
    refreshStats,
    addNotification,
    projectSessionToken,
  ]);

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
      <div style={containerStyle}>
        {/* Header */}
        <div style={headerStyle}>
          <AutoAwesomeOutlinedIcon sx={{ fontSize: 20 }} />
          <span>Apply TM matches to untranslated segments</span>
        </div>

        {/* Error */}
        {error && (
          <div style={errorContainerStyle}>
            <WarningAmberOutlinedIcon sx={{ fontSize: 18 }} />
            {error}
          </div>
        )}

        {/* Settings View */}
        {state === 'settings' && (
          <>
            {/* TM Selection */}
            <div>
              <label style={sectionLabelStyle}>Translation Memories</label>
              {compatibleTms.length === 0 ? (
                <div style={emptyTmStyle}>
                  No compatible TMs found for this language pair.
                </div>
              ) : (
                <div style={tmListStyle}>
                  {compatibleTms.map(tm => (
                    <label
                      key={tm.id}
                      style={tmItemStyle}
                      onMouseEnter={(e) => {
                        e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
                      }}
                      onMouseLeave={(e) => {
                        e.currentTarget.style.backgroundColor = 'transparent';
                      }}
                    >
                      <input
                        type="checkbox"
                        checked={selectedTmIds.includes(tm.id) || projectTmIds.includes(tm.id)}
                        onChange={() => toggleTm(tm.id)}
                        style={checkboxStyle}
                      />
                      <span style={tmNameStyle}>{tm.name}</span>
                      <span style={tmCountStyle}>{tm.entry_count} entries</span>
                    </label>
                  ))}
                </div>
              )}
            </div>

            {/* Match Settings */}
            <div>
              <div style={rangeContainerStyle}>
                <label style={sectionLabelStyle}>
                  Fuzzy Threshold: {settings.tm_threshold}%
                </label>
                <input
                  type="range"
                  min="50"
                  max="99"
                  value={settings.tm_threshold}
                  onChange={(e) => updateSetting('tm_threshold', parseInt(e.target.value))}
                  style={rangeStyle}
                />
                <div style={rangeLabelsStyle}>
                  <span>50%</span>
                  <span>75%</span>
                  <span>99%</span>
                </div>
              </div>

              <div style={optionsGridStyle}>
                <label style={checkboxLabelStyle}>
                  <input
                    type="checkbox"
                    checked={settings.apply_exact_matches}
                    onChange={(e) => updateSetting('apply_exact_matches', e.target.checked)}
                    style={checkboxStyle}
                  />
                  <span style={checkboxTextStyle}>100% Exact Matches</span>
                </label>

                <label style={checkboxLabelStyle}>
                  <input
                    type="checkbox"
                    checked={settings.apply_fuzzy_matches}
                    onChange={(e) => updateSetting('apply_fuzzy_matches', e.target.checked)}
                    style={checkboxStyle}
                  />
                  <span style={checkboxTextStyle}>Fuzzy Matches</span>
                </label>

                <label style={checkboxLabelStyle}>
                  <input
                    type="checkbox"
                    checked={settings.only_untranslated}
                    onChange={(e) => updateSetting('only_untranslated', e.target.checked)}
                    style={checkboxStyle}
                  />
                  <span style={checkboxTextStyle}>Only Untranslated</span>
                </label>

                <label style={checkboxLabelStyle}>
                  <input
                    type="checkbox"
                    checked={settings.lock_after}
                    onChange={(e) => updateSetting('lock_after', e.target.checked)}
                    style={checkboxStyle}
                  />
                  <span style={{ ...checkboxTextStyle, display: 'flex', alignItems: 'center', gap: '4px' }}>
                    <LockOutlinedIcon sx={{ fontSize: 14 }} />
                    Lock After
                  </span>
                </label>
              </div>

              <div style={{ marginTop: '16px' }}>
                <label style={sectionLabelStyle}>Set Status To</label>
                <select
                  value={settings.target_status}
                  onChange={(e) => updateSetting('target_status', e.target.value)}
                  style={selectStyle}
                >
                  <option value="draft">Draft</option>
                  <option value="translated">Translated</option>
                  <option value="reviewed">Reviewed</option>
                </select>
              </div>
            </div>

            {/* Actions */}
            <div style={footerStyle}>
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
                Cancel
              </button>
              <button
                onClick={handleRun}
                disabled={compatibleTms.length === 0}
                style={compatibleTms.length === 0 ? { ...primaryButtonStyle, ...disabledStyle } : primaryButtonStyle}
                onMouseEnter={(e) => {
                  if (compatibleTms.length > 0) {
                    e.currentTarget.style.opacity = '0.9';
                  }
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.opacity = compatibleTms.length === 0 ? '0.5' : '1';
                }}
              >
                <PlayArrowOutlinedIcon sx={{ fontSize: 18 }} />
                Run Pre-translation
              </button>
            </div>
          </>
        )}

        {/* Running View */}
        {state === 'running' && (
          <div style={runningContainerStyle}>
            <TranslateOutlinedIcon sx={{ fontSize: 48 }} style={{ ...spinnerStyle, color: 'var(--hc-primary)' }} />
            <p style={runningTitleStyle}>Pre-translating...</p>
            <p style={runningSubtitleStyle}>
              This may take a moment for large projects
            </p>
          </div>
        )}

        {/* Complete View */}
        {state === 'complete' && result && (
          <>
            <div
              style={
                result.errors.length > 0
                  ? {
                      ...successBoxStyle,
                      backgroundColor: 'rgba(245, 158, 11, 0.1)',
                    }
                  : successBoxStyle
              }
            >
              {result.errors.length > 0 ? (
                <WarningAmberOutlinedIcon sx={{ fontSize: 24 }} style={{ color: '#d97706' }} />
              ) : (
                <CheckCircleOutlineIcon sx={{ fontSize: 24 }} style={{ color: '#16a34a' }} />
              )}
              <div>
                <p style={successTextStyle}>
                  {result.errors.length > 0
                    ? result.processed_segments > 0
                      ? 'Pre-translation completed with errors'
                      : 'Pre-translation failed'
                    : 'Pre-translation Complete'}
                </p>
                <p style={successSubtextStyle}>
                  {result.processed_segments} of {result.total_segments} segments processed
                </p>
              </div>
            </div>

            {/* Results Breakdown */}
            <div style={resultsGridStyle}>
              <div style={resultCardStyle}>
                <div style={{ ...resultNumberStyle, color: '#16a34a' }}>{result.exact_matches}</div>
                <div style={resultLabelStyle}>100% Matches</div>
              </div>
              <div style={resultCardStyle}>
                <div style={{ ...resultNumberStyle, color: '#2563eb' }}>{result.fuzzy_matches}</div>
                <div style={resultLabelStyle}>Fuzzy Matches</div>
              </div>
              <div style={resultCardStyle}>
                <div style={{ ...resultNumberStyle, color: '#9333ea' }}>{result.mt_translations}</div>
                <div style={resultLabelStyle}>MT Translations</div>
              </div>
              <div style={resultCardStyle}>
                <div style={{ ...resultNumberStyle, color: '#6b7280' }}>{result.skipped_segments}</div>
                <div style={resultLabelStyle}>Skipped</div>
              </div>
            </div>

            {/* Errors */}
            {result.errors.length > 0 && (
              <div style={errorsContainerStyle}>
                <p style={errorsHeaderStyle}>
                  {result.errors.length} error(s):
                </p>
                {result.errors.slice(0, 5).map((err, i) => (
                  <p key={i} style={errorItemStyle}>{err}</p>
                ))}
                {result.errors.length > 5 && (
                  <p style={errorItemStyle}>
                    ...and {result.errors.length - 5} more
                  </p>
                )}
              </div>
            )}

            {/* Actions */}
            <div style={footerStyle}>
              <button
                onClick={handleClose}
                style={primaryButtonStyle}
                onMouseEnter={(e) => {
                  e.currentTarget.style.opacity = '0.9';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.opacity = '1';
                }}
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
