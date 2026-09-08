import { FormEvent, useEffect, useState } from 'react';

import { useVoiceStore } from '../../stores/voiceStore';

interface VoiceLibraryViewProps {
  projectId: string;
}

/**
 * The narrative character/phase workspace.
 *
 * This deliberately sits beside the payload-card editor: a narrative character
 * has its own portable key and phase history and never borrows a card id.
 */
export function VoiceLibraryView({ projectId }: VoiceLibraryViewProps) {
  const {
    projectId: activeProjectId,
    characters,
    phasesByCharacter,
    isLoading,
    isCreatingCharacter,
    error,
    failedCharacterLink,
    setProjectId,
    reload,
    createCharacter,
    retryFailedCharacterLink,
    createPhase,
    clearError,
  } = useVoiceStore();
  const [selectedCharacterId, setSelectedCharacterId] = useState<string | null>(null);
  const [characterKey, setCharacterKey] = useState('');
  const [characterName, setCharacterName] = useState('');
  const [phaseKey, setPhaseKey] = useState('');
  const [phaseName, setPhaseName] = useState('');
  const [isCreatingPhase, setIsCreatingPhase] = useState(false);

  useEffect(() => {
    setProjectId(projectId);
    void reload();
  }, [projectId, reload, setProjectId]);

  useEffect(() => {
    if (!selectedCharacterId || characters.some((character) => character.id === selectedCharacterId)) {
      return;
    }
    setSelectedCharacterId(null);
  }, [characters, selectedCharacterId]);

  const selectedCharacter = characters.find((character) => character.id === selectedCharacterId) ?? null;
  const phases = selectedCharacter ? phasesByCharacter[selectedCharacter.id] ?? [] : [];
  const isCurrentProject = activeProjectId === projectId;
  const canCreateCharacter = isCurrentProject && !isCreatingCharacter && characterKey.trim() && characterName.trim();
  const canCreatePhase = isCurrentProject && !isCreatingPhase && selectedCharacter && phaseKey.trim() && phaseName.trim();

  const handleCreateCharacter = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!canCreateCharacter) return;
    try {
      const character = await createCharacter(characterKey, characterName);
      setCharacterKey('');
      setCharacterName('');
      setSelectedCharacterId(character.id);
    } catch {
      // The store retains the actionable native error and, when relevant, retry data.
    }
  };

  const handleCreatePhase = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!selectedCharacter || !canCreatePhase) return;
    setIsCreatingPhase(true);
    try {
      await createPhase(selectedCharacter.id, phaseKey, phaseName);
      setPhaseKey('');
      setPhaseName('');
    } catch {
      // The store retains the native error; do not publish a speculative phase.
    } finally {
      setIsCreatingPhase(false);
    }
  };

  return (
    <section aria-label="Narrative voices" style={{ flex: 1, overflowY: 'auto', padding: '20px 24px' }}>
      <div style={{ maxWidth: '920px', display: 'grid', gap: '20px' }}>
        <div>
          <h3 style={{ margin: 0, fontSize: '18px', fontWeight: 600 }}>Narrative voices</h3>
          <p style={{ margin: '6px 0 0', color: 'var(--hc-text-subtle)', fontSize: '13px', lineHeight: 1.5 }}>
            Narrative characters and phases are separate from the project&apos;s SillyTavern payload cards.
          </p>
        </div>

        {error && (
          <div role="alert" style={{ padding: '10px 12px', border: '1px solid var(--hc-red-400)', color: 'var(--hc-red-700)' }}>
            <span>{error}</span>{' '}
            <button type="button" onClick={clearError} className="btn btn-secondary">Dismiss</button>
          </div>
        )}

        {failedCharacterLink && failedCharacterLink.projectId === projectId && (
          <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
            <span style={{ fontSize: '13px' }}>
              {failedCharacterLink.character.name} exists in the library but is not linked to this project.
            </span>
            <button
              type="button"
              className="btn btn-primary"
              disabled={isCreatingCharacter || !isCurrentProject}
              onClick={() => void retryFailedCharacterLink().catch(() => undefined)}
            >
              Retry link
            </button>
          </div>
        )}

        <form onSubmit={handleCreateCharacter} style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) minmax(0, 1fr) auto', gap: '8px', alignItems: 'end' }}>
          <label>
            <span style={{ display: 'block', fontSize: '12px', marginBottom: '4px' }}>Character key</span>
            <input aria-label="Character key" value={characterKey} onChange={(event) => setCharacterKey(event.target.value)} placeholder="series/miyako" disabled={!isCurrentProject || isCreatingCharacter} />
          </label>
          <label>
            <span style={{ display: 'block', fontSize: '12px', marginBottom: '4px' }}>Character name</span>
            <input aria-label="Character name" value={characterName} onChange={(event) => setCharacterName(event.target.value)} placeholder="Miyako" disabled={!isCurrentProject || isCreatingCharacter} />
          </label>
          <button type="submit" className="btn btn-primary" disabled={!canCreateCharacter}>
            {isCreatingCharacter ? 'Creating…' : 'New narrative character'}
          </button>
        </form>

        <div style={{ display: 'grid', gridTemplateColumns: 'minmax(220px, 0.75fr) minmax(0, 1.25fr)', gap: '20px' }}>
          <div>
            <h4 style={{ margin: '0 0 8px', fontSize: '14px' }}>Linked narrative characters</h4>
            {isLoading ? (
              <p style={{ color: 'var(--hc-text-subtle)' }}>Loading narrative voices…</p>
            ) : characters.length === 0 ? (
              <p style={{ color: 'var(--hc-text-subtle)', lineHeight: 1.5 }}>
                No narrative characters are linked to this project yet.
              </p>
            ) : (
              <div style={{ display: 'grid', gap: '4px' }}>
                {characters.map((character) => (
                  <button
                    key={character.id}
                    type="button"
                    onClick={() => setSelectedCharacterId(character.id)}
                    aria-pressed={selectedCharacterId === character.id}
                    style={{ textAlign: 'left', padding: '9px 10px', cursor: 'pointer', border: '1px solid var(--hc-border)', background: selectedCharacterId === character.id ? 'var(--hc-bg-hover)' : 'transparent' }}
                  >
                    <span style={{ display: 'block', fontWeight: 600 }}>{character.name}</span>
                    <span style={{ color: 'var(--hc-text-subtle)', fontSize: '12px' }}>{character.key}</span>
                  </button>
                ))}
              </div>
            )}
          </div>

          <div>
            <h4 style={{ margin: '0 0 8px', fontSize: '14px' }}>Narrative phases</h4>
            {!selectedCharacter ? (
              <p style={{ color: 'var(--hc-text-subtle)' }}>Select a narrative character to add a phase.</p>
            ) : (
              <>
                {phases.length === 0 ? (
                  <p style={{ color: 'var(--hc-text-subtle)' }}>No phases yet.</p>
                ) : (
                  <ul aria-label="Narrative phases" style={{ paddingLeft: '20px' }}>
                    {phases.map((phase) => <li key={phase.id}>{phase.name} <span style={{ color: 'var(--hc-text-subtle)' }}>({phase.key}, phase {phase.phase_index + 1})</span></li>)}
                  </ul>
                )}
                <form onSubmit={handleCreatePhase} style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1fr) minmax(0, 1fr) auto', gap: '8px', alignItems: 'end' }}>
                  <label>
                    <span style={{ display: 'block', fontSize: '12px', marginBottom: '4px' }}>Phase key</span>
                    <input aria-label="Phase key" value={phaseKey} onChange={(event) => setPhaseKey(event.target.value)} placeholder="p1-shy" disabled={!selectedCharacter || isCreatingPhase || !isCurrentProject} />
                  </label>
                  <label>
                    <span style={{ display: 'block', fontSize: '12px', marginBottom: '4px' }}>Phase name</span>
                    <input aria-label="Phase name" value={phaseName} onChange={(event) => setPhaseName(event.target.value)} placeholder="Act 1" disabled={!selectedCharacter || isCreatingPhase || !isCurrentProject} />
                  </label>
                  <button type="submit" className="btn btn-primary" disabled={!canCreatePhase}>
                    {isCreatingPhase ? 'Creating…' : 'New phase'}
                  </button>
                </form>
              </>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
