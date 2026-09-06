/**
 * Mark Phase Boundary Dialog
 *
 * The single most consequential action in the voice feature: it restamps a
 * range of segments onto a different narrative phase.
 *
 * Three things this dialog will not do:
 *
 * 1. **Guess.** A character and a phase must both be chosen before it will
 *    submit. There is no "detect", no default pick, no inference from the
 *    segment's text. A boundary is a narrative judgement.
 * 2. **Move the anchor.** The boundary starts at the segment the translator
 *    right-clicked, full stop.
 * 3. **Estimate the blast radius.** After the call it reports the range the
 *    backend actually restamped, taken verbatim from `BoundaryResult`.
 */

import { useEffect, useState } from 'react';
import { Modal } from '../ui/Modal';
import { toast } from '../ui/Toast';
import { useVoiceStore } from '../../stores/voiceStore';
import type { Segment } from '../../types/segment';
import type { BoundaryResult } from '../../types/voice';
import { sortPhases } from '../../types/voice';

import {
  ChevronRight as ArrowRightIcon,
} from 'lucide-react';

interface MarkPhaseBoundaryDialogProps {
  isOpen: boolean;
  onClose: () => void;
  /** The segment the phase starts at. The anchor, non-negotiable. */
  segment: Segment | null;
}

const labelStyle: React.CSSProperties = {
  display: 'block',
  fontSize: '11px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  marginBottom: '6px',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
};

const helpStyle: React.CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-subtle)',
  marginTop: '6px',
  lineHeight: 1.5,
};

const anchorBoxStyle: React.CSSProperties = {
  padding: '12px',
  borderRadius: 'var(--hc-radius-lg)',
  backgroundColor: 'var(--hc-bg-input)',
  border: '1px solid var(--hc-border)',
};

const resultRowStyle: React.CSSProperties = {
  display: 'flex',
  alignItems: 'baseline',
  justifyContent: 'space-between',
  gap: '16px',
  padding: '6px 0',
  borderBottom: '1px solid var(--hc-border)',
  fontSize: '13px',
};

export function MarkPhaseBoundaryDialog({
  isOpen,
  onClose,
  segment,
}: MarkPhaseBoundaryDialogProps) {
  const characters = useVoiceStore((s) => s.characters);
  const phasesByCharacter = useVoiceStore((s) => s.phasesByCharacter);
  const loadPhases = useVoiceStore((s) => s.loadPhases);
  const markBoundary = useVoiceStore((s) => s.markBoundary);

  const [characterId, setCharacterId] = useState('');
  const [phaseId, setPhaseId] = useState('');
  const [note, setNote] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [result, setResult] = useState<BoundaryResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Every opening starts from nothing chosen. Carrying a previous pick over
  // would be the dialog quietly proposing a boundary.
  useEffect(() => {
    if (isOpen) {
      setCharacterId('');
      setPhaseId('');
      setNote('');
      setResult(null);
      setError(null);
      setSubmitting(false);
    }
  }, [isOpen]);

  // Phases for a character may not have been fetched yet.
  useEffect(() => {
    if (characterId && !phasesByCharacter[characterId]) {
      void loadPhases(characterId);
    }
  }, [characterId, phasesByCharacter, loadPhases]);

  if (!segment) return null;

  const phases = sortPhases(phasesByCharacter[characterId] ?? []);
  const canSubmit = !!characterId && !!phaseId && !submitting;

  const segmentLabel =
    segment.metadata?.original_id ||
    segment.metadata?.resname ||
    `#${segment.segment_number + 1}`;

  const handleSubmit = async () => {
    if (!canSubmit) return;

    setSubmitting(true);
    setError(null);
    try {
      const marked = await markBoundary({
        fileId: segment.file_id,
        characterId,
        phaseId,
        fromSegmentId: segment.id,
        note: note.trim() || null,
        decidedBy: 'human',
      });
      setResult(marked);
      toast.success(
        `Restamped ${marked.segments_restamped} segment${marked.segments_restamped === 1 ? '' : 's'}`,
        { title: 'Phase boundary marked' }
      );
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Failed to mark phase boundary';
      setError(message);
      toast.error(message, { title: 'Phase boundary not marked' });
    } finally {
      setSubmitting(false);
    }
  };

  const character = characters.find((c) => c.id === characterId) ?? null;
  const phase = phases.find((p) => p.id === phaseId) ?? null;

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title={result ? 'Phase boundary marked' : 'Mark phase boundary here'}
      size="2xl"
      footer={
        result ? (
          <button type="button" className="btn btn-primary" onClick={onClose}>
            Done
          </button>
        ) : (
          <>
            <button
              type="button"
              className="btn btn-secondary"
              onClick={onClose}
              disabled={submitting}
            >
              Cancel
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={handleSubmit}
              disabled={!canSubmit}
              title={
                canSubmit
                  ? 'Mark the boundary and restamp the affected range'
                  : 'Choose both a character and the phase that starts here'
              }
            >
              {submitting ? 'Marking…' : 'Mark boundary'}
            </button>
          </>
        )
      }
    >
      {result ? (
        <ResultSummary result={result} characterName={character?.name ?? null} phaseName={phase?.name ?? null} />
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: '20px' }}>
          {/* The anchor — stated, not chosen */}
          <div style={anchorBoxStyle}>
            <div style={labelStyle}>Phase starts at</div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
              <span
                style={{
                  fontFamily: 'var(--hc-font-mono)',
                  fontSize: '12px',
                  color: 'var(--hc-primary)',
                  fontWeight: 600,
                }}
              >
                {segmentLabel}
              </span>
              <span
                style={{
                  fontSize: '13px',
                  color: 'var(--hc-text)',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {segment.source}
              </span>
            </div>
            <div style={helpStyle}>
              The boundary applies from this segment onward until the next boundary for
              the same character in this file.
            </div>
          </div>

          {/* Character — required */}
          <div>
            <label style={labelStyle} htmlFor="phase-boundary-character">
              Character (required)
            </label>
            <select
              id="phase-boundary-character"
              className="input select"
              value={characterId}
              onChange={(e) => {
                setCharacterId(e.target.value);
                setPhaseId('');
              }}
            >
              <option value="">Choose a character…</option>
              {characters.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                  {c.series ? ` (${c.series})` : ''}
                </option>
              ))}
            </select>
            {characters.length === 0 && (
              <div style={helpStyle}>
                No characters in this project yet. Create one in the Voice view first —
                a boundary needs a character to belong to.
              </div>
            )}
          </div>

          {/* Phase — required */}
          <div>
            <label style={labelStyle} htmlFor="phase-boundary-phase">
              Phase that starts here (required)
            </label>
            <select
              id="phase-boundary-phase"
              className="input select"
              value={phaseId}
              onChange={(e) => setPhaseId(e.target.value)}
              disabled={!characterId}
            >
              <option value="">
                {characterId ? 'Choose a phase…' : 'Choose a character first'}
              </option>
              {phases.map((p) => (
                <option key={p.id} value={p.id}>
                  Phase {p.phase_index + 1} — {p.name}
                </option>
              ))}
            </select>
            {characterId && phases.length === 0 && (
              <div style={helpStyle}>
                This character has no phases yet. Add one in the Voice view.
              </div>
            )}
          </div>

          {/* Note — the audit trail */}
          <div>
            <label style={labelStyle} htmlFor="phase-boundary-note">
              Note
            </label>
            <textarea
              id="phase-boundary-note"
              className="input"
              rows={3}
              value={note}
              onChange={(e) => setNote(e.target.value)}
              placeholder="Why the voice changes here — the scene, the reveal, the line that turns it."
              style={{ resize: 'vertical' }}
            />
            <div style={helpStyle}>
              Optional, but this is the audit trail. Months from now it is the only
              record of why a hundred segments changed voice at this line.
            </div>
          </div>

          {error && (
            <div
              style={{
                padding: '10px 12px',
                borderRadius: 'var(--hc-radius-lg)',
                backgroundColor: 'var(--hc-danger-subtle)',
                color: 'var(--hc-danger)',
                fontSize: '13px',
              }}
            >
              {error}
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}

/**
 * What actually happened, straight from the service. Every number here is
 * reported by the backend; none is derived in the UI.
 */
function ResultSummary({
  result,
  characterName,
  phaseName,
}: {
  result: BoundaryResult;
  characterName: string | null;
  phaseName: string | null;
}) {
  const rows: Array<[string, string]> = [
    [
      'Range governed by this boundary',
      `segments #${result.from_idx + 1} – #${result.to_idx + 1}`,
    ],
    ['Segments restamped by this call', String(result.segments_restamped)],
    ['Segments of this character in range', String(result.segments_in_range)],
    ['Segments changed anywhere in the file', String(result.segments_changed_in_file)],
  ];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: '8px',
          padding: '12px',
          borderRadius: 'var(--hc-radius-lg)',
          backgroundColor: 'var(--hc-primary-subtle)',
          color: 'var(--hc-primary)',
          fontWeight: 600,
          fontSize: '14px',
        }}
      >
        <ArrowRightIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
        {characterName ?? 'Character'} → {phaseName ?? 'phase'} from segment #
        {result.from_idx + 1}
      </div>

      <div>
        {rows.map(([label, value]) => (
          <div key={label} style={resultRowStyle}>
            <span style={{ color: 'var(--hc-text-subtle)' }}>{label}</span>
            <span style={{ fontWeight: 600, fontFamily: 'var(--hc-font-mono)' }}>{value}</span>
          </div>
        ))}
      </div>

      {result.segments_restamped === 0 && (
        <div style={{ ...helpStyle, marginTop: 0 }}>
          Nothing changed: this boundary was already in force. Re-marking the same point
          is idempotent by design.
        </div>
      )}

      {result.anchor.status === 'anchored' && result.anchor.drifted && (
        <div style={{ ...helpStyle, marginTop: 0 }}>
          The anchor segment has moved since a previous marking; the boundary follows the
          anchor, so it now takes effect at ordinal {result.anchor.effective_idx}.
        </div>
      )}

      <div style={{ ...helpStyle, marginTop: 0 }}>
        Reversible: remove the boundary from the divider row in the grid to restore the
        previous phases.
      </div>
    </div>
  );
}

export default MarkPhaseBoundaryDialog;
