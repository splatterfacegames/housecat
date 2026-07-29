/**
 * Phase Boundary Row
 *
 * The full-width divider the segment grid draws where a character's narrative
 * phase changes, e.g.
 *
 *     ▸ Miyako → Phase 3 "Yandere" (segment 412)
 *
 * Three states, deliberately distinguishable at a glance:
 *
 * - **Human-marked** — a solid rule in the primary tint. A translator decided
 *   this.
 * - **Agent-marked** — a dashed rule in the warning tint, labelled, with a
 *   one-click Confirm. `decided_by` exists for exactly this: an agent can
 *   propose a boundary, but the proposal stays visibly a proposal until a human
 *   adopts it.
 * - **Needs re-anchoring** — the anchor segment is gone, so the backend has
 *   excluded the boundary from materialization. Shown in the danger tint and
 *   explicitly labelled as *not in force*, because a boundary silently applied
 *   at a stale ordinal would move a phase transition to the wrong place.
 */

import { useState, type CSSProperties } from 'react';
import type { BoundaryStatus, CharacterPhase } from '../../types/voice';
import { boundaryLabel } from '../../types/voice';

import ArrowRightIcon from '@mui/icons-material/ArrowRight';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import DeleteOutlineIcon from '@mui/icons-material/DeleteOutline';
import ErrorOutlineOutlinedIcon from '@mui/icons-material/ErrorOutlineOutlined';

type Tone = 'human' | 'agent' | 'broken';

interface ToneStyle {
  accent: string;
  tint: string;
  border: string;
}

// The accent colours use the darker end of each ramp (`*-700`), which the dark
// theme remaps to a brighter value. That keeps the label legible against the
// matching `*-subtle` fill in both themes — the failure mode that has bitten
// this codebase before is a colour that only works in one.
const TONES: Record<Tone, ToneStyle> = {
  human: {
    accent: 'var(--hc-primary)',
    tint: 'var(--hc-primary-subtle)',
    border: '1px solid var(--hc-primary)',
  },
  agent: {
    accent: 'var(--hc-yellow-700)',
    tint: 'var(--hc-warning-subtle)',
    border: '1px dashed var(--hc-warning)',
  },
  broken: {
    accent: 'var(--hc-red-700)',
    tint: 'var(--hc-danger-subtle)',
    border: '1px dashed var(--hc-danger)',
  },
};

/**
 * Pills carry body-text colour with an accent outline rather than accent text
 * on an accent fill, so they stay readable whatever the theme resolves the
 * accent to.
 */
const pillStyle: CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: '4px',
  padding: '1px 8px',
  fontSize: '10px',
  fontWeight: 600,
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
  borderRadius: 'var(--hc-radius-full)',
  color: 'var(--hc-text)',
  backgroundColor: 'transparent',
};

const actionButtonStyle: CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: '4px',
  padding: '2px 10px',
  fontSize: '11px',
  fontWeight: 500,
  border: '1px solid transparent',
  borderRadius: 'var(--hc-radius-full)',
  cursor: 'pointer',
  backgroundColor: 'transparent',
};

interface PhaseBoundaryRowProps {
  status: BoundaryStatus;
  /** Display name of the character whose phase changes, if known. */
  characterName: string | null;
  /** The phase that takes effect, if it has been loaded. */
  phase: CharacterPhase | null;
  /** Adopt an agent-marked boundary as a human decision. */
  onConfirm: (status: BoundaryStatus) => void;
  /** Remove the boundary and re-materialize the file. */
  onClear: (status: BoundaryStatus) => void;
  /** True while a boundary write is in flight. */
  busy?: boolean;
}

export function PhaseBoundaryRow({
  status,
  characterName,
  phase,
  onConfirm,
  onClear,
  busy = false,
}: PhaseBoundaryRowProps) {
  const [isHovered, setIsHovered] = useState(false);

  const { boundary, anchor } = status;
  const needsReanchor = anchor.status === 'needs_reanchor';
  const isAgent = boundary.decided_by === 'agent';

  const tone: Tone = needsReanchor ? 'broken' : isAgent ? 'agent' : 'human';
  const { accent, tint, border } = TONES[tone];

  // The ordinal the boundary actually takes effect at, shown one-based to match
  // the grid's own numbering. Never computed from anything but the backend's
  // anchor resolution.
  const effective = needsReanchor ? boundary.from_idx : anchor.effective_idx;
  const drifted = anchor.status === 'anchored' && anchor.drifted;

  const label = boundaryLabel(
    characterName ?? 'Unknown character',
    phase,
    effective + 1
  );

  return (
    <div
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: '10px',
        flexWrap: 'wrap',
        padding: '6px 16px 6px 20px',
        backgroundColor: tint,
        borderTop: border,
        borderBottom: border,
        fontSize: '12px',
        color: 'var(--hc-text)',
      }}
    >
      <ArrowRightIcon sx={{ fontSize: 18 }} style={{ color: accent, flexShrink: 0 }} />

      <span style={{ fontWeight: 600, color: 'var(--hc-text)' }}>{label}</span>

      {isAgent && (
        <span style={{ ...pillStyle, border: `1px solid ${accent}` }}>
          <SmartToyOutlinedIcon sx={{ fontSize: 11 }} style={{ color: accent }} />
          Agent-marked
        </span>
      )}

      {needsReanchor && (
        <span style={{ ...pillStyle, border: `1px solid ${accent}` }}>
          <ErrorOutlineOutlinedIcon sx={{ fontSize: 11 }} style={{ color: accent }} />
          Not in force — needs re-anchoring
        </span>
      )}

      {drifted && (
        <span
          style={{ fontSize: '11px', color: 'var(--hc-text-subtle)' }}
          title={`Recorded at ordinal ${boundary.from_idx}; the anchor segment has since moved to ${effective}. The boundary follows the anchor.`}
        >
          anchor moved from #{boundary.from_idx + 1}
        </span>
      )}

      {boundary.note && (
        <span
          style={{
            fontSize: '11px',
            color: 'var(--hc-text-subtle)',
            fontStyle: 'italic',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
            maxWidth: '360px',
          }}
          title={boundary.note}
        >
          “{boundary.note}”
        </span>
      )}

      <span style={{ flex: 1 }} />

      {isAgent && !needsReanchor && (
        <button
          type="button"
          disabled={busy}
          onClick={(e) => {
            e.stopPropagation();
            onConfirm(status);
          }}
          style={{
            ...actionButtonStyle,
            color: accent,
            borderColor: accent,
            cursor: busy ? 'wait' : 'pointer',
            opacity: busy ? 0.5 : 1,
          }}
          title="Adopt this agent-proposed boundary as your own decision"
        >
          <CheckCircleOutlineIcon sx={{ fontSize: 13 }} />
          Confirm
        </button>
      )}

      <button
        type="button"
        disabled={busy}
        onClick={(e) => {
          e.stopPropagation();
          onClear(status);
        }}
        style={{
          ...actionButtonStyle,
          color: 'var(--hc-red-700)',
          opacity: busy ? 0.4 : isHovered ? 1 : 0,
          cursor: busy ? 'wait' : 'pointer',
        }}
        title="Remove this phase boundary and re-materialize the file"
      >
        <DeleteOutlineIcon sx={{ fontSize: 13 }} />
        Remove
      </button>
    </div>
  );
}

export default PhaseBoundaryRow;
