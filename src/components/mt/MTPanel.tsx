/**
 * MT Panel Component
 * 
 * Machine Translation panel with provider selection, translation button,
 * and MT result display with insert action.
 * 
 * Google Blue styled to match the theme.
 * Supports both light and dark modes.
 */

import { useState, useCallback } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useMtStore } from '../../stores/mtStore';
import { mtApi, glossaryApi } from '../../lib/api';
import type { TranslationResponse, GlossaryHint, MtProvider } from '../../types';

// MUI Icons
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import ContentPasteOutlinedIcon from '@mui/icons-material/ContentPasteOutlined';
import SettingsOutlinedIcon from '@mui/icons-material/SettingsOutlined';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';
import CheckCircleOutlinedIcon from '@mui/icons-material/CheckCircleOutlined';
import ErrorOutlineIcon from '@mui/icons-material/ErrorOutline';

// Provider configurations
const PROVIDERS: { id: MtProvider; name: string; icon: string; description: string }[] = [
  { id: 'deepl', name: 'DeepL', icon: '🌐', description: 'High-quality neural MT' },
  { id: 'openai', name: 'OpenAI', icon: '🤖', description: 'GPT-powered translation' },
  { id: 'ollama', name: 'Ollama', icon: '🦙', description: 'Local LLM (offline)' },
];

export function MTPanel() {
  const {
    currentResult,
    lastTranslatedSource,
    isTranslating,
    error: mtError,
    provider,
    setResult,
    setTranslating,
    setError,
    setProvider,
  } = useMtStore();
  
  const [showSettings, setShowSettings] = useState(false);
  
  // API keys stored locally (in real app, would be from settings store)
  const [apiKeys, setApiKeys] = useState({
    deepl: '',
    openai: '',
    ollamaEndpoint: 'http://localhost:11434',
    ollamaModel: 'llama3.2',
  });

  const { currentSegment, insertMatch } = useEditorStore();
  const { currentProject } = useProjectStore();

  const translate = useCallback(async () => {
    if (!currentSegment || !currentProject) return;

    setTranslating(true);
    setError(null);

    try {
      // Get glossary hints for better translation
      let glossaryHints: GlossaryHint[] = [];
      const glossaryIds = currentProject.settings.glossary_ids;
      
      if (glossaryIds?.length) {
        try {
          const entries = await glossaryApi.findMatchingTerms(
            currentSegment.source,
            glossaryIds
          );
          glossaryHints = entries.map(e => ({
            source: e.source_term,
            target: e.target_term,
          }));
        } catch {
          // Glossary hints are optional, continue without them
        }
      }

      let response: TranslationResponse;

      switch (provider) {
        case 'deepl':
          if (!apiKeys.deepl) {
            throw new Error('DeepL API key not configured');
          }
          response = await mtApi.translateWithDeepL(
            apiKeys.deepl,
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang
          );
          break;

        case 'openai':
          if (!apiKeys.openai) {
            throw new Error('OpenAI API key not configured');
          }
          response = await mtApi.translateWithOpenAI(
            apiKeys.openai,
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang,
            undefined, // default model
            glossaryHints
          );
          break;

        case 'ollama':
          response = await mtApi.translateWithOllama(
            currentSegment.source,
            currentProject.source_lang,
            currentProject.target_lang,
            apiKeys.ollamaEndpoint,
            apiKeys.ollamaModel
          );
          break;

        default:
          throw new Error(`Unknown provider: ${provider}`);
      }

      setResult(response, currentSegment.source);
      setTranslating(false);
    } catch (error) {
      setTranslating(false);
      setError(error instanceof Error ? error.message : 'Translation failed');
    }
  }, [currentSegment, currentProject, provider, apiKeys, setResult, setTranslating, setError]);

  const handleInsert = useCallback(() => {
    if (currentResult) {
      insertMatch(currentResult.translated_text);
    }
  }, [currentResult, insertMatch]);

  const isStale = currentSegment?.source !== lastTranslatedSource;

  return (
    <div className="h-full flex flex-col bg-surface dark:bg-surface-900 text-surface-900 dark:text-surface-100">
      {/* Header */}
      <div className="flex items-center justify-between px-4 py-3.5 bg-surface-100 dark:bg-surface-700 border-b border-surface-400 dark:border-surface-600">
        <div className="flex items-center gap-2">
          <SmartToyOutlinedIcon sx={{ fontSize: 20 }} className="text-primary dark:text-primary-300" />
          <span className="text-xs font-semibold uppercase tracking-wide text-surface-800 dark:text-surface-400">
            Machine Translation
          </span>
        </div>
        <button
          onClick={() => setShowSettings(!showSettings)}
          className={`p-1.5 rounded-full transition-colors ${
            showSettings 
              ? 'bg-primary-100 dark:bg-primary-800 text-primary dark:text-primary-300' 
              : 'text-surface-800 dark:text-surface-400 hover:bg-surface-200 dark:hover:bg-surface-600'
          }`}
          title="MT Settings"
        >
          <SettingsOutlinedIcon sx={{ fontSize: 18 }} />
        </button>
      </div>

      {/* Settings panel (collapsible) */}
      {showSettings && (
        <div className="p-4 bg-surface-100 dark:bg-surface-700 border-b border-surface-400 dark:border-surface-600 space-y-3">
          <div className="text-xs font-medium text-surface-800 dark:text-surface-400 uppercase tracking-wide mb-2">
            API Configuration
          </div>
          
          {/* DeepL API Key */}
          <div>
            <label className="text-xs text-surface-800 dark:text-surface-400 mb-1 block">DeepL API Key</label>
            <input
              type="password"
              value={apiKeys.deepl}
              onChange={(e) => setApiKeys(prev => ({ ...prev, deepl: e.target.value }))}
              placeholder="Enter DeepL API key..."
              className="w-full px-3 py-2 text-sm bg-surface dark:bg-surface-800 border border-surface-400 dark:border-surface-600 rounded-lg focus:outline-none focus:border-primary dark:focus:border-primary-300 focus:ring-2 focus:ring-primary-100 dark:focus:ring-primary-800"
            />
          </div>

          {/* OpenAI API Key */}
          <div>
            <label className="text-xs text-surface-800 dark:text-surface-400 mb-1 block">OpenAI API Key</label>
            <input
              type="password"
              value={apiKeys.openai}
              onChange={(e) => setApiKeys(prev => ({ ...prev, openai: e.target.value }))}
              placeholder="Enter OpenAI API key..."
              className="w-full px-3 py-2 text-sm bg-surface dark:bg-surface-800 border border-surface-400 dark:border-surface-600 rounded-lg focus:outline-none focus:border-primary dark:focus:border-primary-300 focus:ring-2 focus:ring-primary-100 dark:focus:ring-primary-800"
            />
          </div>

          {/* Ollama Settings */}
          <div className="grid grid-cols-2 gap-2">
            <div>
              <label className="text-xs text-surface-800 dark:text-surface-400 mb-1 block">Ollama Endpoint</label>
              <input
                type="text"
                value={apiKeys.ollamaEndpoint}
                onChange={(e) => setApiKeys(prev => ({ ...prev, ollamaEndpoint: e.target.value }))}
                placeholder="http://localhost:11434"
                className="w-full px-3 py-2 text-sm bg-surface dark:bg-surface-800 border border-surface-400 dark:border-surface-600 rounded-lg focus:outline-none focus:border-primary dark:focus:border-primary-300 focus:ring-2 focus:ring-primary-100 dark:focus:ring-primary-800"
              />
            </div>
            <div>
              <label className="text-xs text-surface-800 dark:text-surface-400 mb-1 block">Ollama Model</label>
              <input
                type="text"
                value={apiKeys.ollamaModel}
                onChange={(e) => setApiKeys(prev => ({ ...prev, ollamaModel: e.target.value }))}
                placeholder="llama3.2"
                className="w-full px-3 py-2 text-sm bg-surface dark:bg-surface-800 border border-surface-400 dark:border-surface-600 rounded-lg focus:outline-none focus:border-primary dark:focus:border-primary-300 focus:ring-2 focus:ring-primary-100 dark:focus:ring-primary-800"
              />
            </div>
          </div>
        </div>
      )}

      {/* Provider Selection */}
      <div className="p-3 border-b border-surface-300 dark:border-surface-600">
        <div className="flex gap-2">
          {PROVIDERS.map((p) => (
            <button
              key={p.id}
              onClick={() => setProvider(p.id)}
              className={`flex-1 px-3 py-2.5 rounded-xl text-xs font-medium transition-all ${
                provider === p.id
                  ? 'bg-primary-100 dark:bg-primary-800 text-primary dark:text-primary-300 border border-primary dark:border-primary-300'
                  : 'bg-surface-100 dark:bg-surface-700 text-surface-800 dark:text-surface-400 border border-transparent hover:bg-surface-200 dark:hover:bg-surface-600'
              }`}
              title={p.description}
            >
              <span className="mr-1">{p.icon}</span>
              {p.name}
            </button>
          ))}
        </div>
      </div>

      {/* Translate Button */}
      <div className="p-4">
        <button
          onClick={translate}
          disabled={!currentSegment || isTranslating}
          className={`w-full flex items-center justify-center gap-2 px-4 py-3 rounded-full font-medium text-sm transition-all ${
            !currentSegment || isTranslating
              ? 'bg-surface-300 dark:bg-surface-600 text-surface-700 dark:text-surface-500 cursor-not-allowed'
              : 'bg-primary dark:bg-primary-300 text-white dark:text-primary-900 hover:bg-primary-dark dark:hover:bg-primary-400 active:bg-primary-800 shadow-md hover:shadow-lg'
          }`}
        >
          {isTranslating ? (
            <>
              <RefreshOutlinedIcon sx={{ fontSize: 18 }} className="animate-spin" />
              Translating...
            </>
          ) : (
            <>
              <TranslateOutlinedIcon sx={{ fontSize: 18 }} />
              Translate with {PROVIDERS.find(p => p.id === provider)?.name}
            </>
          )}
        </button>
      </div>

      {/* Result / Error Display */}
      <div className="flex-1 overflow-y-auto px-4 pb-4">
        {mtError && (
          <div className="flex items-start gap-2 p-4 rounded-2xl bg-error-container dark:bg-error-dark/30 border border-error/30 dark:border-error-light/30 text-error dark:text-error-light">
            <ErrorOutlineIcon sx={{ fontSize: 18 }} className="mt-0.5 shrink-0" />
            <div className="flex-1">
              <div className="font-medium text-sm">Translation failed</div>
              <div className="text-xs mt-1 opacity-80">{mtError}</div>
              <button
                onClick={translate}
                disabled={isTranslating}
                className="mt-2 flex items-center gap-1 px-3 py-1.5 text-xs font-medium bg-error/20 dark:bg-error-light/20 hover:bg-error/30 dark:hover:bg-error-light/30 rounded-full transition-colors"
              >
                <RefreshOutlinedIcon sx={{ fontSize: 14 }} className={isTranslating ? 'animate-spin' : ''} />
                Retry
              </button>
            </div>
          </div>
        )}

        {currentResult && (
          <div 
            className={`group rounded-2xl border overflow-hidden transition-all cursor-pointer ${
              isStale 
                ? 'border-surface-400 dark:border-surface-600 bg-surface-100 dark:bg-surface-700 opacity-60' 
                : 'border-surface-400 dark:border-surface-600 bg-surface dark:bg-surface-800 hover:border-primary dark:hover:border-primary-300 hover:shadow-md'
            }`}
            onClick={handleInsert}
          >
            {/* Result header */}
            <div className="flex items-center justify-between px-4 py-2.5 bg-surface-100 dark:bg-surface-700 border-b border-surface-300 dark:border-surface-600">
              <div className="flex items-center gap-2">
                <CheckCircleOutlinedIcon sx={{ fontSize: 16 }} className="text-success dark:text-success-light" />
                <span className="text-[10px] font-bold text-white bg-primary dark:bg-primary-300 dark:text-primary-900 px-2 py-0.5 rounded-full">
                  MT
                </span>
                <span className="text-[10px] text-surface-700 dark:text-surface-500 uppercase">
                  {currentResult.provider}
                </span>
                {isStale && (
                  <span className="text-[10px] text-error dark:text-error-light font-medium">
                    (outdated)
                  </span>
                )}
              </div>
              <div className="flex items-center gap-1">
                {isStale && (
                  <button 
                    className="text-primary dark:text-primary-300 hover:bg-primary-100 dark:hover:bg-primary-800 p-1 rounded-full transition-colors"
                    title="Re-translate current segment"
                    onClick={(e) => {
                      e.stopPropagation();
                      translate();
                    }}
                    disabled={isTranslating}
                  >
                    <RefreshOutlinedIcon sx={{ fontSize: 16 }} className={isTranslating ? 'animate-spin' : ''} />
                  </button>
                )}
                <button 
                  className="text-surface-800 dark:text-surface-400 hover:text-primary dark:hover:text-primary-300 opacity-0 group-hover:opacity-100 transition-opacity p-1 rounded-full hover:bg-primary-100 dark:hover:bg-primary-800"
                  title="Insert (Ctrl+M)"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleInsert();
                  }}
                >
                  <ContentPasteOutlinedIcon sx={{ fontSize: 16 }} />
                </button>
              </div>
            </div>

            {/* Translation result */}
            <div className="p-4 text-sm">
              <div className="text-surface-900 dark:text-surface-100 leading-relaxed">
                {currentResult.translated_text}
              </div>
              
              {/* Confidence indicator */}
              {currentResult.confidence !== undefined && (
                <div className="mt-3 flex items-center gap-2">
                  <div className="flex-1 h-1 bg-surface-300 dark:bg-surface-600 rounded-full overflow-hidden">
                    <div 
                      className="h-full bg-primary dark:bg-primary-300 rounded-full transition-all"
                      style={{ width: `${currentResult.confidence * 100}%` }}
                    />
                  </div>
                  <span className="text-[10px] text-surface-700 dark:text-surface-500">
                    {Math.round(currentResult.confidence * 100)}% confident
                  </span>
                </div>
              )}

              {/* Alternatives */}
              {currentResult.alternatives && currentResult.alternatives.length > 0 && (
                <div className="mt-3 pt-3 border-t border-surface-300 dark:border-surface-600">
                  <div className="text-[10px] text-surface-700 dark:text-surface-500 uppercase tracking-wide mb-2">
                    Alternatives
                  </div>
                  <div className="space-y-1">
                    {currentResult.alternatives.map((alt: string, idx: number) => (
                      <button
                        key={idx}
                        onClick={(e) => {
                          e.stopPropagation();
                          insertMatch(alt);
                        }}
                        className="block w-full text-left text-xs text-surface-800 dark:text-surface-400 hover:text-primary dark:hover:text-primary-300 hover:bg-surface-100 dark:hover:bg-surface-700 px-2 py-1.5 rounded-lg transition-colors"
                      >
                        {alt}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {/* Empty state */}
        {!currentResult && !mtError && !isTranslating && (
          <div className="flex flex-col items-center justify-center h-48 text-surface-700 dark:text-surface-500">
            <TranslateOutlinedIcon sx={{ fontSize: 40, opacity: 0.3 }} className="mb-3" />
            <p className="text-sm">No translation yet</p>
            <p className="text-xs mt-1 opacity-60">
              Select a segment and click Translate
            </p>
          </div>
        )}
      </div>
    </div>
  );
}

export default MTPanel;
