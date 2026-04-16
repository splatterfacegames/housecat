/**
 * New Project Modal
 *
 * Clean Atlassian-style dialog for creating a new translation project.
 */

import { useState, useMemo } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useSettingsStore } from '../../stores/settingsStore';
import { ALL_LANGUAGES } from '../../types/settings';
import CloseIcon from '@mui/icons-material/Close';
import FolderOutlinedIcon from '@mui/icons-material/FolderOutlined';
import { openDialog } from '../../lib/tauri';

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
  const { createProject, isLoading, error } = useProjectStore();
  const { closeNewProjectModal } = useUIStore();
  const { settings } = useSettingsStore();

  // Get preferred languages, sorted by the order user selected them
  const preferredLanguages = useMemo(() => {
    const preferred = settings.preferred_languages || [];
    return ALL_LANGUAGES.filter((lang) => preferred.includes(lang.code))
      .sort((a, b) => preferred.indexOf(a.code) - preferred.indexOf(b.code));
  }, [settings.preferred_languages]);

  // Default to first two preferred languages, or fallback to en/de
  const defaultSource = preferredLanguages[0]?.code || 'en';
  const defaultTarget = preferredLanguages[1]?.code || preferredLanguages[0]?.code || 'de';

  const [name, setName] = useState('');
  const [sourceLang, setSourceLang] = useState(defaultSource);
  const [targetLang, setTargetLang] = useState(defaultTarget !== defaultSource ? defaultTarget : 'en');
  const [path, setPath] = useState('');

  const handleSelectPath = async () => {
    try {
      const selected = await openDialog({
        directory: true,
        title: 'Select project folder',
      });
      if (selected) {
        setPath(selected as string);
      }
    } catch (error) {
      console.error('Failed to open folder dialog:', error);
    }
  };

  const handleCreate = async () => {
    if (!name.trim() || !path) return;

    try {
      await createProject(name, sourceLang, targetLang, path);
      closeNewProjectModal();
    } catch {
      // Error is handled by the store
    }
  };

  const isValid = name.trim() && path && sourceLang !== targetLang;

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={closeNewProjectModal}
        style={{
          position: 'fixed',
          inset: 0,
          backgroundColor: 'rgba(9, 30, 66, 0.54)',
          zIndex: 100,
        }}
      />

      {/* Modal */}
      <div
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
            onClick={closeNewProjectModal}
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
                {preferredLanguages.map((lang) => (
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
                {preferredLanguages.map((lang) => (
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
            onClick={closeNewProjectModal}
            className="btn btn-secondary"
          >
            Cancel
          </button>
          <button
            onClick={handleCreate}
            disabled={!isValid || isLoading}
            className="btn btn-primary"
            style={{ opacity: !isValid || isLoading ? 0.5 : 1 }}
          >
            {isLoading ? 'Creating...' : 'Create project'}
          </button>
        </div>
      </div>
    </>
  );
}
