/**
 * Add Glossary Term Dialog
 * 
 * Quick dialog to add a term to the project glossary.
 * Triggered by Ctrl+Shift+G keyboard shortcut.
 */

import { useState, useEffect, useRef } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { glossaryApi } from '../../lib/api';
import type { Glossary } from '../../types';

interface AddGlossaryTermDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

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
      await glossaryApi.addEntry(selectedGlossaryId, sourceTerm.trim(), targetTerm.trim());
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
            className="
              px-4 py-2 text-sm font-medium rounded-lg
              text-surface-onSurface bg-surface-container
              hover:bg-surface-containerHigh
              transition-colors duration-150
            "
          >
            Close
          </button>
          <button
            type="button"
            onClick={handleSubmit}
            disabled={isLoading || !sourceTerm.trim() || !targetTerm.trim()}
            className="
              px-4 py-2 text-sm font-medium rounded-lg
              bg-primary text-white hover:bg-primary-dark
              transition-colors duration-150
              disabled:opacity-50 disabled:cursor-not-allowed
            "
          >
            {isLoading ? 'Adding...' : 'Add Term'}
          </button>
        </>
      }
    >
      <div className="space-y-4" onKeyDown={handleKeyDown}>
        {/* Glossary selector */}
        <div>
          <label htmlFor="glossary-select" className="block text-sm font-medium text-surface-onSurface mb-2">
            Glossary
          </label>
          <select
            id="glossary-select"
            value={selectedGlossaryId}
            onChange={(e) => setSelectedGlossaryId(e.target.value)}
            className="
              w-full px-4 py-2.5 text-sm
              bg-surface-container border border-outline-variant rounded-lg
              text-surface-onSurface
              focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20
              transition-all cursor-pointer
            "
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
          <label htmlFor="source-term" className="block text-sm font-medium text-surface-onSurface mb-2">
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
            className="
              w-full px-4 py-2.5 text-sm
              bg-surface-container border border-outline-variant rounded-lg
              text-surface-onSurface placeholder-surface-onSurfaceVariant
              focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20
              transition-all
            "
          />
        </div>

        {/* Target term */}
        <div>
          <label htmlFor="target-term" className="block text-sm font-medium text-surface-onSurface mb-2">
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
            className="
              w-full px-4 py-2.5 text-sm
              bg-surface-container border border-outline-variant rounded-lg
              text-surface-onSurface placeholder-surface-onSurfaceVariant
              focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20
              transition-all
            "
          />
        </div>

        {/* Error message */}
        {error && (
          <p className="text-sm text-error">{error}</p>
        )}

        {/* Success message */}
        {success && (
          <p className="text-sm text-success dark:text-success-light">
            Term added successfully! You can add another term or close this dialog.
          </p>
        )}

        {/* Help text */}
        <p className="text-xs text-surface-onSurfaceVariant">
          Press Ctrl+Enter to quickly add the term.
        </p>
      </div>
    </Modal>
  );
}

export default AddGlossaryTermDialog;
