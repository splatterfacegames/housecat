/**
 * Add Glossary Term Dialog
 *
 * Quick dialog to add a term to the project glossary.
 * Triggered by Ctrl+Shift+G keyboard shortcut.
 */

import { Button, Select, Input } from '../ui';

import { useState, useEffect, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { glossaryApi } from '../../lib/api';
import { isComposing } from '../../lib/composition';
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




export function AddGlossaryTermDialog({ isOpen, onClose }: AddGlossaryTermDialogProps) {
  const { currentProject } = useProjectStore();

  const [sourceTerm, setSourceTerm] = useState('');
  const [targetTerm, setTargetTerm] = useState('');
  const [selectedGlossaryId, setSelectedGlossaryId] = useState<string>('');
  const [glossaries, setGlossaries] = useState<Glossary[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState(false);

  const sourceInputRef = useRef<HTMLInputElement>(null);
  const sessionRef = useRef<object | null>(null);
  const submissionRef = useRef<object | null>(null);
  const draftVersion = useRef(0);
  const focusTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const successTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const projectId = currentProject?.id;

  // Each opening/project owns its requests and timers; closing invalidates acknowledgements.
  useEffect(() => {
    if (!isOpen) return;
    const session = {};
    sessionRef.current = session;
    submissionRef.current = null;
    setIsLoading(false);
    setError(null);
    setSuccess(false);
    setSourceTerm('');
    setTargetTerm('');
    setSelectedGlossaryId('');
    setGlossaries([]);
    void glossaryApi.list().then(all => {
      if (sessionRef.current === session) setGlossaries(all);
    }).catch(err => {
      if (sessionRef.current === session) setError(err instanceof Error ? err.message : 'Failed to load glossaries');
    });
    focusTimer.current = setTimeout(() => sourceInputRef.current?.focus(), 100);
    return () => {
      sessionRef.current = null;
      submissionRef.current = null;
      clearTimeout(focusTimer.current);
      clearTimeout(successTimer.current);
    };
  }, [isOpen, projectId]);

  // Auto-select first glossary
  useEffect(() => {
    if (glossaries.length > 0 && !selectedGlossaryId) {
      // Prefer project glossaries first
      const projectGlossaryIds = currentProject?.settings.glossary_ids || [];
      const firstProjectGlossary = glossaries.find(g => projectGlossaryIds.includes(g.id));
      setSelectedGlossaryId(firstProjectGlossary?.id || glossaries[0]?.id || '');
    }
  }, [glossaries, currentProject, selectedGlossaryId]);

  const handleSubmit = async () => {
    const session = sessionRef.current;
    if (!isOpen || !session || submissionRef.current) return;
    if (!sourceTerm.trim() || !targetTerm.trim()) {
      setError('Please enter both source and target terms');
      return;
    }

    if (!selectedGlossaryId) {
      setError('Please select a glossary');
      return;
    }

    const submission = {};
    submissionRef.current = submission;
    const version = draftVersion.current;
    const isCurrent = () => sessionRef.current === session &&
      useProjectStore.getState().currentProject?.id === projectId;
    setIsLoading(true);
    setError(null);

    try {
      await glossaryApi.addEntry(selectedGlossaryId, sourceTerm.trim(), targetTerm.trim());
      if (!isCurrent() || draftVersion.current !== version) return;
      setSuccess(true);
      // Clear only the acknowledged draft, never typing that began during the write.
      setSourceTerm('');
      setTargetTerm('');
      clearTimeout(focusTimer.current);
      focusTimer.current = setTimeout(() => { if (isCurrent()) sourceInputRef.current?.focus(); }, 100);
      clearTimeout(successTimer.current);
      successTimer.current = setTimeout(() => { if (isCurrent()) setSuccess(false); }, 2000);
    } catch (err) {
      if (isCurrent()) setError(err instanceof Error ? err.message : 'Failed to add term');
    } finally {
      if (isCurrent() && submissionRef.current === submission) {
        submissionRef.current = null;
        setIsLoading(false);
      }
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (isComposing(e)) return;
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
          <Button variant="outline"
            type="button"
            onClick={onClose}
          >
            Close
          </Button>
          <Button variant="primary"
            type="button"
            onClick={handleSubmit}
            disabled={isDisabled}
          >
            {isLoading ? 'Adding...' : 'Add Term'}
          </Button>
        </>
      }
    >
      <div style={containerStyle} onKeyDown={handleKeyDown}>
        {/* Glossary selector */}
        <div>
          <label htmlFor="glossary-select" style={labelStyle}>
            Glossary
          </label>
          <Select
            id="glossary-select"
            value={selectedGlossaryId}
            onChange={(value) => { draftVersion.current += 1; setSelectedGlossaryId(String(value)); setSuccess(false); }}
            options={glossaries.length === 0
              ? [{ value: '', label: 'No glossaries available' }]
              : glossaries.map(g => ({ value: g.id, label: g.name + ' (' + g.source_lang + ' → ' + g.target_lang + ')' }))}
          />
        </div>

        {/* Source term */}
        <div>
          <label htmlFor="source-term" style={labelStyle}>
            Source Term ({currentProject?.source_lang || 'source'})
          </label>
          <Input
            ref={sourceInputRef}
            id="source-term"
            type="text"
            value={sourceTerm}
            onChange={(e) => {
              draftVersion.current += 1;
              setSourceTerm(e.target.value);
              setError(null);
              setSuccess(false);
            }}
            placeholder="Enter source term..."
          />
        </div>

        {/* Target term */}
        <div>
          <label htmlFor="target-term" style={labelStyle}>
            Target Term ({currentProject?.target_lang || 'target'})
          </label>
          <Input
            id="target-term"
            type="text"
            value={targetTerm}
            onChange={(e) => {
              draftVersion.current += 1;
              setTargetTerm(e.target.value);
              setError(null);
              setSuccess(false);
            }}
            placeholder="Enter target term..."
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
