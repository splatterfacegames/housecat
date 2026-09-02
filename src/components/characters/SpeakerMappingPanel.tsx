/**
 * Speaker Mapping Panel
 *
 * Speakers come from the tags the imported script already carries (e.g. the
 * LocJAM Lua kit's `{INES, scene.moon}` comments). Linking one to a card is
 * what gives a segment a character identity.
 */

import { useMemo, useState } from 'react';
import { useCharacterStore } from '../../stores/characterStore';

interface Props {
  projectId: string;
}

export function SpeakerMappingPanel({ projectId }: Props) {
  const { speakers, cards, setSpeakerCard, createCard, loadCards } = useCharacterStore();
  const [query, setQuery] = useState('');
  const [onlyUnlinked, setOnlyUnlinked] = useState(false);

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return speakers.filter(
      (speaker) =>
        (!needle || speaker.speaker.toLowerCase().includes(needle)) &&
        (!onlyUnlinked || !speaker.card_id)
    );
  }, [speakers, query, onlyUnlinked]);

  const unlinkedCount = speakers.filter((s) => !s.card_id).length;

  const handleCreateFor = async (speaker: string) => {
    const card = await createCard(projectId, speaker);
    if (!card) return;
    await setSpeakerCard(projectId, speaker, card.id);
    if (useCharacterStore.getState().activeProjectId !== projectId) return;
    await loadCards(projectId);
  };

  return (
    <div style={{ flex: 1, overflowY: 'auto', padding: '16px 24px' }}>
      <div style={{ display: 'flex', gap: '12px', alignItems: 'center', marginBottom: '16px' }}>
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search speakers…"
          style={{
            flex: 1,
            maxWidth: '280px',
            padding: '8px 10px',
            backgroundColor: 'var(--hc-bg-input)',
            border: '1px solid var(--hc-border)',
            borderRadius: '4px',
            fontSize: '13px',
            color: 'var(--hc-text)',
            outline: 'none',
          }}
        />
        <label
          style={{
            display: 'flex',
            gap: '6px',
            alignItems: 'center',
            fontSize: '12px',
            color: 'var(--hc-text-subtle)',
            cursor: 'pointer',
          }}
        >
          <input
            type="checkbox"
            checked={onlyUnlinked}
            onChange={(e) => setOnlyUnlinked(e.target.checked)}
          />
          Unlinked only ({unlinkedCount})
        </label>
      </div>

      {speakers.length === 0 ? (
        <div
          style={{
            padding: '32px 0',
            textAlign: 'center',
            fontSize: '13px',
            color: 'var(--hc-text-subtle)',
            lineHeight: 1.6,
          }}
        >
          No speakers found in this project&apos;s text. Speakers are read from
          the tags in imported files — a script without speaker tags has none to
          map.
        </div>
      ) : (
        <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '13px' }}>
          <thead>
            <tr style={{ color: 'var(--hc-text-subtle)', textAlign: 'left' }}>
              <th style={{ padding: '6px 8px', fontWeight: 500 }}>Speaker</th>
              <th style={{ padding: '6px 8px', fontWeight: 500 }}>Lines</th>
              <th style={{ padding: '6px 8px', fontWeight: 500 }}>Character card</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {visible.map((speaker) => (
              <tr
                key={speaker.speaker}
                style={{ borderTop: '1px solid var(--hc-border)', color: 'var(--hc-text)' }}
              >
                <td style={{ padding: '8px' }}>{speaker.speaker}</td>
                <td style={{ padding: '8px', color: 'var(--hc-text-subtle)' }}>
                  {speaker.segment_count}
                </td>
                <td style={{ padding: '8px' }}>
                  <select
                    value={speaker.card_id ?? ''}
                    onChange={(e) =>
                      setSpeakerCard(projectId, speaker.speaker, e.target.value || null)
                    }
                    style={{
                      padding: '6px 8px',
                      minWidth: '200px',
                      backgroundColor: 'var(--hc-bg-input)',
                      border: '1px solid var(--hc-border)',
                      borderRadius: '4px',
                      fontSize: '13px',
                      color: 'var(--hc-text)',
                    }}
                  >
                    <option value="">— not linked —</option>
                    {cards.map((card) => (
                      <option key={card.id} value={card.id}>
                        {card.data.name}
                      </option>
                    ))}
                  </select>
                </td>
                <td style={{ padding: '8px', textAlign: 'right' }}>
                  {!speaker.card_id && (
                    <button
                      onClick={() => handleCreateFor(speaker.speaker)}
                      className="btn btn-secondary"
                    >
                      Create card
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
