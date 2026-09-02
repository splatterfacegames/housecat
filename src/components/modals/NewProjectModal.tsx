/**
 * New Project Modal
 *
 * Clean Atlassian-style dialog for creating a new translation project.
 */

import { useEffect, useRef, useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import CloseIcon from '@mui/icons-material/Close';
import FolderOutlinedIcon from '@mui/icons-material/FolderOutlined';
import { openDialog } from '../../lib/tauri';

// Common language codes
const LANGUAGES = [
  { code: 'en', name: 'English' },
  { code: 'de', name: 'German' },
  { code: 'fr', name: 'French' },
  { code: 'es', name: 'Spanish' },
  { code: 'it', name: 'Italian' },
  { code: 'pt', name: 'Portuguese' },
  { code: 'nl', name: 'Dutch' },
  { code: 'pl', name: 'Polish' },
  { code: 'ru', name: 'Russian' },
  { code: 'ja', name: 'Japanese' },
  { code: 'zh', name: 'Chinese' },
  { code: 'ko', name: 'Korean' },
  { code: 'ar', name: 'Arabic' },
];

// Shared styles
const labelStyle: React.CSSProperties = {
  display: 'block',
  fontSize: '12px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  marginBottom: '8px',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
};

const inputStyle: React.CSSProperties = {
  width: '100%',
  padding: '8px 12px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-n0)',
  border: '1px solid var(--hc-n40)',
  borderRadius: '3px',
  color: 'var(--hc-text)',
  outline: 'none',
};

const selectStyle: React.CSSProperties = {
  ...inputStyle,
  cursor: 'pointer',
};

export function NewProjectModal() {
  const { createProject, importFile, getProjectSessionToken, isImportOperationOwned, isLoading, error } = useProjectStore();
  const { closeNewProjectModal, pendingImportPath, setPendingImportPath, addNotification } = useUIStore();

  const [name, setName] = useState('');
  const [sourceLang, setSourceLang] = useState('en');
  const [targetLang, setTargetLang] = useState('de');
  const [path, setPath] = useState('');
  const [isSubmitting, setIsSubmitting] = useState(false);
  const operationRef = useRef(0);
  const pickerRequestRef = useRef(0);
  const mountedRef = useRef(true);

  useEffect(() => {
    // StrictMode replays effects; restore the mounted flag on the setup pass
    // so a legitimate second mount is not permanently treated as detached.
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      operationRef.current += 1;
      pickerRequestRef.current += 1;
    };
  }, []);

  const isBusy = isLoading || isSubmitting;

  const handleClose = () => {
    if (isBusy) return;
    operationRef.current += 1;
    pickerRequestRef.current += 1;
    setPendingImportPath(null);
    closeNewProjectModal();
  };

  const handleSelectPath = async () => {
    if (isBusy) return;
    const request = ++pickerRequestRef.current;
    try {
      const selected = await openDialog({
        directory: true,
        title: 'Select project folder',
      });
      if (mountedRef.current && request === pickerRequestRef.current && selected) {
        setPath(selected as string);
      }
    } catch (error) {
      console.error('Failed to open folder dialog:', error);
    }
  };

  const handleCreate = async () => {
    if (!name.trim() || !path || sourceLang === targetLang || isBusy) return;
    const operation = ++operationRef.current;
    const fileToImport = pendingImportPath;
    // Capture the project session at invocation, before createProject awaits.
    // A→B→A must not be mistaken for the original continuation.
    const importSessionToken = getProjectSessionToken();
    setIsSubmitting(true);

    try {
      const createdProject = await createProject(name, sourceLang, targetLang, path);
      if (!mountedRef.current || operation !== operationRef.current) return;
      const storeSnapshot = typeof (useProjectStore as unknown as { getState?: () => { currentProject?: { id: string } | null } }).getState === 'function'
        ? (useProjectStore as unknown as { getState: () => { currentProject?: { id: string } | null } }).getState()
        : null;
      const createdSessionToken = createdProject?.operationToken ?? importSessionToken;
      const ownsCreatedProject = !createdProject || !storeSnapshot
        ? true
        : storeSnapshot.currentProject?.id === createdProject.id && getProjectSessionToken() === createdSessionToken;
      if (!ownsCreatedProject) return;
      if (fileToImport) {
        try {
          const importOwner = createdProject && typeof getProjectSessionToken === 'function'
            ? { projectId: createdProject.id, sessionToken: createdSessionToken }
            : undefined;
          const imported = importOwner
            ? await importFile(fileToImport, importOwner)
            : await importFile(fileToImport);
          // An import that outlived the project/session is a silent stale
          // completion. Do not toast or close a modal now owned by another
          // project. Older test/dev adapters may return void and remain
          // compatible until they adopt the structured result.
          if (imported?.owned === false) {
            const currentAfterImport = typeof (useProjectStore as unknown as { getState?: () => { currentProject?: { id: string } | null } }).getState === 'function'
              ? (useProjectStore as unknown as { getState: () => { currentProject?: { id: string } | null } }).getState()
              : null;
            const importStillOwnsUi = typeof isImportOperationOwned === 'function'
              ? isImportOperationOwned(imported.operationToken, createdProject?.id ?? '')
              : true;
            const ownsImportContinuation = mountedRef.current && operation === operationRef.current &&
              importStillOwnsUi && Boolean(currentAfterImport && createdProject && currentAfterImport.currentProject?.id === createdProject.id && getProjectSessionToken() === createdSessionToken);
            if (ownsImportContinuation) {
              setPendingImportPath(null);
              addNotification({ type: 'info', title: 'File import completed', message: imported.reconciliationPending
                ? 'The project was created, but the imported file list needs a refresh.'
                : 'The file was imported by another request; the project file list is current.' });
              closeNewProjectModal();
            }
            return;
          }
          setPendingImportPath(null);
          if (mountedRef.current && operation === operationRef.current) {
            addNotification({ type: 'success', title: 'File imported successfully', message: 'Your selected file is ready to translate.' });
          }
        } catch (importError) {
          if (mountedRef.current && operation === operationRef.current) {
            setPendingImportPath(null);
            addNotification({ type: 'error', title: 'File import failed', message: importError instanceof Error ? importError.message : 'The project was created, but the file could not be imported.' });
          }
        }
      }
      if (!fileToImport) setPendingImportPath(null);
      if (mountedRef.current && operation === operationRef.current) {
        closeNewProjectModal();
      }
    } catch {
      // Error is handled by the store
    } finally {
      if (mountedRef.current && operation === operationRef.current) {
        setIsSubmitting(false);
      }
    }
  };

  const isValid = Boolean(name.trim() && path && sourceLang !== targetLang);

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={() => {
          if (!isBusy) handleClose();
        }}
        style={{
          position: 'fixed',
          inset: 0,
          backgroundColor: 'rgba(9, 30, 66, 0.54)',
          zIndex: 100,
        }}
      />

      {/* Modal */}
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="new-project-modal-title"
        style={{
          position: 'fixed',
          top: '50%',
          left: '50%',
          transform: 'translate(-50%, -50%)',
          width: '100%',
          maxWidth: '448px',
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '3px',
          boxShadow: '0 8px 16px -4px rgba(9, 30, 66, 0.25), 0 0 0 1px rgba(9, 30, 66, 0.08)',
          zIndex: 101,
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        {/* Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '16px 24px',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <h2
            id="new-project-modal-title"
            style={{
              fontSize: '18px',
              fontWeight: 600,
              color: 'var(--hc-text)',
              margin: 0,
            }}
          >
            Create project
          </h2>
          <button
            onClick={handleClose}
            disabled={isBusy}
            className="icon-btn"
            style={{ width: '32px', height: '32px' }}
          >
            <CloseIcon sx={{ fontSize: 20 }} />
          </button>
        </div>

        {/* Content */}
        <div
          style={{
            padding: '24px',
            display: 'flex',
            flexDirection: 'column',
            gap: '20px',
          }}
        >
          {/* Error message */}
          {error && (
            <div
              style={{
                padding: '12px',
                borderRadius: '3px',
                fontSize: '14px',
                backgroundColor: 'var(--hc-danger-subtle)',
                color: 'var(--hc-red-700)',
                border: '1px solid var(--hc-red-400)',
              }}
            >
              {error}
            </div>
          )}

          {/* Project name */}
          <div>
            <label style={labelStyle}>Project Name</label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="My Translation Project"
              style={inputStyle}
              autoFocus
            />
          </div>

          {/* Language pair */}
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: '1fr 1fr',
              gap: '16px',
            }}
          >
            <div>
              <label style={labelStyle}>Source Language</label>
              <select
                value={sourceLang}
                onChange={(e) => setSourceLang(e.target.value)}
                style={selectStyle}
              >
                {LANGUAGES.map((lang) => (
                  <option key={lang.code} value={lang.code}>
                    {lang.name} ({lang.code})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label style={labelStyle}>Target Language</label>
              <select
                value={targetLang}
                onChange={(e) => setTargetLang(e.target.value)}
                style={selectStyle}
              >
                {LANGUAGES.map((lang) => (
                  <option key={lang.code} value={lang.code}>
                    {lang.name} ({lang.code})
                  </option>
                ))}
              </select>
            </div>
          </div>

          {sourceLang === targetLang && (
            <p
              style={{
                fontSize: '12px',
                color: 'var(--hc-warning)',
                margin: 0,
              }}
            >
              Source and target language must be different
            </p>
          )}

          {/* Project folder */}
          <div>
            <label style={labelStyle}>Project Folder</label>
            <div style={{ display: 'flex', gap: '8px' }}>
              <input
                type="text"
                value={path}
                placeholder="Select a folder..."
                style={{ ...inputStyle, flex: 1 }}
                readOnly
              />
              <button
                onClick={handleSelectPath}
                disabled={isBusy}
                className="btn btn-secondary"
                title="Browse folders"
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  padding: '8px 12px',
                }}
              >
                <FolderOutlinedIcon sx={{ fontSize: 20 }} />
              </button>
            </div>
            {pendingImportPath && (
              <div data-testid="retained-import-path" style={{ marginTop: '8px', fontSize: '12px', color: 'var(--hc-text-subtle)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }} title={pendingImportPath}>
                File to import: {pendingImportPath}
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div
          style={{
            display: 'flex',
            justifyContent: 'flex-end',
            gap: '8px',
            padding: '16px 24px',
            borderTop: '1px solid var(--hc-border)',
            backgroundColor: 'var(--hc-n10)',
          }}
        >
          <button
            onClick={handleClose}
            disabled={isBusy}
            className="btn btn-secondary"
          >
            Cancel
          </button>
          <button
            onClick={handleCreate}
            disabled={!isValid || isBusy}
            className="btn btn-primary"
            style={{ opacity: !isValid || isBusy ? 0.5 : 1 }}
          >
            {isLoading || isSubmitting ? 'Creating...' : 'Create project'}
          </button>
        </div>
      </div>
    </>
  );
}
