import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();

vi.mock('@tauri-apps/api/core', () => ({ invoke }));

import { voiceApi } from './voiceApi';

describe('voiceApi native serialization', () => {
  beforeEach(() => {
    invoke.mockReset();
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
  });

  it('uses the approved character and phase command names with camelCase arguments', async () => {
    invoke
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce({ id: 'character-1', key: 'series/miyako', name: 'Miyako' })
      .mockResolvedValueOnce(undefined)
      .mockResolvedValueOnce([])
      .mockResolvedValueOnce({ id: 'phase-1', character_id: 'character-1', key: 'p1', name: 'Act 1', phase_index: 0 });

    await voiceApi.listCharacters();
    await voiceApi.listCharactersForProject('project-1');
    await voiceApi.createCharacter('series/miyako', 'Miyako');
    await voiceApi.linkCharacterToProject('project-1', 'character-1', null);
    await voiceApi.listPhases('character-1');
    await voiceApi.createPhase('character-1', 'p1', 'Act 1', null);

    expect(invoke.mock.calls).toEqual([
      ['list_characters', undefined],
      ['list_characters_for_project', { projectId: 'project-1' }],
      ['create_character', { key: 'series/miyako', name: 'Miyako' }],
      ['link_character_to_project', { projectId: 'project-1', characterId: 'character-1', defaultPhaseId: null }],
      ['list_character_phases', { characterId: 'character-1' }],
      ['create_character_phase', { characterId: 'character-1', key: 'p1', name: 'Act 1', phaseIndex: null }],
    ]);
  });
});
