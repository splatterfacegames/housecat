/**
 * Glossary Entry Edit Dialog
 *
 * Edits the full term record: preferred/admitted forms on both sides,
 * forbidden target forms, status, and match flags. Synonym and forbidden
 * lists are edited one term per line — the same granularity TBX round-trips.
 */

import { useEffect, useState, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import type { GlossaryEntry, TermStatus } from '../../types';

interface GlossaryEntryEditDialogProps {
  entry: GlossaryEntry | null;
  onSave: (entry: GlossaryEntry) => Promise<void>;
  onClose: () => void;
}

const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '14px',
};

const labelStyle: CSSProperties = {
  display: 'block',
  fontSize: '13px',
  fontWeight: 500,
  color: 'var(--hc-text)',
  marginBottom: '6px',
};

const inputStyle: CSSProperties = {
  width: '100%',
  padding: '8px 12px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  color: 'var(--hc-text)',
  outline: 'none',
  boxSizing: 'border-box',
};

const textareaStyle: CSSProperties = {
  ...inputStyle,
  minHeight: '60px',
  resize: 'vertical',
  fontFamily: 'inherit',
  lineHeight: 1.5,
};

const rowStyle: CSSProperties = {
  display: 'flex',
  gap: '12px',
};

const fieldStyle: CSSProperties = {
  flex: 1,
  minWidth: 0,
};

const hintStyle: CSSProperties = {
  fontSize: '11px',
  color: 'var(--hc-text-muted)',
  margin: '4px 0 0',
};

const errorStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-error)',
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
};

const saveButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '8px',
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
  border: 'none',
  cursor: 'pointer',
};

const STATUS_OPTIONS: TermStatus[] = ['approved', 'pending', 'deprecated', 'forbidden'];

const POS_OPTIONS = [
  '', 'noun', 'verb', 'adjective', 'adverb', 'pronoun', 'preposition',
  'conjunction', 'interjection', 'article', 'determiner', 'abbreviation',
  'phrase', 'other',
];

/** One term per line; blank lines and stray whitespace are dropped. */
function parseTermList(value: string): string[] {
  return value
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

export function GlossaryEntryEditDialog({ entry, onSave, onClose }: GlossaryEntryEditDialogProps) {
  const [sourceTerm, setSourceTerm] = useState('');
  const [sourceSynonyms, setSourceSynonyms] = useState('');
  const [targetTerm, setTargetTerm] = useState('');
  const [targetSynonyms, setTargetSynonyms] = useState('');
  const [forbiddenTerms, setForbiddenTerms] = useState('');
  const [status, setStatus] = useState<TermStatus>('approved');
  const [pos, setPos] = useState('');
  const [matchType, setMatchType] = useState<'exact' | 'contains'>('exact');
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [definition, setDefinition] = useState('');
  const [notes, setNotes] = useState('');
  const [isSaving, setIsSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Seed the form whenever a different entry is opened.
  useEffect(() => {
    if (!entry) return;
    setSourceTerm(entry.source_term);
    setSourceSynonyms((entry.source_synonyms ?? []).join('\n'));
    setTargetTerm(entry.target_term);
    setTargetSynonyms((entry.target_synonyms ?? []).join('\n'));
    setForbiddenTerms((entry.forbidden_terms ?? []).join('\n'));
    setStatus(entry.status);
    setPos(entry.pos ?? '');
    setMatchType(entry.match_type);
    setCaseSensitive(entry.case_sensitive);
    setDefinition(entry.definition ?? '');
    setNotes(entry.notes ?? '');
    setError(null);
    setIsSaving(false);
  }, [entry]);

  const handleSave = async () => {
    if (!entry) return;
    if (!sourceTerm.trim() || !targetTerm.trim()) {
      setError('Source and target terms are required');
      return;
    }
    setIsSaving(true);
    setError(null);
    try {
      const updated: GlossaryEntry = {
        ...entry,
        source_term: sourceTerm.trim(),
        source_synonyms: parseTermList(sourceSynonyms),
        target_term: targetTerm.trim(),
        target_synonyms: parseTermList(targetSynonyms),
        forbidden_terms: parseTermList(forbiddenTerms),
        status,
        match_type: matchType,
        case_sensitive: caseSensitive,
      };
      const trimmedPos = pos.trim();
      if (trimmedPos) updated.pos = trimmedPos; else delete updated.pos;
      const trimmedDefinition = definition.trim();
      if (trimmedDefinition) updated.definition = trimmedDefinition; else delete updated.definition;
      const trimmedNotes = notes.trim();
      if (trimmedNotes) updated.notes = trimmedNotes; else delete updated.notes;
      await onSave(updated);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to save entry');
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <Modal
      isOpen={entry !== null}
      onClose={onClose}
      title="Edit glossary entry"
      size="lg"
      footer={
        <>
          <button type="button" onClick={onClose} style={closeButtonStyle}>
            Cancel
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={isSaving}
            style={isSaving ? { ...saveButtonStyle, opacity: 0.5 } : saveButtonStyle}
          >
            {isSaving ? 'Saving…' : 'Save entry'}
          </button>
        </>
      }
    >
      <div style={containerStyle}>
        <div style={rowStyle}>
          <div style={fieldStyle}>
            <label style={labelStyle} htmlFor="edit-source-term">Source term</label>
            <input
              id="edit-source-term"
              type="text"
              value={sourceTerm}
              onChange={(e) => setSourceTerm(e.target.value)}
              style={inputStyle}
            />
          </div>
          <div style={fieldStyle}>
            <label style={labelStyle} htmlFor="edit-target-term">Target term (preferred)</label>
            <input
              id="edit-target-term"
              type="text"
              value={targetTerm}
              onChange={(e) => setTargetTerm(e.target.value)}
              style={inputStyle}
            />
          </div>
        </div>

        <div style={rowStyle}>
          <div style={fieldStyle}>
            <label style={labelStyle} htmlFor="edit-source-synonyms">Source synonyms</label>
            <textarea
              id="edit-source-synonyms"
              value={sourceSynonyms}
              onChange={(e) => setSourceSynonyms(e.target.value)}
              style={textareaStyle}
            />
            <p style={hintStyle}>One per line. These also trigger the entry in the editor.</p>
          </div>
          <div style={fieldStyle}>
            <label style={labelStyle} htmlFor="edit-target-synonyms">Admitted target synonyms</label>
            <textarea
              id="edit-target-synonyms"
              value={targetSynonyms}
              onChange={(e) => setTargetSynonyms(e.target.value)}
              style={textareaStyle}
            />
            <p style={hintStyle}>Alternative accepted translations, one per line.</p>
          </div>
        </div>

        <div>
          <label style={labelStyle} htmlFor="edit-forbidden-terms">Forbidden target terms</label>
          <textarea
            id="edit-forbidden-terms"
            value={forbiddenTerms}
            onChange={(e) => setForbiddenTerms(e.target.value)}
            style={textareaStyle}
          />
          <p style={hintStyle}>
            One per line. QA and the glossary panel flag these in the translation and suggest the preferred term.
          </p>
        </div>

        <div style={rowStyle}>
          <div style={fieldStyle}>
            <label style={labelStyle} htmlFor="edit-status">Status</label>
            <select
              id="edit-status"
              value={status}
              onChange={(e) => setStatus(e.target.value as TermStatus)}
              style={inputStyle}
            >
              {STATUS_OPTIONS.map((option) => (
                <option key={option} value={option}>{option}</option>
              ))}
            </select>
          </div>
          <div style={fieldStyle}>
            <label style={labelStyle} htmlFor="edit-pos">Part of speech</label>
            <select
              id="edit-pos"
              value={pos}
              onChange={(e) => setPos(e.target.value)}
              style={inputStyle}
            >
              {POS_OPTIONS.map((option) => (
                <option key={option} value={option}>{option || '—'}</option>
              ))}
            </select>
          </div>
          <div style={fieldStyle}>
            <label style={labelStyle} htmlFor="edit-match-type">Matching</label>
            <select
              id="edit-match-type"
              value={matchType}
              onChange={(e) => setMatchType(e.target.value as 'exact' | 'contains')}
              style={inputStyle}
            >
              <option value="exact">Whole word</option>
              <option value="contains">Substring</option>
            </select>
          </div>
        </div>

        <label style={{ display: 'flex', alignItems: 'center', gap: '8px', fontSize: '13px', color: 'var(--hc-text)' }}>
          <input
            type="checkbox"
            checked={caseSensitive}
            onChange={(e) => setCaseSensitive(e.target.checked)}
          />
          Case-sensitive matching
        </label>

        <div>
          <label style={labelStyle} htmlFor="edit-definition">Definition</label>
          <textarea
            id="edit-definition"
            value={definition}
            onChange={(e) => setDefinition(e.target.value)}
            style={textareaStyle}
          />
        </div>

        <div>
          <label style={labelStyle} htmlFor="edit-notes">Notes</label>
          <textarea
            id="edit-notes"
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            style={textareaStyle}
          />
        </div>

        {error && <p style={errorStyle}>{error}</p>}
      </div>
    </Modal>
  );
}

export default GlossaryEntryEditDialog;
