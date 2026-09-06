/**
 * Speaker Chip
 *
 * The gutter marker on a segment row that says who is speaking.
 *
 * The whole point of this chip is the difference between two states:
 *
 * - **Resolved** — an alias mapped the raw tag to a character, so the chip
 *   shows the character's name (and its narrative phase where one is in force)
 *   in the app's primary tint. This segment participates in voice-scoped
 *   matching.
 * - **Raw** — the file carried a speaker tag that nothing resolves. It renders
 *   muted, dashed and in the raw script exactly as authored, because it is
 *   evidence rather than an answer, and it is an item in the unattributed
 *   work queue until someone maps it.
 *
 * A segment with neither renders nothing at all: absent attribution is silent
 * and behaves exactly as it did before Milestone B.
 */

import type { CSSProperties } from 'react';
import type { Segment } from '../../types/segment';
import { useVoiceStore } from '../../stores/voiceStore';

import {
  Speech as RecordVoiceOverOutlinedIcon,
  CircleHelp as HelpOutlineOutlinedIcon,
} from 'lucide-react';

const baseChipStyle: CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: '4px',
  maxWidth: '100%',
  padding: '1px 8px 1px 6px',
  fontSize: '11px',
  lineHeight: 1.6,
  borderRadius: 'var(--hc-radius-full)',
  whiteSpace: 'nowrap',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
};

/** A resolved speaker: we know who this is. */
const resolvedChipStyle: CSSProperties = {
  ...baseChipStyle,
  backgroundColor: 'var(--hc-primary-subtle)',
  color: 'var(--hc-primary)',
  border: '1px solid transparent',
  fontWeight: 500,
};

/**
 * An unresolved raw tag: there is a tag here we have not mapped. Deliberately
 * quieter and visibly provisional — dashed, muted, no fill.
 */
const rawChipStyle: CSSProperties = {
  ...baseChipStyle,
  backgroundColor: 'transparent',
  color: 'var(--hc-text-subtle)',
  border: '1px dashed var(--hc-border-bold)',
  fontStyle: 'italic',
  fontWeight: 400,
};

const phasePartStyle: CSSProperties = {
  opacity: 0.75,
  fontWeight: 400,
};

interface SpeakerChipProps {
  segment: Segment;
}

export function SpeakerChip({ segment }: SpeakerChipProps) {
  const charactersById = useVoiceStore((s) => s.charactersById);
  const phasesById = useVoiceStore((s) => s.phasesById);

  const raw = segment.speaker_raw?.trim() || null;
  const character = segment.speaker_id ? charactersById[segment.speaker_id] : undefined;

  // Nothing was attributed and no tag was found: stay out of the way entirely.
  if (!raw && !character) return null;

  if (!character) {
    // A raw tag with no character behind it. Show the tag verbatim — original
    // script, original casing — because that is the evidence a translator maps.
    return (
      <span
        style={rawChipStyle}
        title={`Unmapped speaker tag "${raw}" — map it to a character in the Voice view to enable voice-scoped matching`}
      >
        <HelpOutlineOutlinedIcon aria-hidden="true" size={11} style={{ flexShrink: 0 }} />
        {raw}
      </span>
    );
  }

  const phase = segment.phase_id ? phasesById[segment.phase_id] : undefined;

  const titleParts = [`Speaker: ${character.name}`];
  if (raw && raw !== character.name) titleParts.push(`tag: "${raw}"`);
  if (segment.speaker_source) titleParts.push(`via ${segment.speaker_source}`);
  if (phase) {
    titleParts.push(
      `phase: ${phase.name}${segment.phase_source ? ` (${segment.phase_source})` : ''}`
    );
  }

  return (
    <span style={resolvedChipStyle} title={titleParts.join(' · ')}>
      <RecordVoiceOverOutlinedIcon aria-hidden="true" size={11} style={{ flexShrink: 0 }} />
      {character.name}
      {phase && <span style={phasePartStyle}>· {phase.name}</span>}
    </span>
  );
}

export default SpeakerChip;
