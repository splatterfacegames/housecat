/**
 * Batch Translation Dialog
 *
 * A modal for running batch translations with specific prompts and character cards.
 * Features scope selection, model selection, prompt templates, character cards,
 * and progress tracking.
 */

import { useState, useCallback, useEffect, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import {
  translateBatch,
  listOllamaModels,
  checkOllamaStatus,
  getSavedPrompts,
  getCharacterCards,
  type BatchTranslationScope,
  type BatchStatusFilter,
  type BatchTranslationOptions,
  type BatchTranslationProgress,
  type BatchTranslationResult,
  type LlmModelInfo,
  type TranslationPrompt,
  type CharacterCard,
} from '../../lib/batchTranslationApi';
import type { Segment, SegmentStatus } from '../../types';
import { mtApi, secretsApi } from '../../lib/api';

// MUI Icons
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import PlayArrowOutlinedIcon from '@mui/icons-material/PlayArrowOutlined';
import StopOutlinedIcon from '@mui/icons-material/StopOutlined';
import CloseOutlinedIcon from '@mui/icons-material/CloseOutlined';
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import PersonOutlinedIcon from '@mui/icons-material/PersonOutlined';
import TuneOutlinedIcon from '@mui/icons-material/TuneOutlined';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';
import CheckCircleIcon from '@mui/icons-material/CheckCircle';
import CircleIcon from '@mui/icons-material/Circle';

interface BatchTranslationDialogProps {
  isOpen: boolean;
  onClose: () => void;
  /** Pre-selected segment IDs (for context menu usage) */
  selectedSegmentIds?: string[];
}

type DialogState = 'settings' | 'running' | 'complete';

// =============================================================================
// Styles
// =============================================================================

const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '20px',
};

const headerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  color: 'var(--hc-text-subtle)',
  fontSize: '14px',
};

const sectionStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '12px',
};

const sectionTitleStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  fontSize: '12px',
  fontWeight: 600,
  textTransform: 'uppercase' as const,
  letterSpacing: '0.05em',
  color: 'var(--hc-text-subtle)',
};

const labelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
  marginBottom: '6px',
};

const selectStyle: CSSProperties = {
  width: '100%',
  padding: '10px 12px',
  backgroundColor: 'var(--hc-bg-input)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  fontSize: '14px',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  outline: 'none',
};

const gridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: '16px',
};

const checkboxLabelStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  cursor: 'pointer',
  fontSize: '14px',
  color: 'var(--hc-text)',
};

const checkboxStyle: CSSProperties = {
  width: '16px',
  height: '16px',
  accentColor: 'var(--hc-primary)',
};

const rangeContainerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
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
  color: 'var(--hc-text-subtle)',
};

const promptPreviewStyle: CSSProperties = {
  padding: '12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '8px',
  fontSize: '13px',
  color: 'var(--hc-text-subtle)',
  maxHeight: '80px',
  overflowY: 'auto',
  whiteSpace: 'pre-wrap',
  fontFamily: 'var(--hc-font-mono)',
};

const errorContainerStyle: CSSProperties = {
  padding: '12px',
  backgroundColor: 'rgba(239, 68, 68, 0.1)',
  color: 'var(--hc-danger)',
  borderRadius: '8px',
  fontSize: '14px',
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const statusBadgeStyle: CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: '4px',
  padding: '4px 8px',
  borderRadius: '12px',
  fontSize: '12px',
  fontWeight: 500,
};

const footerStyle: CSSProperties = {
  display: 'flex',
  justifyContent: 'space-between',
  alignItems: 'center',
  paddingTop: '16px',
  borderTop: '1px solid var(--hc-border)',
};

const buttonGroupStyle: CSSProperties = {
  display: 'flex',
  gap: '12px',
};

const cancelButtonStyle: CSSProperties = {
  padding: '10px 20px',
  fontSize: '14px',
  fontWeight: 500,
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
  padding: '10px 20px',
  fontSize: '14px',
  fontWeight: 500,
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
  border: 'none',
  borderRadius: '8px',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const dangerButtonStyle: CSSProperties = {
  ...primaryButtonStyle,
  backgroundColor: 'var(--hc-danger)',
};

const disabledStyle: CSSProperties = {
  opacity: 0.5,
  cursor: 'not-allowed',
};

// Progress styles
const progressContainerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '24px',
  padding: '20px 0',
};

const progressHeaderStyle: CSSProperties = {
  textAlign: 'center' as const,
};

const progressTitleStyle: CSSProperties = {
  fontSize: '18px',
  fontWeight: 600,
  color: 'var(--hc-text)',
  marginBottom: '8px',
};

const progressSubtitleStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-subtle)',
};

const progressBarContainerStyle: CSSProperties = {
  width: '100%',
  height: '8px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '4px',
  overflow: 'hidden',
};

const progressBarFillStyle: CSSProperties = {
  height: '100%',
  backgroundColor: 'var(--hc-primary)',
  borderRadius: '4px',
  transition: 'width 0.3s ease',
};

const progressStatsStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: 'repeat(4, 1fr)',
  gap: '16px',
  textAlign: 'center' as const,
};

const progressStatStyle: CSSProperties = {
  padding: '12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '8px',
};

const progressStatNumberStyle: CSSProperties = {
  fontSize: '24px',
  fontWeight: 700,
  marginBottom: '4px',
};

const progressStatLabelStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-subtle)',
};

const currentSegmentStyle: CSSProperties = {
  padding: '16px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '8px',
  borderLeft: '4px solid var(--hc-primary)',
};

const currentSegmentLabelStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-subtle)',
  textTransform: 'uppercase' as const,
  letterSpacing: '0.05em',
  marginBottom: '8px',
};

const currentSegmentTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  whiteSpace: 'nowrap',
};

const estimatedTimeStyle: CSSProperties = {
  textAlign: 'center' as const,
  fontSize: '14px',
  color: 'var(--hc-text-subtle)',
};

// Result styles
const resultSuccessStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  padding: '16px',
  backgroundColor: 'rgba(34, 197, 94, 0.1)',
  borderRadius: '12px',
  marginBottom: '20px',
};

const resultIconStyle: CSSProperties = {
  color: '#16a34a',
};

const resultTextStyle: CSSProperties = {
  fontWeight: 500,
  color: '#16a34a',
};

const resultSubtextStyle: CSSProperties = {
  fontSize: '14px',
  color: '#15803d',
};

const errorsListStyle: CSSProperties = {
  backgroundColor: 'rgba(239, 68, 68, 0.1)',
  borderRadius: '8px',
  padding: '12px',
  maxHeight: '120px',
  overflowY: 'auto',
};

const errorItemStyle: CSSProperties = {
  fontSize: '13px',
  color: 'var(--hc-danger)',
  marginBottom: '4px',
};

// =============================================================================
// Component
// =============================================================================

export function BatchTranslationDialog({
  isOpen,
  onClose,
  selectedSegmentIds,
}: BatchTranslationDialogProps) {
  const { currentProject, currentFile } = useProjectStore();
  const { segments, filteredSegments } = useEditorStore();

  // Dialog state
  const [state, setState] = useState<DialogState>('settings');
  const [error, setError] = useState<string | null>(null);

  // Scope settings
  const [scope, setScope] = useState<BatchTranslationScope>(
    selectedSegmentIds && selectedSegmentIds.length > 0 ? 'selected_segments' : 'all_project'
  );
  const [statusFilter, setStatusFilter] = useState<BatchStatusFilter>('untranslated');

  // Model settings
  type BatchBackend = 'openai_compatible' | 'lmstudio' | 'ollama';
  const [backend, setBackend] = useState<BatchBackend>(() => {
    const saved = localStorage.getItem('housecat_batch_backend');
    return saved === 'ollama' || saved === 'openai_compatible' ? saved : 'lmstudio';
  });
  const [models, setModels] = useState<LlmModelInfo[]>([]);
  const [selectedModel, setSelectedModel] = useState<string>('');
  const [ollamaEndpoint] = useState<string>('http://localhost:11434');
  const [lmStudioEndpoint, setLmStudioEndpoint] = useState<string>(
    localStorage.getItem('housecat_lmstudio_endpoint') || 'http://localhost:1234/v1'
  );
  const [compatibleEndpoint, setCompatibleEndpoint] = useState(
    localStorage.getItem('housecat_compat_endpoint') || ''
  );
  const [compatibleApiKey, setCompatibleApiKey] = useState('');
  const [endpointStatus, setEndpointStatus] = useState<{ running: boolean; version?: string } | null>(null);
  const [loadingModels, setLoadingModels] = useState(false);

  // Prompt settings
  const [prompts, setPrompts] = useState<TranslationPrompt[]>([]);
  const [selectedPromptId, setSelectedPromptId] = useState<string>('default');

  // Character card settings
  const [characterCards, setCharacterCards] = useState<CharacterCard[]>([]);
  const [selectedCardId, setSelectedCardId] = useState<string>('');

  // Options
  const [overwriteExisting, setOverwriteExisting] = useState(false);
  const [createRevisions, setCreateRevisions] = useState(true);
  const [trimPunctuation, setTrimPunctuation] = useState(false);
  const [batchSize, setBatchSize] = useState(5);
  const [concurrency, setConcurrency] = useState(1);
  const [targetStatus, setTargetStatus] = useState<SegmentStatus>('draft');

  // Progress state
  const [progress, setProgress] = useState<BatchTranslationProgress | null>(null);
  const [result, setResult] = useState<BatchTranslationResult | null>(null);
  const cancelledRef = useRef(false);

  // Update scope if selectedSegmentIds changes
  useEffect(() => {
    if (selectedSegmentIds && selectedSegmentIds.length > 0) {
      setScope('selected_segments');
    }
  }, [selectedSegmentIds]);

  const refreshModels = useCallback(async (
    which: BatchBackend = backend,
    apiKeyOverride: string = compatibleApiKey
  ) => {
    setLoadingModels(true);
    setError(null);

    try {
      if (which === 'lmstudio') {
        const result = await mtApi.detectLmStudio();
        setEndpointStatus({ running: result.running });

        if (result.running) {
          setLmStudioEndpoint(result.endpoint);
          const modelList = result.models.map((m) => ({ name: m.id }));
          setModels(modelList);
          if (modelList.length > 0 && !modelList.some(m => m.name === selectedModel)) {
            setSelectedModel(modelList[0]!.name);
          }
        } else {
          setModels([]);
          setError('LM Studio server is not running. Start it from the Developer tab in LM Studio.');
        }
        return;
      }

      if (which === 'openai_compatible') {
        if (!compatibleEndpoint.trim()) {
          setModels([]);
          setEndpointStatus({ running: false });
          setError('Enter an OpenAI-compatible API root, including /v1 when required.');
          return;
        }
        const result = await mtApi.listOpenAICompatibleModels(
          compatibleEndpoint,
          apiKeyOverride || undefined
        );
        const modelList = result.map(model => ({ name: model.id }));
        setModels(modelList);
        setEndpointStatus({ running: true });
        if (modelList.length > 0 && !modelList.some(item => item.name === selectedModel)) {
          const savedModel = localStorage.getItem('housecat_compat_model');
          setSelectedModel(
            savedModel && modelList.some(item => item.name === savedModel)
              ? savedModel
              : modelList[0]!.name
          );
        }
        return;
      }

      const status = await checkOllamaStatus(ollamaEndpoint);
      setEndpointStatus(status);

      if (status.running) {
        const modelList = await listOllamaModels(ollamaEndpoint);
        setModels(modelList);

        // Auto-select first model if none selected
        if (!selectedModel && modelList.length > 0) {
          setSelectedModel(modelList[0]!.name);
        }
      } else {
        setModels([]);
        setError('Ollama server is not running. Please start Ollama first.');
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to connect to server');
      setEndpointStatus({ running: false });
    } finally {
      setLoadingModels(false);
    }
  }, [backend, compatibleApiKey, compatibleEndpoint, ollamaEndpoint, selectedModel]);

  const loadInitialData = useCallback(async () => {
    setPrompts(getSavedPrompts());

    if (currentProject?.id) {
      try {
        setCharacterCards(await getCharacterCards(currentProject.id));
      } catch (err) {
        console.error('Failed to load character cards:', err);
      }
    }

    try {
      const compatibleKey = (await secretsApi.get('openai_compatible_api_key')) || '';
      setCompatibleApiKey(compatibleKey);
      await refreshModels(backend, compatibleKey);
      return;
    } catch {
      // A key is optional for local OpenAI-compatible servers.
    }

    await refreshModels();
  }, [backend, currentProject?.id, refreshModels]);

  const handleBackendChange = useCallback((next: BatchBackend) => {
    setBackend(next);
    localStorage.setItem('housecat_batch_backend', next);
    setModels([]);
    setSelectedModel('');
    refreshModels(next);
  }, [refreshModels]);

  // Load data on open after the callbacks it uses have been initialized.
  useEffect(() => {
    if (isOpen) void loadInitialData();
  }, [isOpen, loadInitialData]);

  const getSegmentsToTranslate = useCallback((): Segment[] => {
    let targetSegments: Segment[] = [];

    switch (scope) {
      case 'all_project':
        targetSegments = segments;
        break;
      case 'current_file':
        if (currentFile) {
          targetSegments = segments.filter(s => s.file_id === currentFile.id);
        }
        break;
      case 'selected_segments':
        if (selectedSegmentIds && selectedSegmentIds.length > 0) {
          targetSegments = segments.filter(s => selectedSegmentIds.includes(s.id));
        }
        break;
      case 'filtered':
        targetSegments = filteredSegments;
        break;
    }

    // Apply status filter
    switch (statusFilter) {
      case 'untranslated':
        // Check for empty target, not just 'initial' status
        targetSegments = targetSegments.filter(s => !s.target || s.target.trim() === '');
        break;
      case 'draft':
        targetSegments = targetSegments.filter(s => s.status === 'draft');
        break;
      case 'needs_review':
        // Segments that need work: no translation OR draft status
        targetSegments = targetSegments.filter(s =>
          !s.target || s.target.trim() === '' || s.status === 'draft'
        );
        break;
      case 'all':
      default:
        break;
    }

    // Filter locked segments
    targetSegments = targetSegments.filter(s => !s.locked);

    return targetSegments;
  }, [scope, statusFilter, segments, filteredSegments, currentFile, selectedSegmentIds]);

  const segmentCount = getSegmentsToTranslate().length;

  const handleClose = useCallback(() => {
    if (state === 'running') {
      cancelledRef.current = true;
      return;
    }
    setState('settings');
    setResult(null);
    setProgress(null);
    setError(null);
    cancelledRef.current = false;
    onClose();
  }, [state, onClose]);

  const handleRun = useCallback(async () => {
    if (!currentProject || !selectedModel) return;

    const targetSegments = getSegmentsToTranslate();
    if (targetSegments.length === 0) {
      setError('No segments to translate with current filters');
      return;
    }

    const options: BatchTranslationOptions = {
      segmentIds: targetSegments.map(s => s.id),
      projectId: currentProject.id,
      modelId: selectedModel,
      endpoint: backend === 'ollama'
        ? ollamaEndpoint
        : backend === 'lmstudio'
          ? lmStudioEndpoint
          : compatibleEndpoint,
      provider: backend === 'ollama' ? 'ollama' : 'openai_compatible',
      ...(backend === 'openai_compatible' && compatibleApiKey
        ? { apiKey: compatibleApiKey }
        : {}),
      sourceLang: currentProject.source_lang,
      targetLang: currentProject.target_lang,
      promptId: selectedPromptId,
      ...(selectedCardId ? { characterCardId: selectedCardId } : {}),
      overwriteExisting,
      createRevisions,
      trimTrailingPunctuation: trimPunctuation,
      batchSize,
      concurrency,
      targetStatus,
    };

    setState('running');
    setError(null);
    cancelledRef.current = false;

    try {
      const result = await translateBatch(
        options,
        targetSegments,
        (p) => setProgress(p),
        () => cancelledRef.current
      );

      setResult(result);
      setState('complete');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Batch translation failed');
      setState('settings');
    }
  }, [
    currentProject,
    backend,
    selectedModel,
    ollamaEndpoint,
    lmStudioEndpoint,
    compatibleEndpoint,
    compatibleApiKey,
    getSegmentsToTranslate,
    selectedPromptId,
    selectedCardId,
    overwriteExisting,
    createRevisions,
    trimPunctuation,
    batchSize,
    concurrency,
    targetStatus,
  ]);

  const handleCancel = useCallback(() => {
    cancelledRef.current = true;
  }, []);

  const selectedPrompt = prompts.find(p => p.id === selectedPromptId);

  const formatTime = (seconds: number): string => {
    if (seconds < 60) return `${Math.round(seconds)}s`;
    const mins = Math.floor(seconds / 60);
    const secs = Math.round(seconds % 60);
    return `${mins}m ${secs}s`;
  };

  const progressPercentage = progress
    ? Math.round((progress.completed / progress.total) * 100)
    : 0;

  return (
    <Modal
      isOpen={isOpen}
      onClose={handleClose}
      title="Batch Translation"
      size="lg"
    >
      <div style={containerStyle}>
        {/* Header */}
        <div style={headerStyle}>
          <SmartToyOutlinedIcon sx={{ fontSize: 20 }} />
          <span>Translate multiple segments using machine translation</span>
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
            {/* Scope Section */}
            <div style={sectionStyle}>
              <div style={sectionTitleStyle}>
                <DescriptionOutlinedIcon sx={{ fontSize: 16 }} />
                Scope
              </div>

              <div style={gridStyle}>
                <div>
                  <label style={labelStyle}>Translate</label>
                  <select
                    value={scope}
                    onChange={(e) => setScope(e.target.value as BatchTranslationScope)}
                    style={selectStyle}
                  >
                    <option value="all_project">All segments in project</option>
                    <option value="current_file" disabled={!currentFile}>
                      Current file{currentFile ? ` (${currentFile.filename})` : ''}
                    </option>
                    <option
                      value="selected_segments"
                      disabled={!selectedSegmentIds || selectedSegmentIds.length === 0}
                    >
                      Selected segments ({selectedSegmentIds?.length || 0})
                    </option>
                    <option value="filtered">
                      Currently filtered ({filteredSegments.length})
                    </option>
                  </select>
                </div>

                <div>
                  <label style={labelStyle}>Status filter</label>
                  <select
                    value={statusFilter}
                    onChange={(e) => setStatusFilter(e.target.value as BatchStatusFilter)}
                    style={selectStyle}
                  >
                    <option value="untranslated">Untranslated only</option>
                    <option value="draft">Draft only</option>
                    <option value="needs_review">Needs translation (initial + draft)</option>
                    <option value="all">All segments</option>
                  </select>
                </div>
              </div>

              <div style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
                {segmentCount} segment{segmentCount !== 1 ? 's' : ''} will be translated
              </div>
            </div>

            {/* Model Section */}
            <div style={sectionStyle}>
              <div style={sectionTitleStyle}>
                <SmartToyOutlinedIcon sx={{ fontSize: 16 }} />
                Model
                <button
                  onClick={() => refreshModels()}
                  disabled={loadingModels}
                  style={{
                    marginLeft: 'auto',
                    padding: '4px 8px',
                    fontSize: '12px',
                    backgroundColor: 'transparent',
                    border: 'none',
                    color: 'var(--hc-primary)',
                    cursor: loadingModels ? 'not-allowed' : 'pointer',
                    display: 'flex',
                    alignItems: 'center',
                    gap: '4px',
                  }}
                >
                  <RefreshOutlinedIcon
                    sx={{ fontSize: 14 }}
                    style={{
                      animation: loadingModels ? 'spin 1s linear infinite' : 'none',
                    }}
                  />
                  Refresh
                </button>
              </div>

              <div style={{ display: 'flex', alignItems: 'center', gap: '12px', marginBottom: '8px' }}>
                <select
                  value={backend}
                  onChange={(e) => handleBackendChange(e.target.value as BatchBackend)}
                  style={{ ...selectStyle, width: 'auto', minWidth: '120px' }}
                >
                  <option value="lmstudio">LM Studio</option>
                  <option value="openai_compatible">OpenAI-compatible endpoint</option>
                  <option value="ollama">Ollama native API</option>
                </select>
                <span
                  style={{
                    ...statusBadgeStyle,
                    backgroundColor: endpointStatus?.running
                      ? 'rgba(34, 197, 94, 0.1)'
                      : 'rgba(239, 68, 68, 0.1)',
                    color: endpointStatus?.running ? '#16a34a' : 'var(--hc-danger)',
                  }}
                >
                  <CircleIcon sx={{ fontSize: 8 }} />
                  {endpointStatus?.running ? 'Endpoint connected' : 'Endpoint offline'}
                </span>
                {endpointStatus?.version && backend === 'ollama' && (
                  <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                    v{endpointStatus.version}
                  </span>
                )}
              </div>

              {backend === 'openai_compatible' && (
                <div style={{ display: 'grid', gap: '8px', marginBottom: '10px' }}>
                  <div>
                    <label style={labelStyle}>OpenAI-compatible API root</label>
                    <input
                      value={compatibleEndpoint}
                      onChange={(event) => {
                        const value = event.target.value;
                        setCompatibleEndpoint(value);
                        localStorage.setItem('housecat_compat_endpoint', value);
                      }}
                      placeholder="https://host.example/v1"
                      style={selectStyle}
                    />
                  </div>
                  <div>
                    <label style={labelStyle}>API key (optional)</label>
                    <input
                      type="password"
                      value={compatibleApiKey}
                      onChange={(event) => setCompatibleApiKey(event.target.value)}
                      onBlur={() => {
                        void secretsApi.set('openai_compatible_api_key', compatibleApiKey);
                      }}
                      placeholder="Not required for most local servers"
                      autoComplete="off"
                      style={selectStyle}
                    />
                  </div>
                </div>
              )}

              <div>
                <label style={labelStyle}>Select model</label>
                <select
                  value={selectedModel}
                  onChange={(e) => setSelectedModel(e.target.value)}
                  style={selectStyle}
                  disabled={!endpointStatus?.running || models.length === 0}
                >
                  {models.length === 0 ? (
                    <option value="">No models available</option>
                  ) : (
                    models.map((model) => (
                      <option key={model.name} value={model.name}>
                        {model.displayName || model.name}
                        {model.size ? ` (${model.size})` : ''}
                        {model.isLoaded ? ' - Loaded' : ''}
                      </option>
                    ))
                  )}
                </select>
              </div>
            </div>

            {/* Prompt Section */}
            <div style={sectionStyle}>
              <div style={sectionTitleStyle}>
                <DescriptionOutlinedIcon sx={{ fontSize: 16 }} />
                Prompt
              </div>

              <div>
                <label style={labelStyle}>Translation prompt</label>
                <select
                  value={selectedPromptId}
                  onChange={(e) => setSelectedPromptId(e.target.value)}
                  style={selectStyle}
                >
                  {prompts.map((prompt) => (
                    <option key={prompt.id} value={prompt.id}>
                      {prompt.name}
                      {prompt.isDefault ? ' (Default)' : ''}
                    </option>
                  ))}
                </select>
              </div>

              {selectedPrompt && (
                <div style={promptPreviewStyle}>
                  {selectedPrompt.content}
                </div>
              )}
            </div>

            {/* Character Card Section */}
            <div style={sectionStyle}>
              <div style={sectionTitleStyle}>
                <PersonOutlinedIcon sx={{ fontSize: 16 }} />
                Character Card (Optional)
              </div>

              <div>
                <label style={labelStyle}>Assign character voice</label>
                <select
                  value={selectedCardId}
                  onChange={(e) => setSelectedCardId(e.target.value)}
                  style={selectStyle}
                >
                  <option value="">No character card</option>
                  {characterCards.map((card) => (
                    <option key={card.id} value={card.id}>
                      {card.name}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            {/* Options Section */}
            <div style={sectionStyle}>
              <div style={sectionTitleStyle}>
                <TuneOutlinedIcon sx={{ fontSize: 16 }} />
                Options
              </div>

              <div style={gridStyle}>
                <label style={checkboxLabelStyle}>
                  <input
                    type="checkbox"
                    checked={overwriteExisting}
                    onChange={(e) => setOverwriteExisting(e.target.checked)}
                    style={checkboxStyle}
                  />
                  <span>Overwrite existing translations</span>
                </label>

                <label style={checkboxLabelStyle}>
                  <input
                    type="checkbox"
                    checked={createRevisions}
                    onChange={(e) => setCreateRevisions(e.target.checked)}
                    style={checkboxStyle}
                  />
                  <span>Create revision entries</span>
                </label>

                <label style={checkboxLabelStyle}>
                  <input
                    type="checkbox"
                    checked={trimPunctuation}
                    onChange={(e) => setTrimPunctuation(e.target.checked)}
                    style={checkboxStyle}
                  />
                  <span>Trim trailing punctuation (. ! ?)</span>
                </label>
              </div>

              <div>
                <label style={labelStyle}>Set status after translation</label>
                <select
                  value={targetStatus}
                  onChange={(e) => setTargetStatus(e.target.value as SegmentStatus)}
                  style={selectStyle}
                >
                  <option value="draft">Draft</option>
                  <option value="translated">Translated</option>
                </select>
              </div>

              <div style={rangeContainerStyle}>
                <label style={labelStyle}>Batch size: {batchSize}</label>
                <input
                  type="range"
                  min="1"
                  max="20"
                  value={batchSize}
                  onChange={(e) => setBatchSize(parseInt(e.target.value))}
                  style={rangeStyle}
                />
                <div style={rangeLabelsStyle}>
                  <span>1</span>
                  <span>10</span>
                  <span>20</span>
                </div>
              </div>

              <div style={rangeContainerStyle}>
                <label style={labelStyle}>Concurrency: {concurrency}</label>
                <input
                  type="range"
                  min="1"
                  max="4"
                  value={concurrency}
                  onChange={(e) => setConcurrency(parseInt(e.target.value))}
                  style={rangeStyle}
                />
                <div style={rangeLabelsStyle}>
                  <span>1 (Sequential)</span>
                  <span>4 (Parallel)</span>
                </div>
              </div>
            </div>

            {/* Footer */}
            <div style={footerStyle}>
              <div style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
                {segmentCount > 0
                  ? `Ready to translate ${segmentCount} segment${segmentCount !== 1 ? 's' : ''}`
                  : 'No segments match current filters'}
              </div>
              <div style={buttonGroupStyle}>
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
                  disabled={segmentCount === 0 || !selectedModel || !endpointStatus?.running}
                  style={
                    segmentCount === 0 || !selectedModel || !endpointStatus?.running
                      ? { ...primaryButtonStyle, ...disabledStyle }
                      : primaryButtonStyle
                  }
                  onMouseEnter={(e) => {
                    if (segmentCount > 0 && selectedModel && endpointStatus?.running) {
                      e.currentTarget.style.opacity = '0.9';
                    }
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.opacity =
                      segmentCount === 0 || !selectedModel || !endpointStatus?.running ? '0.5' : '1';
                  }}
                >
                  <PlayArrowOutlinedIcon sx={{ fontSize: 18 }} />
                  Start Translation
                </button>
              </div>
            </div>
          </>
        )}

        {/* Running View */}
        {state === 'running' && progress && (
          <div style={progressContainerStyle}>
            <div style={progressHeaderStyle}>
              <TranslateOutlinedIcon
                sx={{ fontSize: 40 }}
                style={{ color: 'var(--hc-primary)', marginBottom: '12px' }}
              />
              <div style={progressTitleStyle}>Translating...</div>
              <div style={progressSubtitleStyle}>
                {progress.completed} of {progress.total} segments
              </div>
            </div>

            {/* Progress Bar */}
            <div style={progressBarContainerStyle}>
              <div
                style={{
                  ...progressBarFillStyle,
                  width: `${progressPercentage}%`,
                }}
              />
            </div>

            {/* Stats Grid */}
            <div style={progressStatsStyle}>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: 'var(--hc-text)' }}>
                  {progress.completed}
                </div>
                <div style={progressStatLabelStyle}>Completed</div>
              </div>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: '#16a34a' }}>
                  {progress.completed - progress.skipped - progress.failed}
                </div>
                <div style={progressStatLabelStyle}>Translated</div>
              </div>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: 'var(--hc-warning)' }}>
                  {progress.skipped}
                </div>
                <div style={progressStatLabelStyle}>Skipped</div>
              </div>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: 'var(--hc-danger)' }}>
                  {progress.failed}
                </div>
                <div style={progressStatLabelStyle}>Failed</div>
              </div>
            </div>

            {/* Current Segment */}
            {progress.currentSegment && (
              <div style={currentSegmentStyle}>
                <div style={currentSegmentLabelStyle}>
                  Translating segment {progress.currentSegment.index + 1}
                </div>
                <div style={currentSegmentTextStyle}>
                  {progress.currentSegment.source}
                </div>
              </div>
            )}

            {/* Estimated Time */}
            {progress.estimatedTimeRemaining !== undefined && progress.estimatedTimeRemaining > 0 && (
              <div style={estimatedTimeStyle}>
                Estimated time remaining: {formatTime(progress.estimatedTimeRemaining)}
              </div>
            )}

            {/* Cancel Button */}
            <div style={{ ...footerStyle, justifyContent: 'center' }}>
              <button
                onClick={handleCancel}
                style={dangerButtonStyle}
                onMouseEnter={(e) => {
                  e.currentTarget.style.opacity = '0.9';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.opacity = '1';
                }}
              >
                <StopOutlinedIcon sx={{ fontSize: 18 }} />
                Cancel Translation
              </button>
            </div>
          </div>
        )}

        {/* Complete View */}
        {state === 'complete' && result && (
          <>
            {/* Success Header */}
            <div style={resultSuccessStyle}>
              <CheckCircleIcon sx={{ fontSize: 32 }} style={resultIconStyle} />
              <div>
                <div style={resultTextStyle}>Batch Translation Complete</div>
                <div style={resultSubtextStyle}>
                  {result.translated} of {result.totalProcessed} segments translated
                </div>
              </div>
            </div>

            {/* Results Grid */}
            <div style={progressStatsStyle}>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: '#16a34a' }}>
                  {result.translated}
                </div>
                <div style={progressStatLabelStyle}>Translated</div>
              </div>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: 'var(--hc-warning)' }}>
                  {result.skipped}
                </div>
                <div style={progressStatLabelStyle}>Skipped</div>
              </div>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: 'var(--hc-danger)' }}>
                  {result.failed}
                </div>
                <div style={progressStatLabelStyle}>Failed</div>
              </div>
              <div style={progressStatStyle}>
                <div style={{ ...progressStatNumberStyle, color: 'var(--hc-text-subtle)' }}>
                  {formatTime(result.totalTime / 1000)}
                </div>
                <div style={progressStatLabelStyle}>Total Time</div>
              </div>
            </div>

            {/* Errors List */}
            {result.errors.length > 0 && (
              <div style={errorsListStyle}>
                <div style={{ marginBottom: '8px', fontWeight: 500, color: 'var(--hc-danger)' }}>
                  {result.errors.length} error{result.errors.length !== 1 ? 's' : ''}:
                </div>
                {result.errors.slice(0, 10).map((err, i) => (
                  <div key={i} style={errorItemStyle}>
                    {err}
                  </div>
                ))}
                {result.errors.length > 10 && (
                  <div style={errorItemStyle}>
                    ...and {result.errors.length - 10} more
                  </div>
                )}
              </div>
            )}

            {/* Close Button */}
            <div style={{ ...footerStyle, justifyContent: 'flex-end' }}>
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

export default BatchTranslationDialog;
