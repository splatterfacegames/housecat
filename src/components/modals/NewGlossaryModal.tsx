/**
 * New Glossary Modal
 *
 * Dialog for creating a terminology glossary.
 */

import { useState } from 'react';
import { useGlossaryStore } from '../../stores/glossaryStore';
import { useUIStore } from '../../stores/uiStore';
import CloseIcon from '@mui/icons-material/Close';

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

export function NewGlossaryModal() {
  const { createGlossary, selectGlossary, isLoading, error } = useGlossaryStore();
  const { closeNewGlossaryModal } = useUIStore();

  const [name, setName] = useState('');
  const [sourceLang, setSourceLang] = useState('en');
  const [targetLang, setTargetLang] = useState('ja');

  const isValid = Boolean(name.trim()) && sourceLang !== targetLang;

  const handleCreate = async () => {
    if (!isValid) return;
    try {
      const glossary = await createGlossary(name.trim(), sourceLang, targetLang);
      await selectGlossary(glossary.id);
      closeNewGlossaryModal();
    } catch {
      // Error is surfaced by the store
    }
  };

  return (
    <>
      <div
        onClick={closeNewGlossaryModal}
        style={{
          position: 'fixed',
          inset: 0,
          backgroundColor: 'rgba(9, 30, 66, 0.54)',
          zIndex: 100,
        }}
      />

      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="new-glossary-modal-title"
        style={{
          position: 'fixed',
          top: '50%',
          left: '50%',
          transform: 'translate(-50%, -50%)',
          width: '100%',
          maxWidth: '448px',
          maxHeight: 'calc(100vh - 48px)',
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '3px',
          boxShadow:
            '0 8px 16px -4px rgba(9, 30, 66, 0.25), 0 0 0 1px rgba(9, 30, 66, 0.08)',
          zIndex: 101,
          display: 'flex',
          flexDirection: 'column',
        }}
      >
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
            id="new-glossary-modal-title"
            style={{
              fontSize: '18px',
              fontWeight: 600,
              color: 'var(--hc-text)',
              margin: 0,
            }}
          >
            Create glossary
          </h2>
          <button
            onClick={closeNewGlossaryModal}
            className="icon-btn"
            style={{ width: '32px', height: '32px' }}
          >
            <CloseIcon sx={{ fontSize: 20 }} />
          </button>
        </div>

        <div
          style={{
            padding: '24px',
            display: 'flex',
            flexDirection: 'column',
            gap: '20px',
            overflowY: 'auto',
            flex: 1,
            minHeight: 0,
          }}
        >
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

          <div>
            <label style={labelStyle}>Name</label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') handleCreate();
              }}
              placeholder="Game terminology"
              style={inputStyle}
              autoFocus
            />
          </div>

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
            <p style={{ fontSize: '12px', color: 'var(--hc-warning)', margin: 0 }}>
              Source and target language must be different
            </p>
          )}
        </div>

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
          <button onClick={closeNewGlossaryModal} className="btn btn-secondary">
            Cancel
          </button>
          <button
            onClick={handleCreate}
            disabled={!isValid || isLoading}
            className="btn btn-primary"
            style={{ opacity: !isValid || isLoading ? 0.5 : 1 }}
          >
            {isLoading ? 'Creating...' : 'Create glossary'}
          </button>
        </div>
      </div>
    </>
  );
}
