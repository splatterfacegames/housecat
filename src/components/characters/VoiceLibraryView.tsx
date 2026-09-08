import { FormEvent, useEffect, useRef, useState } from 'react';

import { useVoiceStore } from '../../stores/voiceStore';
import { useProjectStore } from '../../stores/projectStore';
import { Button, Input } from '../ui';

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
  const projectSessionToken = useProjectStore((state) => state.getProjectSessionToken());
  const {
    projectId: activeProjectId,
    projectGeneration,
    characters,
    phasesByCharacter,
    isLoading,
    isCreatingCharacter,
    error,
    failedCharacterLinksByProject,
    setProjectId,
    loadNarrativeLibrary,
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
  const renderedProjectId = useRef(projectId);
  if (renderedProjectId.current !== projectId) renderedProjectId.current = projectId;

  useEffect(() => {
    setIsCreatingPhase(false);
    // This surface needs only the six restored character/phase commands. The
    // full voice workspace also loads boundaries and speaker work, whose
    // native routes are deliberately outside this restoration slice.
    setProjectId(projectId, false);
    void loadNarrativeLibrary();
  }, [projectId, projectSessionToken, loadNarrativeLibrary, setProjectId]);

  useEffect(() => {
    if (!selectedCharacterId || characters.some((character) => character.id === selectedCharacterId)) {
      return;
    }
    setSelectedCharacterId(null);
  }, [characters, selectedCharacterId]);

  const selectedCharacter = characters.find((character) => character.id === selectedCharacterId) ?? null;
  const phases = selectedCharacter ? phasesByCharacter[selectedCharacter.id] ?? [] : [];
  const failedCharacterLinks = failedCharacterLinksByProject[projectId] ?? [];
  const isCurrentProject = activeProjectId === projectId;
  const canCreateCharacter = Boolean(
    isCurrentProject && !isCreatingCharacter && characterKey.trim() && characterName.trim()
  );
  const canCreatePhase = Boolean(
    isCurrentProject && !isCreatingPhase && selectedCharacter && phaseKey.trim() && phaseName.trim()
  );

  const actionIsStillCurrent = (actionProjectId: string, actionProjectGeneration: number) => {
    const state = useVoiceStore.getState();
    return state.observedProjectSessionToken === useProjectStore.getState().getProjectSessionToken()
      && renderedProjectId.current === actionProjectId
      && state.projectId === actionProjectId
      && state.projectGeneration === actionProjectGeneration;
  };

  const handleCreateCharacter = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!canCreateCharacter) return;
    const actionProjectId = projectId;
    const actionProjectGeneration = projectGeneration;
    try {
      const character = await createCharacter(characterKey, characterName);
      if (!actionIsStillCurrent(actionProjectId, actionProjectGeneration)) return;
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
    const actionProjectId = projectId;
    const actionProjectGeneration = projectGeneration;
    const actionCharacterId = selectedCharacter.id;
    setIsCreatingPhase(true);
    try {
      await createPhase(actionCharacterId, phaseKey, phaseName);
      if (!actionIsStillCurrent(actionProjectId, actionProjectGeneration)) return;
      setPhaseKey('');
      setPhaseName('');
    } catch {
      // The store retains the native error; do not publish a speculative phase.
    } finally {
      if (actionIsStillCurrent(actionProjectId, actionProjectGeneration)) {
        setIsCreatingPhase(false);
      }
    }
  };

  return (
    <section aria-label="Narrative voices" style={{ flex: 1, overflowY: 'auto', padding: '20px 24px' }}>
      <div style={{ maxWidth: '920px', display: 'grid', gap: '20px' }}>
        <div>
          <h3 style={{ margin: 0, fontSize: '18px', fontWeight: 600 }}>Narrative voices</h3>
          <p style={{ margin: '6px 0 0', color: 'var(--hc-text-subtle)', fontSize: '13px', lineHeight: 1.5 }}>
            Keep a character&apos;s voice consistent as the story moves through its phases.
          </p>
        </div>

        {error && (
          <div role="alert" style={{ padding: '10px 12px', border: '1px solid var(--hc-red-400)', color: 'var(--hc-red-700)' }}>
            <span>{error}</span>{' '}
            <Button type="button" onClick={clearError} variant="secondary" size="sm">Dismiss</Button>
          </div>
        )}

        {failedCharacterLinks.map((failedCharacterLink) => (
          <div key={failedCharacterLink.character.id} style={{ display: 'flex', flexWrap: 'wrap', gap: '8px', alignItems: 'center' }}>
            <span style={{ fontSize: '13px' }}>
              {failedCharacterLink.character.name} exists in the library but is not linked to this project.
            </span>
            <Button
              type="button"
              variant="primary"
              size="sm"
              disabled={isCreatingCharacter || !isCurrentProject}
              onClick={() => void retryFailedCharacterLink(failedCharacterLink.character.id).catch(() => undefined)}
            >
              Retry link
            </Button>
          </div>
        ))}

        <form onSubmit={handleCreateCharacter} style={{ display: 'flex', flexWrap: 'wrap', gap: '10px', alignItems: 'end' }}>
          <Input label="Character key" value={characterKey} onChange={(event) => setCharacterKey(event.target.value)} placeholder="series/miyako" disabled={!isCurrentProject || isCreatingCharacter} fullWidth containerClassName="min-w-0 flex-1 basis-44" />
          <Input label="Character name" value={characterName} onChange={(event) => setCharacterName(event.target.value)} placeholder="Miyako" disabled={!isCurrentProject || isCreatingCharacter} fullWidth containerClassName="min-w-0 flex-1 basis-44" />
          <Button type="submit" variant="primary" disabled={!canCreateCharacter} style={{ flex: '1 1 12rem' }}>
            {isCreatingCharacter ? 'Creating…' : 'New narrative character'}
          </Button>
        </form>

        <div style={{ display: 'flex', flexWrap: 'wrap', gap: '20px' }}>
          <div style={{ flex: '1 1 220px', minWidth: 0 }}>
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
                  <Button
                    key={character.id}
                    type="button"
                    variant={selectedCharacterId === character.id ? 'secondary' : 'outline'}
                    fullWidth
                    onClick={() => setSelectedCharacterId(character.id)}
                    aria-pressed={selectedCharacterId === character.id}
                    style={{ justifyContent: 'flex-start', textAlign: 'left', height: 'auto', padding: '9px 10px', whiteSpace: 'normal' }}
                  >
                    <span style={{ display: 'grid', gap: '2px', overflowWrap: 'anywhere' }}>
                      <span style={{ fontWeight: 600 }}>{character.name}</span>
                      <span style={{ color: 'var(--hc-text-subtle)', fontSize: '12px' }}>{character.key}</span>
                    </span>
                  </Button>
                ))}
              </div>
            )}
          </div>

          <div style={{ flex: '1 1 300px', minWidth: 0 }}>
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
                <form onSubmit={handleCreatePhase} style={{ display: 'flex', flexWrap: 'wrap', gap: '10px', alignItems: 'end' }}>
                  <Input label="Phase key" value={phaseKey} onChange={(event) => setPhaseKey(event.target.value)} placeholder="p1-shy" disabled={!selectedCharacter || isCreatingPhase || !isCurrentProject} fullWidth containerClassName="min-w-0 flex-1 basis-40" />
                  <Input label="Phase name" value={phaseName} onChange={(event) => setPhaseName(event.target.value)} placeholder="Act 1" disabled={!selectedCharacter || isCreatingPhase || !isCurrentProject} fullWidth containerClassName="min-w-0 flex-1 basis-40" />
                  <Button type="submit" variant="primary" disabled={!canCreatePhase} style={{ flex: '1 1 9rem' }}>
                    {isCreatingPhase ? 'Creating…' : 'New phase'}
                  </Button>
                </form>
              </>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
