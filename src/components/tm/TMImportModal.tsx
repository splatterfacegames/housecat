/**
 * TM Import Modal Component
 * 
 * Modal for importing TMX files with progress indicator.
 * Listens to Tauri events for real-time progress updates.
 */

import { useState, useEffect, useCallback } from 'react';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { Modal } from '../ui/Modal';
import { toast } from '../ui/Toast';
import { tmApi } from '../../lib/api';

// MUI Icons
import UploadFileOutlinedIcon from '@mui/icons-material/UploadFileOutlined';
import InsertDriveFileOutlinedIcon from '@mui/icons-material/InsertDriveFileOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';

interface TmImportModalProps {
  isOpen: boolean;
  onClose: () => void;
  tmId: string;
  tmName: string;
  onImportComplete?: (count: number) => void;
}

interface TmImportProgress {
  processed: number;
  total: number;
  percentage: number;
  message: string;
}

type ImportState = 'idle' | 'selecting' | 'importing' | 'complete' | 'error';

export function TMImportModal({
  isOpen,
  onClose,
  tmId,
  tmName,
  onImportComplete,
}: TmImportModalProps) {
  const [state, setState] = useState<ImportState>('idle');
  const [filePath, setFilePath] = useState<string | null>(null);
  const [progress, setProgress] = useState<TmImportProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Reset state when modal opens
  useEffect(() => {
    if (isOpen) {
      setState('idle');
      setFilePath(null);
      setProgress(null);
      setError(null);
    }
  }, [isOpen]);

  // Listen for progress events
  useEffect(() => {
    let unlisten: UnlistenFn | null = null;

    if (isOpen && state === 'importing') {
      listen<TmImportProgress>('tm-import-progress', (event) => {
        setProgress(event.payload);
        
        if (event.payload.percentage >= 100) {
          setState('complete');
        }
      }).then((fn) => {
        unlisten = fn;
      });
    }

    return () => {
      if (unlisten) {
        unlisten();
      }
    };
  }, [isOpen, state]);

  // Select file handler
  const handleSelectFile = useCallback(async () => {
    setState('selecting');
    
    try {
      const selected = await open({
        multiple: false,
        filters: [{
          name: 'TMX Files',
          extensions: ['tmx'],
        }],
      });

      if (selected && typeof selected === 'string') {
        setFilePath(selected);
        setState('idle');
      } else {
        setState('idle');
      }
    } catch (err) {
      console.error('File selection error:', err);
      setState('idle');
    }
  }, []);

  // Import handler
  const handleImport = useCallback(async () => {
    if (!filePath) return;

    setState('importing');
    setProgress({ processed: 0, total: 0, percentage: 0, message: 'Starting import...' });
    setError(null);

    try {
      const count = await tmApi.importTmx(tmId, filePath);
      setState('complete');
      toast.success(`Imported ${count} translation units`);
      onImportComplete?.(count);
    } catch (err) {
      console.error('Import error:', err);
      setError(typeof err === 'string' ? err : 'Import failed');
      setState('error');
      toast.error('Failed to import TMX file');
    }
  }, [filePath, tmId, onImportComplete]);

  // Close handler
  const handleClose = useCallback(() => {
    if (state !== 'importing') {
      onClose();
    }
  }, [state, onClose]);

  // Get filename from path
  const filename = filePath?.split(/[/\\]/).pop() ?? null;

  return (
    <Modal
      isOpen={isOpen}
      onClose={handleClose}
      title={`Import TMX to "${tmName}"`}
      size="md"
      closeOnOverlayClick={state !== 'importing'}
      closeOnEscape={state !== 'importing'}
      footer={
        state === 'complete' ? (
          <button
            type="button"
            onClick={handleClose}
            className="
              px-4 py-2 text-sm font-medium rounded-lg
              bg-primary text-white hover:bg-primary-dark
              transition-colors duration-150
            "
          >
            Done
          </button>
        ) : state !== 'importing' ? (
          <>
            <button
              type="button"
              onClick={handleClose}
              className="
                px-4 py-2 text-sm font-medium rounded-lg
                text-surface-onSurface bg-surface-container
                hover:bg-surface-containerHigh
                transition-colors duration-150
              "
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={handleImport}
              disabled={!filePath}
              className="
                px-4 py-2 text-sm font-medium rounded-lg
                bg-primary text-white hover:bg-primary-dark
                disabled:opacity-50 disabled:cursor-not-allowed
                transition-colors duration-150
              "
            >
              Import
            </button>
          </>
        ) : null
      }
    >
      <div className="space-y-6">
        {/* File Selection */}
        {state !== 'complete' && (
          <div
            onClick={state === 'importing' ? undefined : handleSelectFile}
            className={`
              border-2 border-dashed rounded-xl p-8 text-center transition-all
              ${state === 'importing' ? 'cursor-not-allowed opacity-50' : 'cursor-pointer hover:border-primary hover:bg-primary/5'}
              ${filePath ? 'border-primary bg-primary/5' : 'border-outline-variant'}
            `}
          >
            {filePath ? (
              <div className="flex flex-col items-center gap-3">
                <InsertDriveFileOutlinedIcon sx={{ fontSize: 48 }} className="text-primary" />
                <div>
                  <p className="font-medium text-surface-onSurface">{filename}</p>
                  <p className="text-sm text-surface-onSurfaceVariant mt-1">
                    Click to select a different file
                  </p>
                </div>
              </div>
            ) : (
              <div className="flex flex-col items-center gap-3">
                <UploadFileOutlinedIcon sx={{ fontSize: 48 }} className="text-surface-onSurfaceVariant" />
                <div>
                  <p className="font-medium text-surface-onSurface">Select TMX File</p>
                  <p className="text-sm text-surface-onSurfaceVariant mt-1">
                    Click to browse for a .tmx file
                  </p>
                </div>
              </div>
            )}
          </div>
        )}

        {/* Progress */}
        {state === 'importing' && progress && (
          <div className="space-y-3">
            <div className="flex items-center justify-between text-sm">
              <span className="text-surface-onSurfaceVariant">{progress.message}</span>
              <span className="font-medium text-surface-onSurface">{progress.percentage}%</span>
            </div>
            <div className="w-full h-2 bg-surface-containerHigh rounded-full overflow-hidden">
              <div
                className="h-full bg-primary rounded-full transition-all duration-300 ease-out"
                style={{ width: `${progress.percentage}%` }}
              />
            </div>
            {progress.total > 0 && (
              <p className="text-sm text-center text-surface-onSurfaceVariant">
                {progress.processed.toLocaleString()} / {progress.total.toLocaleString()} units
              </p>
            )}
          </div>
        )}

        {/* Complete State */}
        {state === 'complete' && progress && (
          <div className="text-center py-6">
            <CheckCircleOutlineIcon sx={{ fontSize: 64 }} className="text-success mx-auto mb-4" />
            <p className="text-lg font-medium text-surface-onSurface">
              Import Complete!
            </p>
            <p className="text-surface-onSurfaceVariant mt-2">
              Successfully imported {progress.total.toLocaleString()} translation units
            </p>
          </div>
        )}

        {/* Error State */}
        {state === 'error' && error && (
          <div className="p-4 bg-error/10 border border-error rounded-lg">
            <p className="text-error font-medium">Import Failed</p>
            <p className="text-error/80 text-sm mt-1">{error}</p>
          </div>
        )}
      </div>
    </Modal>
  );
}

export default TMImportModal;
