/**
 * Phase Timeline
 *
 * A character's narrative phases in order, each with the boundaries that put it
 * in force.
 *
 * The timeline is the answer to "where does this voice actually apply?" — and
 * it answers it only from stored boundaries. A phase with no boundaries is
 * shown as exactly that: defined but never entered (unless it is the default
 * phase, which applies wherever no boundary covers a segment). The UI never
 * fills that gap with a guess.
 */

import { useEffect } from 'react';
import { useVoiceStore } from '../../stores/voiceStore';
import { useProjectStore } from '../../stores/projectStore';
import { sortPhases, type BoundaryStatus, type CharacterPhase } from '../../types/voice';

import {
  Bot as SmartToyOutlinedIcon,
  UserRound as PersonOutlineIcon,
  CircleAlert as ErrorOutlineOutlinedIcon,
  FileText as DescriptionOutlinedIcon,
} from 'lucide-react';

const RAIL_LEFT = '15px';

const pillStyle: React.CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  gap: '4px',
  padding: '1px 8px',
  fontSize: '10px',
  fontWeight: 600,
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
  borderRadius: 'var(--hc-radius-full)',
};

interface PhaseTimelineProps {
  characterId: string;
}

export function PhaseTimeline({ characterId }: PhaseTimelineProps) {
  const character = useVoiceStore((s) => s.charactersById[characterId]);
  const phasesByCharacter = useVoiceStore((s) => s.phasesByCharacter);
  const boundaries = useVoiceStore((s) => s.boundaries);
  const loadPhases = useVoiceStore((s) => s.loadPhases);
  const files = useProjectStore((s) => s.files);

  const loaded = phasesByCharacter[characterId];

  useEffect(() => {
    if (characterId && !loaded) void loadPhases(characterId);
  }, [characterId, loaded, loadPhases]);

  const phases = sortPhases(loaded ?? []);
  const mine = boundaries.filter((b) => b.boundary.character_id === characterId);

  const fileName = (fileId: string): string =>
    files.find((f) => f.id === fileId)?.filename ?? fileId.slice(0, 8);

  if (!character) {
    return (
      <div style={{ padding: '24px', color: 'var(--hc-text-subtle)', fontSize: '14px' }}>
        Character not found.
      </div>
    );
  }

  if (phases.length === 0) {
    return (
      <div style={{ padding: '24px', color: 'var(--hc-text-subtle)', fontSize: '14px' }}>
        <p style={{ margin: 0 }}>
          {character.name} has no phases yet.
        </p>
        <p style={{ margin: '8px 0 0', fontSize: '13px' }}>
          A phase is what actually carries voice — import a SillyTavern card or add one by
          hand, then mark where it starts from a segment's context menu.
        </p>
      </div>
    );
  }

  return (
    <div style={{ position: 'relative', padding: '8px 0' }}>
      {/* The rail */}
      <div
        style={{
          position: 'absolute',
          left: RAIL_LEFT,
          top: '16px',
          bottom: '16px',
          width: '2px',
          backgroundColor: 'var(--hc-border)',
        }}
      />

      {phases.map((phase) => (
        <PhaseNode
          key={phase.id}
          phase={phase}
          isDefault={character.default_phase_id === phase.id}
          boundaries={mine.filter((b) => b.boundary.phase_id === phase.id)}
          fileName={fileName}
        />
      ))}
    </div>
  );
}

function PhaseNode({
  phase,
  isDefault,
  boundaries,
  fileName,
}: {
  phase: CharacterPhase;
  isDefault: boolean;
  boundaries: BoundaryStatus[];
  fileName: (fileId: string) => string;
}) {
  // Boundaries read best in the order they occur in the script.
  const ordered = [...boundaries].sort((a, b) => {
    const ai =
      a.anchor.status === 'needs_reanchor' ? a.boundary.from_idx : a.anchor.effective_idx;
    const bi =
      b.anchor.status === 'needs_reanchor' ? b.boundary.from_idx : b.anchor.effective_idx;
    return a.boundary.file_id.localeCompare(b.boundary.file_id) || ai - bi;
  });

  return (
    <div style={{ position: 'relative', paddingLeft: '44px', paddingBottom: '20px' }}>
      {/* Node marker */}
      <div
        style={{
          position: 'absolute',
          left: '8px',
          top: '2px',
          width: '16px',
          height: '16px',
          borderRadius: '50%',
          backgroundColor: ordered.length > 0 ? 'var(--hc-primary)' : 'var(--hc-bg-card)',
          border: `2px solid ${ordered.length > 0 ? 'var(--hc-primary)' : 'var(--hc-border-bold)'}`,
        }}
      />

      <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' }}>
        <span style={{ fontSize: '11px', color: 'var(--hc-text-subtle)', fontWeight: 600 }}>
          PHASE {phase.phase_index + 1}
        </span>
        <span style={{ fontSize: '15px', fontWeight: 600, color: 'var(--hc-text)' }}>
          {phase.name}
        </span>
        <span
          style={{
            fontSize: '11px',
            fontFamily: 'var(--hc-font-mono)',
            color: 'var(--hc-text-subtlest)',
          }}
          title="Portable phase key, written into translation units as voice_phase_key"
        >
          {phase.key}
        </span>
        {isDefault && (
          <span
            style={{
              ...pillStyle,
              backgroundColor: 'var(--hc-primary-subtle)',
              color: 'var(--hc-primary)',
            }}
            title="Applies wherever no boundary covers a segment"
          >
            Default
          </span>
        )}
      </div>

      {phase.description && (
        <p
          style={{
            margin: '4px 0 0',
            fontSize: '13px',
            color: 'var(--hc-text-subtle)',
            lineHeight: 1.5,
          }}
        >
          {phase.description}
        </p>
      )}

      {/* Boundaries that put this phase in force */}
      <div style={{ marginTop: '8px', display: 'flex', flexDirection: 'column', gap: '4px' }}>
        {ordered.length === 0 ? (
          <span style={{ fontSize: '12px', color: 'var(--hc-text-subtlest)', fontStyle: 'italic' }}>
            {isDefault
              ? 'No boundaries — applies by default wherever nothing else does.'
              : 'No boundaries yet — this phase is defined but never entered.'}
          </span>
        ) : (
          ordered.map((status) => (
            <BoundaryLine key={status.boundary.id} status={status} fileName={fileName} />
          ))
        )}
      </div>
    </div>
  );
}

function BoundaryLine({
  status,
  fileName,
}: {
  status: BoundaryStatus;
  fileName: (fileId: string) => string;
}) {
  const { boundary, anchor } = status;
  const needsReanchor = anchor.status === 'needs_reanchor';
  const isAgent = boundary.decided_by === 'agent';
  const idx = needsReanchor ? boundary.from_idx : anchor.effective_idx;

  // Darker ramp values so the label survives the light theme; the dark theme
  // remaps both to a brighter tone.
  const accent = needsReanchor
    ? 'var(--hc-red-700)'
    : isAgent
    ? 'var(--hc-yellow-700)'
    : 'var(--hc-text-subtle)';

  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: '8px',
        flexWrap: 'wrap',
        fontSize: '12px',
        color: 'var(--hc-text-subtle)',
      }}
    >
      <DescriptionOutlinedIcon aria-hidden="true" size={13} style={{ flexShrink: 0 }} />
      <span style={{ fontFamily: 'var(--hc-font-mono)' }}>{fileName(boundary.file_id)}</span>
      <span style={{ color: 'var(--hc-text)' }}>from segment #{idx + 1}</span>

      <span
        style={{
          ...pillStyle,
          backgroundColor: 'transparent',
          border: `1px solid ${accent}`,
          color: accent,
        }}
      >
        {isAgent ? <SmartToyOutlinedIcon aria-hidden="true" size={10} style={{ flexShrink: 0 }} /> : <PersonOutlineIcon aria-hidden="true" size={10} style={{ flexShrink: 0 }} />}
        {isAgent ? 'Agent' : 'Human'}
      </span>

      {needsReanchor && (
        <span
          style={{ ...pillStyle, backgroundColor: 'var(--hc-danger-subtle)', color: 'var(--hc-red-700)' }}
          title="The anchor segment is gone, so this boundary is excluded from materialization until a human re-marks it"
        >
          <ErrorOutlineOutlinedIcon aria-hidden="true" size={10} style={{ flexShrink: 0 }} />
          Needs re-anchoring
        </span>
      )}

      {anchor.status === 'anchored' && anchor.drifted && (
        <span
          style={{ fontSize: '11px', color: 'var(--hc-text-subtlest)' }}
          title={`Recorded at ordinal ${boundary.from_idx}; follows its anchor to ${anchor.effective_idx}`}
        >
          anchor moved
        </span>
      )}

      {boundary.note && (
        <span
          style={{
            fontStyle: 'italic',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
            maxWidth: '280px',
          }}
          title={boundary.note}
        >
          “{boundary.note}”
        </span>
      )}
    </div>
  );
}

export default PhaseTimeline;
