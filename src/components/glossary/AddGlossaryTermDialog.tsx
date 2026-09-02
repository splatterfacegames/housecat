/**
 * Add Glossary Term Dialog
 *
 * Quick dialog to add a term to the project glossary.
 * Triggered by Ctrl+Shift+G keyboard shortcut.
 */

import { useState, useEffect, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useGlossaryStore } from '../../stores/glossaryStore';
import { glossaryApi } from '../../lib/api';
import type { Glossary } from '../../types';

interface AddGlossaryTermDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
};

const labelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
  marginBottom: '8px',
};

const selectStyle: CSSProperties = {
  width: '100%',
  padding: '10px 16px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  outline: 'none',
  boxSizing: 'border-box',
};

const inputStyle: CSSProperties = {
  width: '100%',
  padding: '10px 16px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  color: 'var(--hc-text)',
  outline: 'none',
  boxSizing: 'border-box',
};

const errorStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-error)',
  margin: 0,
};

const successStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-success)',
  margin: 0,
};

const helpTextStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  margin: 0,
};

const closeButtonStyle: CSSProperties = {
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

const addButtonStyle: CSSProperties = {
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

export function AddGlossaryTermDialog({ isOpen, onClose }: AddGlossaryTermDialogProps) {
  const { currentProject } = useProjectStore();
  const addEntryToGlossary = useGlossaryStore((state) => state.addEntryToGlossary);

  const [sourceTerm, setSourceTerm] = useState('');
  const [targetTerm, setTargetTerm] = useState('');
  const [selectedGlossaryId, setSelectedGlossaryId] = useState<string>('');
  const [glossaries, setGlossaries] = useState<Glossary[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState(false);

  const sourceInputRef = useRef<HTMLInputElement>(null);

  // Load glossaries when dialog opens
  useEffect(() => {
    if (isOpen) {
      loadGlossaries();
      setError(null);
      setSuccess(false);
      // Pre-fill with selected text or empty
      setSourceTerm('');
      setTargetTerm('');
      setTimeout(() => sourceInputRef.current?.focus(), 100);
    }
  }, [isOpen]);

  // Auto-select first glossary
  useEffect(() => {
    if (glossaries.length > 0 && !selectedGlossaryId) {
      // Prefer project glossaries first
      const projectGlossaryIds = currentProject?.settings.glossary_ids || [];
      const firstProjectGlossary = glossaries.find(g => projectGlossaryIds.includes(g.id));
      setSelectedGlossaryId(firstProjectGlossary?.id || glossaries[0]?.id || '');
    }
  }, [glossaries, currentProject, selectedGlossaryId]);

  const loadGlossaries = async () => {
    try {
      const all = await glossaryApi.list();
      setGlossaries(all);
    } catch (err) {
      console.error('Failed to load glossaries:', err);
    }
  };

  const handleSubmit = async () => {
    if (!sourceTerm.trim() || !targetTerm.trim()) {
      setError('Please enter both source and target terms');
      return;
    }

    if (!selectedGlossaryId) {
      setError('Please select a glossary');
      return;
    }

    setIsLoading(true);
    setError(null);

    try {
      await addEntryToGlossary(selectedGlossaryId, sourceTerm.trim(), targetTerm.trim());
      setSuccess(true);
      // Clear form for next entry
      setSourceTerm('');
      setTargetTerm('');
      setTimeout(() => {
        sourceInputRef.current?.focus();
      }, 100);
      // Auto-close after success
      setTimeout(() => {
        setSuccess(false);
      }, 2000);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to add term');
    } finally {
      setIsLoading(false);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      handleSubmit();
    }
  };

  const isDisabled = isLoading || !sourceTerm.trim() || !targetTerm.trim();

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Add Glossary Term"
      size="md"
      footer={
        <>
          <button
            type="button"
            onClick={onClose}
            style={closeButtonStyle}
            onMouseEnter={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
            }}
          >
            Close
          </button>
          <button
            type="button"
            onClick={handleSubmit}
            disabled={isDisabled}
            style={isDisabled ? { ...addButtonStyle, ...disabledStyle } : addButtonStyle}
            onMouseEnter={(e) => {
              if (!isDisabled) {
                e.currentTarget.style.opacity = '0.9';
              }
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.opacity = isDisabled ? '0.5' : '1';
            }}
          >
            {isLoading ? 'Adding...' : 'Add Term'}
          </button>
        </>
      }
    >
      <div style={containerStyle} onKeyDown={handleKeyDown}>
        {/* Glossary selector */}
        <div>
          <label htmlFor="glossary-select" style={labelStyle}>
            Glossary
          </label>
          <select
            id="glossary-select"
            value={selectedGlossaryId}
            onChange={(e) => setSelectedGlossaryId(e.target.value)}
            style={selectStyle}
          >
            {glossaries.length === 0 ? (
              <option value="">No glossaries available</option>
            ) : (
              glossaries.map((g) => (
                <option key={g.id} value={g.id}>
                  {g.name} ({g.source_lang} → {g.target_lang})
                </option>
              ))
            )}
          </select>
        </div>

        {/* Source term */}
        <div>
          <label htmlFor="source-term" style={labelStyle}>
            Source Term ({currentProject?.source_lang || 'source'})
          </label>
          <input
            ref={sourceInputRef}
            id="source-term"
            type="text"
            value={sourceTerm}
            onChange={(e) => {
              setSourceTerm(e.target.value);
              setError(null);
              setSuccess(false);
            }}
            placeholder="Enter source term..."
            style={inputStyle}
          />
        </div>

        {/* Target term */}
        <div>
          <label htmlFor="target-term" style={labelStyle}>
            Target Term ({currentProject?.target_lang || 'target'})
          </label>
          <input
            id="target-term"
            type="text"
            value={targetTerm}
            onChange={(e) => {
              setTargetTerm(e.target.value);
              setError(null);
              setSuccess(false);
            }}
            placeholder="Enter target term..."
            style={inputStyle}
          />
        </div>

        {/* Error message */}
        {error && (
          <p style={errorStyle}>{error}</p>
        )}

        {/* Success message */}
        {success && (
          <p style={successStyle}>
            Term added successfully! You can add another term or close this dialog.
          </p>
        )}

        {/* Help text */}
        <p style={helpTextStyle}>
          Press Ctrl+Enter to quickly add the term.
        </p>
      </div>
    </Modal>
  );
}

export default AddGlossaryTermDialog;
