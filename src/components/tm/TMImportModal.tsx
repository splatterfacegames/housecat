/**
 * TM Import Modal Component
 *
 * Modal for importing TMX files with progress indicator.
 * Listens to Tauri events for real-time progress updates.
 */

import { useState, useEffect, useCallback, type CSSProperties } from 'react';
import { listen, openDialog } from '../../lib/tauri';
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

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '24px',
};

const dropzoneStyle: CSSProperties = {
  border: '2px dashed var(--hc-border)',
  borderRadius: '12px',
  padding: '32px',
  textAlign: 'center',
  cursor: 'pointer',
  transition: 'all 0.2s ease',
};

const dropzoneWithFileStyle: CSSProperties = {
  ...dropzoneStyle,
  borderColor: 'var(--hc-primary)',
  backgroundColor: 'var(--hc-primary-subtle)',
};

const dropzoneDisabledStyle: CSSProperties = {
  ...dropzoneStyle,
  cursor: 'not-allowed',
  opacity: 0.5,
};

const dropzoneContentStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'center',
  gap: '12px',
};

const iconStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
};

const iconSelectedStyle: CSSProperties = {
  color: 'var(--hc-primary)',
};

const fileNameStyle: CSSProperties = {
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const helpTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
  marginTop: '4px',
};

const progressContainerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '12px',
};

const progressHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  fontSize: '14px',
};

const progressMessageStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
};

const progressPercentStyle: CSSProperties = {
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const progressBarContainerStyle: CSSProperties = {
  width: '100%',
  height: '8px',
  backgroundColor: 'var(--hc-bg-hover)',
  borderRadius: '4px',
  overflow: 'hidden',
};

const progressBarStyle: CSSProperties = {
  height: '100%',
  backgroundColor: 'var(--hc-primary)',
  borderRadius: '4px',
  transition: 'width 0.3s ease',
};

const progressCountStyle: CSSProperties = {
  fontSize: '14px',
  textAlign: 'center',
  color: 'var(--hc-text-muted)',
};

const completeContainerStyle: CSSProperties = {
  textAlign: 'center',
  padding: '24px 0',
};

const completeIconStyle: CSSProperties = {
  color: 'var(--hc-success)',
  marginBottom: '16px',
};

const completeTitleStyle: CSSProperties = {
  fontSize: '18px',
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const completeSubtitleStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
  marginTop: '8px',
};

const errorContainerStyle: CSSProperties = {
  padding: '16px',
  backgroundColor: 'rgba(239, 68, 68, 0.1)',
  border: '1px solid var(--hc-error)',
  borderRadius: '8px',
};

const errorTitleStyle: CSSProperties = {
  color: 'var(--hc-error)',
  fontWeight: 500,
};

const errorMessageStyle: CSSProperties = {
  color: 'var(--hc-error)',
  fontSize: '14px',
  marginTop: '4px',
  opacity: 0.8,
};

const cancelButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '8px',
  backgroundColor: 'var(--hc-bg-secondary)',
  color: 'var(--hc-text)',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const primaryButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '8px',
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const disabledStyle: CSSProperties = {
  opacity: 0.5,
  cursor: 'not-allowed',
};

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
    let unlisten: (() => void) | null = null;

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
      const selected = await openDialog({
        multiple: false,
        filters: [
          {
            name: 'Translation Memory & Bilingual Files',
            extensions: ['tmx', 'xlsx', 'xliff', 'xlf', 'sdlxliff', 'po', 'properties', 'resx', 'yaml', 'yml', 'lua'],
          },
          { name: 'TMX', extensions: ['tmx'] },
          { name: 'Spreadsheet', extensions: ['xlsx'] },
          { name: 'All Files', extensions: ['*'] },
        ],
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
      const isTmx = filePath.toLowerCase().endsWith('.tmx');
      const count = isTmx
        ? await tmApi.importTmx(tmId, filePath)
        : await tmApi.importBilingual(tmId, filePath);
      setState('complete');
      toast.success(`Imported ${count} translation units`);
      onImportComplete?.(count);
    } catch (err) {
      console.error('Import error:', err);
      setError(typeof err === 'string' ? err : 'Import failed');
      setState('error');
      toast.error('Failed to import file');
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
      title={`Import into "${tmName}"`}
      size="md"
      closeOnOverlayClick={state !== 'importing'}
      closeOnEscape={state !== 'importing'}
      footer={
        state === 'complete' ? (
          <button
            type="button"
            onClick={handleClose}
            style={primaryButtonStyle}
            onMouseEnter={(e) => {
              e.currentTarget.style.opacity = '0.9';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.opacity = '1';
            }}
          >
            Done
          </button>
        ) : state !== 'importing' ? (
          <>
            <button
              type="button"
              onClick={handleClose}
              style={cancelButtonStyle}
              onMouseEnter={(e) => {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={handleImport}
              disabled={!filePath}
              style={!filePath ? { ...primaryButtonStyle, ...disabledStyle } : primaryButtonStyle}
              onMouseEnter={(e) => {
                if (filePath) {
                  e.currentTarget.style.opacity = '0.9';
                }
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.opacity = !filePath ? '0.5' : '1';
              }}
            >
              Import
            </button>
          </>
        ) : null
      }
    >
      <div style={containerStyle}>
        {/* File Selection */}
        {state !== 'complete' && (
          <div
            onClick={state === 'importing' ? undefined : handleSelectFile}
            style={
              state === 'importing'
                ? dropzoneDisabledStyle
                : filePath
                  ? dropzoneWithFileStyle
                  : dropzoneStyle
            }
            onMouseEnter={(e) => {
              if (state !== 'importing' && !filePath) {
                e.currentTarget.style.borderColor = 'var(--hc-primary)';
                e.currentTarget.style.backgroundColor = 'var(--hc-primary-subtle)';
              }
            }}
            onMouseLeave={(e) => {
              if (!filePath) {
                e.currentTarget.style.borderColor = 'var(--hc-border)';
                e.currentTarget.style.backgroundColor = 'transparent';
              }
            }}
          >
            {filePath ? (
              <div style={dropzoneContentStyle}>
                <InsertDriveFileOutlinedIcon sx={{ fontSize: 48 }} style={iconSelectedStyle} />
                <div>
                  <p style={fileNameStyle}>{filename}</p>
                  <p style={helpTextStyle}>
                    Click to select a different file
                  </p>
                </div>
              </div>
            ) : (
              <div style={dropzoneContentStyle}>
                <UploadFileOutlinedIcon sx={{ fontSize: 48 }} style={iconStyle} />
                <div>
                  <p style={fileNameStyle}>Select File</p>
                  <p style={helpTextStyle}>
                    TMX, spreadsheet (.xlsx), XLIFF, PO and other bilingual files
                  </p>
                </div>
              </div>
            )}
          </div>
        )}

        {/* Progress */}
        {state === 'importing' && progress && (
          <div style={progressContainerStyle}>
            <div style={progressHeaderStyle}>
              <span style={progressMessageStyle}>{progress.message}</span>
              <span style={progressPercentStyle}>{progress.percentage}%</span>
            </div>
            <div style={progressBarContainerStyle}>
              <div
                style={{ ...progressBarStyle, width: `${progress.percentage}%` }}
              />
            </div>
            {progress.total > 0 && (
              <p style={progressCountStyle}>
                {progress.processed.toLocaleString()} / {progress.total.toLocaleString()} units
              </p>
            )}
          </div>
        )}

        {/* Complete State */}
        {state === 'complete' && progress && (
          <div style={completeContainerStyle}>
            <CheckCircleOutlineIcon sx={{ fontSize: 64 }} style={completeIconStyle} />
            <p style={completeTitleStyle}>
              Import Complete!
            </p>
            <p style={completeSubtitleStyle}>
              Successfully imported {progress.total.toLocaleString()} translation units
            </p>
          </div>
        )}

        {/* Error State */}
        {state === 'error' && error && (
          <div style={errorContainerStyle}>
            <p style={errorTitleStyle}>Import Failed</p>
            <p style={errorMessageStyle}>{error}</p>
          </div>
        )}
      </div>
    </Modal>
  );
}

export default TMImportModal;
