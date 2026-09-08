/**
 * Characters View
 *
 * Gallery of the project's character cards plus the card editor, a
 * SillyTavern-style preview, speaker mapping, revision history and the rework
 * queue that card revisions can feed — only when the translator asks.
 */

import { useEffect, useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useCharacterStore } from '../../stores/characterStore';
import { CharacterCardEditor } from '../characters/CharacterCardEditor';
import { CharacterCardPreview } from '../characters/CharacterCardPreview';
import { SpeakerMappingPanel } from '../characters/SpeakerMappingPanel';
import { ReworkQueuePanel } from '../characters/ReworkQueuePanel';
import { VoiceLibraryView } from '../characters/VoiceLibraryView';
import { openDialog } from '../../lib/tauri';
import { Download as ArrowDownTrayIcon, Plus as PlusIcon } from 'lucide-react';
type Tab = 'card' | 'preview' | 'speakers' | 'rework' | 'history' | 'voices';

const TABS: Array<{ id: Tab; label: string }> = [
  { id: 'card', label: 'Card' },
  { id: 'preview', label: 'Preview' },
  { id: 'speakers', label: 'Speakers' },
  { id: 'rework', label: 'Rework' },
  { id: 'history', label: 'History' },
  { id: 'voices', label: 'Narrative voices' },
];

export function CharactersView() {
  const { currentProject } = useProjectStore();
  const {
    cards,
    speakers,
    revisions,
    selectedCardId,
    error,
    isLoading,
    loadCards,
    selectCard,
    createCard,
    importCard,
    clearError,
  } = useCharacterStore();
  const [tab, setTab] = useState<Tab>('card');

  useEffect(() => {
    if (currentProject) loadCards(currentProject.id);
  }, [currentProject, loadCards]);

  const selectedCard = cards.find((c) => c.id === selectedCardId) ?? null;

  const handleCreate = async () => {
    if (!currentProject) return;
    const name = window.prompt('Character name');
    if (!name?.trim()) return;
    await createCard(currentProject.id, name.trim());
    setTab('card');
  };

  const handleImport = async () => {
    if (!currentProject) return;
    const selected = await openDialog({
      multiple: false,
      title: 'Import a SillyTavern character card',
      filters: [
        { name: 'Character cards', extensions: ['png', 'json'] },
        { name: 'All Files', extensions: ['*'] },
      ],
    });
    if (typeof selected !== 'string') return;
    await importCard(currentProject.id, selected);
    setTab('card');
  };

  if (!currentProject) return null;

  const linkedSpeakerCount = (cardId: string) =>
    speakers.filter((s) => s.card_id === cardId).length;

  return (
    <div style={{ height: '100%', display: 'flex' }}>
      {/* Card gallery */}
      <div
        style={{
          width: '280px',
          borderRight: '1px solid var(--hc-border)',
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        <div
          style={{
            padding: '16px',
            borderBottom: '1px solid var(--hc-border)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <h2 style={{ fontSize: '18px', fontWeight: 500, color: 'var(--hc-text)' }}>
            Characters
          </h2>
          <div style={{ display: 'flex', gap: '4px' }}>
            <button
              onClick={handleImport}
              title="Import a SillyTavern card (.png or .json)"
              style={{
                padding: '6px',
                borderRadius: '4px',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'var(--hc-primary)',
              }}
            >
              <ArrowDownTrayIcon style={{ width: '18px', height: '18px' }} />
            </button>
            <button
              onClick={handleCreate}
              title="New character card"
              style={{
                padding: '6px',
                borderRadius: '4px',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'var(--hc-primary)',
              }}
            >
              <PlusIcon style={{ width: '18px', height: '18px' }} />
            </button>
          </div>
        </div>

        <div style={{ flex: 1, overflowY: 'auto', padding: '8px' }}>
          {isLoading && cards.length === 0 ? (
            <div
              style={{
                padding: '24px 8px',
                fontSize: '13px',
                color: 'var(--hc-text-subtle)',
                textAlign: 'center',
              }}
            >
              Loading…
            </div>
          ) : cards.length === 0 ? (
            <div
              style={{
                padding: '24px 12px',
                fontSize: '13px',
                color: 'var(--hc-text-subtle)',
                textAlign: 'center',
                lineHeight: 1.6,
              }}
            >
              No character cards yet. Create one per speaker in the script, or
              import a card you already have from SillyTavern.
              <div style={{ marginTop: '12px', display: 'flex', gap: '8px', justifyContent: 'center' }}>
                <button onClick={handleCreate} className="btn btn-primary">
                  New card
                </button>
                <button onClick={handleImport} className="btn btn-secondary">
                  Import
                </button>
              </div>
            </div>
          ) : (
            cards.map((card) => {
              const isSelected = card.id === selectedCardId;
              const linked = linkedSpeakerCount(card.id);
              return (
                <div
                  key={card.id}
                  onClick={() => selectCard(card.id)}
                  style={{
                    padding: '10px 12px',
                    borderRadius: '4px',
                    cursor: 'pointer',
                    marginBottom: '4px',
                    backgroundColor: isSelected ? 'var(--hc-bg-hover)' : 'transparent',
                    border: `1px solid ${isSelected ? 'var(--hc-primary)' : 'transparent'}`,
                  }}
                >
                  <div style={{ fontSize: '14px', fontWeight: 500, color: 'var(--hc-text)' }}>
                    {card.data.name}
                  </div>
                  <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                    rev {card.revision} ·{' '}
                    {linked === 0
                      ? 'no speaker linked'
                      : `${linked} speaker${linked === 1 ? '' : 's'}`}
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>

      {/* Detail */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minWidth: 0 }}>
        {error && (
          <div
            style={{
              margin: '16px 24px 0',
              padding: '12px',
              borderRadius: '3px',
              fontSize: '14px',
              display: 'flex',
              justifyContent: 'space-between',
              gap: '12px',
              backgroundColor: 'var(--hc-danger-subtle)',
              color: 'var(--hc-red-700)',
              border: '1px solid var(--hc-red-400)',
            }}
          >
            <span>{error}</span>
            <button
              onClick={clearError}
              style={{
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'inherit',
              }}
            >
              Dismiss
            </button>
          </div>
        )}

        <div
          style={{
            display: 'flex',
            gap: '4px',
            padding: '12px 24px 0',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          {TABS.map(({ id, label }) => (
            <button
              key={id}
              onClick={() => setTab(id)}
              style={{
                padding: '8px 14px',
                fontSize: '13px',
                background: 'transparent',
                border: 'none',
                borderBottom: `2px solid ${tab === id ? 'var(--hc-primary)' : 'transparent'}`,
                color: tab === id ? 'var(--hc-text)' : 'var(--hc-text-subtle)',
                cursor: 'pointer',
                fontWeight: tab === id ? 600 : 400,
              }}
            >
              {label}
            </button>
          ))}
        </div>

        {tab === 'voices' ? (
          <VoiceLibraryView projectId={currentProject.id} />
        ) : tab === 'speakers' ? (
          <SpeakerMappingPanel projectId={currentProject.id} />
        ) : tab === 'rework' ? (
          <ReworkQueuePanel projectId={currentProject.id} />
        ) : !selectedCard ? (
          <div
            style={{
              flex: 1,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              color: 'var(--hc-text-subtle)',
              fontSize: '14px',
            }}
          >
            Select a character card
          </div>
        ) : tab === 'card' ? (
          <CharacterCardEditor card={selectedCard} projectId={currentProject.id} />
        ) : tab === 'preview' ? (
          <div style={{ flex: 1, overflowY: 'auto' }}>
            <CharacterCardPreview card={selectedCard} />
          </div>
        ) : (
          <div style={{ flex: 1, overflowY: 'auto', padding: '16px 24px' }}>
            {revisions.length === 0 ? (
              <div
                style={{
                  padding: '32px 0',
                  textAlign: 'center',
                  color: 'var(--hc-text-subtle)',
                  fontSize: '13px',
                }}
              >
                No revisions recorded yet.
              </div>
            ) : (
              revisions.map((revision) => (
                <div
                  key={revision.revision}
                  style={{
                    padding: '12px 0',
                    borderBottom: '1px solid var(--hc-border)',
                  }}
                >
                  <div style={{ fontSize: '13px', color: 'var(--hc-text)', fontWeight: 500 }}>
                    Revision {revision.revision}
                    {revision.revision === selectedCard.revision ? ' (current)' : ''}
                  </div>
                  <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                    {new Date(revision.created_at).toLocaleString()}
                    {revision.note ? ` · ${revision.note}` : ''}
                  </div>
                  <details style={{ marginTop: '8px' }}>
                    <summary style={{ fontSize: '12px', color: 'var(--hc-primary)', cursor: 'pointer' }}>View snapshot</summary>
                    <pre style={{ whiteSpace: 'pre-wrap', fontSize: '12px', color: 'var(--hc-text-subtle)', margin: '8px 0 0' }}>{JSON.stringify(revision.data, null, 2)}</pre>
                  </details>
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </div>
  );
}
