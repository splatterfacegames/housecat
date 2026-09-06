/**
 * Restore Translations Dialog
 *
 * Allows restoring translations from a historical commit to current segments.
 * Matches by source text to handle file format changes (e.g., XLIFF 1.2 -> 2.0).
 */

import { useState, useEffect } from 'react';
import { gitApi } from '../../lib/api';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import type {
  CommitInfo,
  ExtractedTranslations,
  ApplyTranslationsResult,
  ProjectFile,
} from '../../types';
import {
  X as XMarkIcon,
  RefreshCw as ArrowPathIcon,
  CircleCheck as CheckCircleIcon,
  TriangleAlert as ExclamationTriangleIcon,
  FileText as DocumentTextIcon,
} from 'lucide-react';

interface RestoreTranslationsDialogProps {
  commit: CommitInfo;
  onClose: () => void;
  onComplete: () => void;
}

interface FileWithTranslations {
  path: string;
  filename: string;
  extracted?: ExtractedTranslations | undefined;
  isLoading: boolean;
  error?: string | undefined;
}

export function RestoreTranslationsDialog({
  commit,
  onClose,
  onComplete,
}: RestoreTranslationsDialogProps) {
  const { currentProject, files } = useProjectStore();
  const { loadSegments } = useEditorStore();
  const [changedFiles, setChangedFiles] = useState<FileWithTranslations[]>([]);
  const [isLoadingFiles, setIsLoadingFiles] = useState(true);
  const [selectedSourceFile, setSelectedSourceFile] = useState<string | null>(null);
  const [selectedTargetFile, setSelectedTargetFile] = useState<ProjectFile | null>(null);
  const [overwriteExisting, setOverwriteExisting] = useState(false);
  const [isApplying, setIsApplying] = useState(false);
  const [result, setResult] = useState<ApplyTranslationsResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Load files changed in this commit
  useEffect(() => {
    if (!currentProject) return;

    const loadFiles = async () => {
      setIsLoadingFiles(true);
      try {
        // Get diff between this commit and its parent
        // (empty string = empty tree, so a root commit shows all its files)
        const parentId = commit.parent_ids[0] || '';
        const diff = await gitApi.compare(currentProject.path, parentId, commit.id);

        // Filter to files that might contain translations
        const translationFiles = diff.files
          .filter((f) => {
            const ext = f.filename.split('.').pop()?.toLowerCase();
            return ['xlf', 'xliff', 'json', 'po', 'srt', 'vtt', 'yaml', 'yml'].includes(ext || '');
          })
          .map((f) => ({
            path: f.filename,
            filename: f.filename.split('/').pop() || f.filename,
            isLoading: false,
          }));

        setChangedFiles(translationFiles);
      } catch (err) {
        console.error('Failed to load changed files:', err);
        setError(`Failed to load files: ${err}`);
      } finally {
        setIsLoadingFiles(false);
      }
    };

    loadFiles();
  }, [currentProject, commit]);

  // Extract translations when source file is selected
  useEffect(() => {
    if (!selectedSourceFile || !currentProject) return;

    const extractTranslations = async () => {
      setChangedFiles((prev) =>
        prev.map((f) =>
          f.path === selectedSourceFile ? { ...f, isLoading: true, error: undefined } : f
        )
      );

      try {
        const extracted = await gitApi.extractTranslations(
          currentProject.id,
          commit.id,
          selectedSourceFile
        );

        setChangedFiles((prev) =>
          prev.map((f) =>
            f.path === selectedSourceFile ? { ...f, isLoading: false, extracted } : f
          )
        );
      } catch (err) {
        setChangedFiles((prev) =>
          prev.map((f) =>
            f.path === selectedSourceFile
              ? { ...f, isLoading: false, error: `${err}` }
              : f
          )
        );
      }
    };

    extractTranslations();
  }, [selectedSourceFile, currentProject, commit]);

  const handleApply = async () => {
    const sourceFile = changedFiles.find((f) => f.path === selectedSourceFile);
    if (!sourceFile?.extracted || !selectedTargetFile) return;

    const projectId = currentProject?.id;
    const isCurrentProject = () => useProjectStore.getState().currentProject?.id === projectId &&
      !useProjectStore.getState().isTransitioning;
    if (!projectId || selectedTargetFile.project_id !== projectId || !isCurrentProject()) return;

    setIsApplying(true);
    setError(null);

    try {
      const applyResult = await gitApi.applyHistoricalTranslations(
        selectedTargetFile.id,
        sourceFile.extracted.translations,
        overwriteExisting
      );

      if (!isCurrentProject()) return;
      setResult(applyResult);

      // Reload segments only if we updated the file open in the editor —
      // loadSegments swaps the editor contents without changing currentFile
      if (applyResult.updated_count > 0 && useProjectStore.getState().currentFile?.id === selectedTargetFile.id) {
        await loadSegments(selectedTargetFile.id);
      }
    } catch (err) {
      if (isCurrentProject()) setError(`Failed to apply translations: ${err}`);
    } finally {
      setIsApplying(false);
    }
  };

  const selectedExtracted = changedFiles.find((f) => f.path === selectedSourceFile)?.extracted;

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        backgroundColor: 'rgba(0, 0, 0, 0.5)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        zIndex: 1000,
      }}
      onClick={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        style={{
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '12px',
          width: '600px',
          maxHeight: '80vh',
          display: 'flex',
          flexDirection: 'column',
          boxShadow: '0 20px 40px rgba(0, 0, 0, 0.2)',
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: '16px 20px',
            borderBottom: '1px solid var(--hc-border)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <div>
            <h2 style={{ margin: 0, fontSize: '18px', fontWeight: 600 }}>
              Restore Translations
            </h2>
            <p style={{ margin: '4px 0 0', fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
              From commit {commit.short_id}: {commit.message.split('\n')[0]}
            </p>
          </div>
          <button
            onClick={onClose}
            style={{
              background: 'none',
              border: 'none',
              cursor: 'pointer',
              padding: '4px',
              color: 'var(--hc-text-subtle)',
            }}
          >
            <XMarkIcon aria-hidden="true" style={{ width: '20px', height: '20px' }} />
          </button>
        </div>

        {/* Content */}
        <div style={{ flex: 1, overflow: 'auto', padding: '20px' }}>
          {result ? (
            // Show result
            <div style={{ textAlign: 'center', padding: '20px' }}>
              <CheckCircleIcon aria-hidden="true"
                style={{
                  width: '48px',
                  height: '48px',
                  color: 'var(--hc-success)',
                  margin: '0 auto 16px',
                }}
              />
              <h3 style={{ margin: '0 0 8px', fontSize: '16px' }}>
                Translations Restored
              </h3>
              <p style={{ margin: '0 0 16px', color: 'var(--hc-text-subtle)' }}>
                {result.updated_count} segment{result.updated_count !== 1 ? 's' : ''} updated
              </p>
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: '1fr 1fr 1fr',
                  gap: '12px',
                  textAlign: 'center',
                }}
              >
                <div
                  style={{
                    padding: '12px',
                    backgroundColor: 'var(--hc-bg)',
                    borderRadius: '8px',
                  }}
                >
                  <div style={{ fontSize: '24px', fontWeight: 600, color: 'var(--hc-success)' }}>
                    {result.matched_count}
                  </div>
                  <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                    Matched
                  </div>
                </div>
                <div
                  style={{
                    padding: '12px',
                    backgroundColor: 'var(--hc-bg)',
                    borderRadius: '8px',
                  }}
                >
                  <div style={{ fontSize: '24px', fontWeight: 600, color: 'var(--hc-primary)' }}>
                    {result.updated_count}
                  </div>
                  <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                    Updated
                  </div>
                </div>
                <div
                  style={{
                    padding: '12px',
                    backgroundColor: 'var(--hc-bg)',
                    borderRadius: '8px',
                  }}
                >
                  <div style={{ fontSize: '24px', fontWeight: 600, color: 'var(--hc-warning)' }}>
                    {result.unmatched_count}
                  </div>
                  <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                    Unmatched
                  </div>
                </div>
              </div>
              <button
                onClick={() => {
                  onComplete();
                  onClose();
                }}
                style={{
                  marginTop: '20px',
                  padding: '10px 24px',
                  fontSize: '14px',
                  fontWeight: 500,
                  backgroundColor: 'var(--hc-primary)',
                  color: 'white',
                  border: 'none',
                  borderRadius: '6px',
                  cursor: 'pointer',
                }}
              >
                Done
              </button>
            </div>
          ) : (
            <>
              {isLoadingFiles ? (
                <div style={{ textAlign: 'center', padding: '40px', color: 'var(--hc-text-subtle)' }}>
                  <ArrowPathIcon aria-hidden="true"
                    style={{ width: '32px', height: '32px', animation: 'spin 1s linear infinite' }}
                  />
                  <p style={{ marginTop: '12px' }}>Loading files...</p>
                </div>
              ) : changedFiles.length === 0 ? (
                <div style={{ textAlign: 'center', padding: '40px', color: 'var(--hc-text-subtle)' }}>
                  <DocumentTextIcon aria-hidden="true" style={{ width: '48px', height: '48px', margin: '0 auto 12px' }} />
                  <p>No translation files found in this commit</p>
                </div>
              ) : (
                <>
                  {/* Step 1: Select source file */}
                  <div style={{ marginBottom: '20px' }}>
                    <label
                      style={{
                        display: 'block',
                        fontSize: '13px',
                        fontWeight: 500,
                        marginBottom: '8px',
                        color: 'var(--hc-text)',
                      }}
                    >
                      1. Select source file (from commit)
                    </label>
                    <select
                      value={selectedSourceFile || ''}
                      onChange={(e) => {
                        setSelectedSourceFile(e.target.value || null);
                        setSelectedTargetFile(null);
                        setResult(null);
                      }}
                      style={{
                        width: '100%',
                        padding: '10px 12px',
                        fontSize: '14px',
                        border: '1px solid var(--hc-border)',
                        borderRadius: '6px',
                        backgroundColor: 'var(--hc-bg)',
                        color: 'var(--hc-text)',
                      }}
                    >
                      <option value="">Select a file...</option>
                      {changedFiles.map((f) => (
                        <option key={f.path} value={f.path}>
                          {f.path}
                        </option>
                      ))}
                    </select>
                  </div>

                  {/* Show extraction status */}
                  {selectedSourceFile && (
                    <div style={{ marginBottom: '20px' }}>
                      {changedFiles.find((f) => f.path === selectedSourceFile)?.isLoading ? (
                        <div
                          style={{
                            padding: '16px',
                            backgroundColor: 'var(--hc-bg)',
                            borderRadius: '8px',
                            display: 'flex',
                            alignItems: 'center',
                            gap: '12px',
                          }}
                        >
                          <ArrowPathIcon aria-hidden="true"
                            style={{
                              width: '20px',
                              height: '20px',
                              animation: 'spin 1s linear infinite',
                            }}
                          />
                          Extracting translations...
                        </div>
                      ) : selectedExtracted ? (
                        <div
                          style={{
                            padding: '16px',
                            backgroundColor: 'var(--hc-bg)',
                            borderRadius: '8px',
                          }}
                        >
                          <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                            <span>Total segments:</span>
                            <strong>{selectedExtracted.total_segments}</strong>
                          </div>
                          <div
                            style={{
                              display: 'flex',
                              justifyContent: 'space-between',
                              marginTop: '4px',
                            }}
                          >
                            <span>With translations:</span>
                            <strong style={{ color: 'var(--hc-success)' }}>
                              {selectedExtracted.translated_segments}
                            </strong>
                          </div>
                        </div>
                      ) : (
                        changedFiles.find((f) => f.path === selectedSourceFile)?.error && (
                          <div
                            style={{
                              padding: '16px',
                              backgroundColor: 'var(--hc-error-bg)',
                              borderRadius: '8px',
                              color: 'var(--hc-error)',
                              display: 'flex',
                              alignItems: 'center',
                              gap: '12px',
                            }}
                          >
                            <ExclamationTriangleIcon aria-hidden="true" style={{ width: '20px', height: '20px' }} />
                            {changedFiles.find((f) => f.path === selectedSourceFile)?.error}
                          </div>
                        )
                      )}
                    </div>
                  )}

                  {/* Step 2: Select target file */}
                  {selectedExtracted && selectedExtracted.translated_segments > 0 && (
                    <div style={{ marginBottom: '20px' }}>
                      <label
                        style={{
                          display: 'block',
                          fontSize: '13px',
                          fontWeight: 500,
                          marginBottom: '8px',
                          color: 'var(--hc-text)',
                        }}
                      >
                        2. Select target file (in current project)
                      </label>
                      <select
                        value={selectedTargetFile?.id || ''}
                        onChange={(e) => {
                          const file = files.find((f) => f.id === e.target.value);
                          setSelectedTargetFile(file || null);
                        }}
                        style={{
                          width: '100%',
                          padding: '10px 12px',
                          fontSize: '14px',
                          border: '1px solid var(--hc-border)',
                          borderRadius: '6px',
                          backgroundColor: 'var(--hc-bg)',
                          color: 'var(--hc-text)',
                        }}
                      >
                        <option value="">Select a file...</option>
                        {files.map((f) => (
                          <option key={f.id} value={f.id}>
                            {f.relative_path.replace(/\\/g, '/')}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}

                  {/* Step 3: Options */}
                  {selectedTargetFile && (
                    <div style={{ marginBottom: '20px' }}>
                      <label
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          gap: '8px',
                          fontSize: '14px',
                          cursor: 'pointer',
                        }}
                      >
                        <input
                          type="checkbox"
                          checked={overwriteExisting}
                          onChange={(e) => setOverwriteExisting(e.target.checked)}
                          style={{ width: '16px', height: '16px' }}
                        />
                        Overwrite existing translations
                      </label>
                      <p
                        style={{
                          margin: '4px 0 0 24px',
                          fontSize: '12px',
                          color: 'var(--hc-text-subtle)',
                        }}
                      >
                        If unchecked, only empty segments will be filled
                      </p>
                    </div>
                  )}

                  {error && (
                    <div
                      style={{
                        padding: '12px',
                        backgroundColor: 'var(--hc-error-bg)',
                        borderRadius: '8px',
                        color: 'var(--hc-error)',
                        marginBottom: '20px',
                      }}
                    >
                      {error}
                    </div>
                  )}
                </>
              )}
            </>
          )}
        </div>

        {/* Footer */}
        {!result && (
          <div
            style={{
              padding: '16px 20px',
              borderTop: '1px solid var(--hc-border)',
              display: 'flex',
              justifyContent: 'flex-end',
              gap: '12px',
            }}
          >
            <button
              onClick={onClose}
              style={{
                padding: '10px 20px',
                fontSize: '14px',
                fontWeight: 500,
                backgroundColor: 'transparent',
                color: 'var(--hc-text)',
                border: '1px solid var(--hc-border)',
                borderRadius: '6px',
                cursor: 'pointer',
              }}
            >
              Cancel
            </button>
            <button
              onClick={handleApply}
              disabled={!selectedTargetFile || !selectedExtracted || isApplying}
              style={{
                padding: '10px 20px',
                fontSize: '14px',
                fontWeight: 500,
                backgroundColor: 'var(--hc-primary)',
                color: 'white',
                border: 'none',
                borderRadius: '6px',
                cursor:
                  !selectedTargetFile || !selectedExtracted || isApplying
                    ? 'not-allowed'
                    : 'pointer',
                opacity: !selectedTargetFile || !selectedExtracted || isApplying ? 0.5 : 1,
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
              }}
            >
              {isApplying && (
                <ArrowPathIcon aria-hidden="true"
                  style={{ width: '16px', height: '16px', animation: 'spin 1s linear infinite' }}
                />
              )}
              {isApplying ? 'Applying...' : 'Restore Translations'}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
