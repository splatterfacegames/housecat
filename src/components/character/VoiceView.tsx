/**
 * Voice View
 *
 * Home for the voice model: the project's characters, each one's narrative
 * phases and the boundaries that put them in force, and the work queue of
 * speaker tags nothing resolves yet.
 *
 * Boundaries are *marked* in the editor, from the segment where the phase
 * starts — that is the only place with the context to make the judgement. This
 * view is where the resulting structure is read, audited and corrected.
 */

import { useEffect, useState } from 'react';
import { useVoiceStore } from '../../stores/voiceStore';
import { useProjectStore } from '../../stores/projectStore';
import { PhaseTimeline } from './PhaseTimeline';
import { UnattributedSpeakersPanel } from './UnattributedSpeakersPanel';
import { toast } from '../ui/Toast';
import { Button } from '../ui/Button';
import { sortPhases } from '../../types/voice';

import {
  UserRound as PersonOutlineIcon,
  Plus as AddIcon,
  Route as AltRouteOutlinedIcon,
  UserRoundSearch as PersonSearchOutlinedIcon,
  RefreshCw as RefreshOutlinedIcon,
} from 'lucide-react';

type Tab = 'phases' | 'speakers';

/** Portable slug for a name: lowercase, ascii-ish, dash-separated. */
function slugify(value: string): string {
  return value
    .normalize('NFC')
    .toLowerCase()
    .replace(/[^\p{Letter}\p{Number}]+/gu, '-')
    .replace(/^-+|-+$/g, '');
}

export function VoiceView() {
  const currentProject = useProjectStore((s) => s.currentProject);

  const characters = useVoiceStore((s) => s.characters);
  const phasesByCharacter = useVoiceStore((s) => s.phasesByCharacter);
  const unattributed = useVoiceStore((s) => s.unattributed);
  const isLoading = useVoiceStore((s) => s.isLoading);
  const error = useVoiceStore((s) => s.error);
  const setProjectId = useVoiceStore((s) => s.setProjectId);
  const reload = useVoiceStore((s) => s.reload);
  const createCharacter = useVoiceStore((s) => s.createCharacter);
  const createPhase = useVoiceStore((s) => s.createPhase);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>('phases');

  useEffect(() => {
    setProjectId(currentProject?.id ?? null);
  }, [currentProject?.id, setProjectId]);

  // Keep a sensible selection as the library loads or changes underneath.
  useEffect(() => {
    if (characters.length === 0) {
      setSelectedId(null);
    } else if (!selectedId || !characters.some((c) => c.id === selectedId)) {
      setSelectedId(characters[0]?.id ?? null);
    }
  }, [characters, selectedId]);

  const handleNewCharacter = async () => {
    const name = window.prompt('Character name');
    if (!name?.trim()) return;

    const key = window.prompt(
      'Portable key — this is written into every translation unit as voice_character_key, so keep it stable',
      slugify(name)
    );
    if (!key?.trim()) return;

    try {
      const character = await createCharacter(key.trim(), name.trim());
      setSelectedId(character.id);
      toast.success(`Created ${character.name}`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Failed to create character');
    }
  };

  const handleNewPhase = async () => {
    if (!selectedId) return;

    const name = window.prompt('Phase name, e.g. "Yandere"');
    if (!name?.trim()) return;

    const existing = sortPhases(phasesByCharacter[selectedId] ?? []);
    const suggested = `p${existing.length + 1}-${slugify(name)}`;
    const key = window.prompt(
      'Portable phase key — written into translation units as voice_phase_key',
      suggested
    );
    if (!key?.trim()) return;

    try {
      await createPhase(selectedId, key.trim(), name.trim());
      toast.success(`Added phase ${name.trim()}`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Failed to create phase');
    }
  };

  const selected = characters.find((c) => c.id === selectedId) ?? null;

  return (
    <div style={{ height: '100%', display: 'flex' }}>
      {/* Character list */}
      <div
        style={{
          width: '280px',
          flexShrink: 0,
          borderRight: '1px solid var(--hc-border)',
          display: 'flex',
          flexDirection: 'column',
          backgroundColor: 'var(--hc-bg-sidebar)',
        }}
      >
        <div
          style={{
            padding: '16px',
            borderBottom: '1px solid var(--hc-border)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: '8px',
          }}
        >
          <h2 style={{ margin: 0, fontSize: '18px', fontWeight: 500, color: 'var(--hc-text)' }}>
            Voice
          </h2>
          <div style={{ display: 'flex', gap: '4px' }}>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => void reload()}
              disabled={isLoading}
              title="Reload characters, phases and boundaries"
            >
              <RefreshOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => void handleNewCharacter()}
              title="Create a character"
              style={{ color: 'var(--hc-primary)' }}
            >
              <AddIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            </Button>
          </div>
        </div>

        <div style={{ flex: 1, overflowY: 'auto', padding: '8px' }}>
          {characters.length === 0 ? (
            <div style={{ padding: '24px', textAlign: 'center', color: 'var(--hc-text-subtle)' }}>
              <PersonOutlineIcon aria-hidden="true" size={32} style={{ flexShrink: 0, opacity: 0.5, marginBottom: '8px' }} />
              <p style={{ margin: 0, fontSize: '14px' }}>No characters yet</p>
              <p style={{ margin: '8px 0 0', fontSize: '12px', lineHeight: 1.5 }}>
                Characters are library-global, so a voice you define here stays reusable in
                the sequel.
              </p>
            </div>
          ) : (
            characters.map((character) => {
              const isSelected = character.id === selectedId;
              const phaseCount = (phasesByCharacter[character.id] ?? []).length;

              return (
                <Button
                  key={character.id}
                  type="button"
                  variant="ghost"
                  fullWidth
                  aria-pressed={isSelected}
                  onClick={() => setSelectedId(character.id)}
                  style={{
                    width: '100%',
                    display: 'block',
                    alignItems: 'center',
                    gap: '8px',
                    padding: '10px 12px',
                    marginBottom: '2px',
                    borderRadius: 'var(--hc-radius-md)',
                    border: 'none',
                    cursor: 'pointer',
                    textAlign: 'left',
                    fontSize: '14px',
                    fontWeight: 500,
                    backgroundColor: isSelected ? 'var(--hc-bg-selected)' : 'transparent',
                    color: isSelected ? 'var(--hc-primary)' : 'var(--hc-text)',
                  }}
                >
                  <span style={{ display: 'flex', alignItems: 'center', gap: '8px', width: '100%' }}>
                  <PersonOutlineIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                  <span
                    style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
                  >
                    {character.name}
                  </span>
                  <span
                    style={{
                      marginLeft: 'auto',
                      fontSize: '12px',
                      color: 'var(--hc-text-subtle)',
                      flexShrink: 0,
                    }}
                    title={`${phaseCount} phase${phaseCount === 1 ? '' : 's'}`}
                  >
                    {phaseCount}
                  </span>
                  </span>
                </Button>
              );
            })
          )}
        </div>
      </div>

      {/* Detail */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        {/* Tabs */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '4px',
            padding: '0 16px',
            borderBottom: '1px solid var(--hc-border)',
            backgroundColor: 'var(--hc-bg-card)',
          }}
        >
          <TabButton
            active={tab === 'phases'}
            onClick={() => setTab('phases')}
            icon={<AltRouteOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />}
            label="Phases & boundaries"
          />
          <TabButton
            active={tab === 'speakers'}
            onClick={() => setTab('speakers')}
            icon={<PersonSearchOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />}
            label={
              unattributed.length > 0
                ? `Unattributed speakers (${unattributed.length})`
                : 'Unattributed speakers'
            }
          />
          <span style={{ flex: 1 }} />
          {tab === 'phases' && selected && (
            <Button
              type="button"
              variant="primary"
              onClick={() => void handleNewPhase()}
              style={{ margin: '8px 0' }}
            >
              <AddIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
              New phase
            </Button>
          )}
        </div>

        {error && (
          <div
            style={{
              padding: '10px 16px',
              fontSize: '13px',
              backgroundColor: 'var(--hc-danger-subtle)',
              color: 'var(--hc-danger)',
            }}
          >
            {error}
          </div>
        )}

        <div style={{ flex: 1, overflowY: 'auto' }}>
          {tab === 'speakers' ? (
            <UnattributedSpeakersPanel />
          ) : selected ? (
            <div style={{ padding: '16px 24px' }}>
              <div style={{ marginBottom: '8px' }}>
                <h3 style={{ margin: 0, fontSize: '16px', fontWeight: 600, color: 'var(--hc-text)' }}>
                  {selected.name}
                </h3>
                <div
                  style={{
                    fontSize: '12px',
                    fontFamily: 'var(--hc-font-mono)',
                    color: 'var(--hc-text-subtlest)',
                  }}
                  title="Portable character key, written into translation units as voice_character_key"
                >
                  {selected.key}
                  {selected.series ? ` · ${selected.series}` : ''}
                </div>
              </div>
              <PhaseTimeline characterId={selected.id} />
            </div>
          ) : (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                height: '100%',
                color: 'var(--hc-text-subtle)',
                fontSize: '14px',
              }}
            >
              Select a character to see its phases.
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function TabButton({
  active,
  onClick,
  icon,
  label,
}: {
  active: boolean;
  onClick: () => void;
  icon: React.ReactNode;
  label: string;
}) {
  return (
    <Button
      type="button"
      variant="ghost"
      leftIcon={icon}
      aria-pressed={active}
      onClick={onClick}
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: '6px',
        padding: '12px 12px',
        fontSize: '13px',
        fontWeight: 500,
        border: 'none',
        backgroundColor: 'transparent',
        cursor: 'pointer',
        color: active ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
        borderBottom: active ? '2px solid var(--hc-primary)' : '2px solid transparent',
      }}
    >
      {label}
    </Button>
  );
}

export default VoiceView;
