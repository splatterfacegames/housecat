import { beforeEach, describe, expect, it, vi } from 'vitest';
import { promptApi } from '../lib/promptApi';
import { usePromptStore } from './promptStore';
import type { TranslationPrompt } from '../types/prompt';

const makePrompt = (overrides: Partial<TranslationPrompt> = {}): TranslationPrompt => ({
  id: 'p1',
  name: 'Formal',
  version: 1,
  model_target: 'any',
  system_prompt: 'Translate formally',
  user_template: 'Render {source}',
  character_card_ids: [],
  parent_id: null,
  created_at: '2026-01-01T00:00:00Z',
  updated_at: '2026-01-01T00:00:00Z',
  ...overrides,
});

const resetState = () =>
  usePromptStore.setState({
    prompts: [],
    selectedPrompt: null,
    promptVersions: [],
    isLoading: false,
    isSaving: false,
    error: null,
    searchQuery: '',
    modelTargetFilter: 'all',
  });

describe('prompt store', () => {
  beforeEach(() => {
    resetState();
    vi.restoreAllMocks();
    vi.spyOn(console, 'error').mockImplementation(() => {});
  });

  it('loads prompts, or records an error', async () => {
    const prompts = [makePrompt(), makePrompt({ id: 'p2', name: 'Casual' })];
    vi.spyOn(promptApi, 'listPrompts').mockResolvedValue(prompts);
    await usePromptStore.getState().loadPrompts();
    expect(usePromptStore.getState().prompts).toEqual(prompts);
    expect(usePromptStore.getState().isLoading).toBe(false);

    vi.spyOn(promptApi, 'listPrompts').mockRejectedValue(new Error('load failed'));
    await usePromptStore.getState().loadPrompts();
    expect(usePromptStore.getState().error).toBe('load failed');
  });

  it('selecting a prompt loads its versions; deselecting clears them', async () => {
    const versions = [makePrompt(), makePrompt({ id: 'p0', version: 0 })];
    const getVersions = vi.spyOn(promptApi, 'getPromptVersions').mockResolvedValue(versions);

    const prompt = makePrompt();
    usePromptStore.getState().selectPrompt(prompt);
    await vi.waitFor(() => expect(usePromptStore.getState().promptVersions).toEqual(versions));
    expect(getVersions).toHaveBeenCalledWith('Formal');
    expect(usePromptStore.getState().selectedPrompt).toBe(prompt);

    usePromptStore.getState().selectPrompt(null);
    expect(usePromptStore.getState().selectedPrompt).toBeNull();
    expect(usePromptStore.getState().promptVersions).toEqual([]);
  });

  it('clears version history when version loading fails', async () => {
    usePromptStore.setState({ promptVersions: [makePrompt()] });
    vi.spyOn(promptApi, 'getPromptVersions').mockRejectedValue(new Error('gone'));
    await usePromptStore.getState().loadVersions('Formal');
    expect(usePromptStore.getState().promptVersions).toEqual([]);
  });

  it('filters prompts by query across name, system prompt, and template', () => {
    const formal = makePrompt({ id: 'p1', name: 'Formal', system_prompt: 'Be polite' });
    const casual = makePrompt({ id: 'p2', name: 'Casual', user_template: 'Use slang: {source}' });
    const gemma = makePrompt({ id: 'p3', name: 'Gemma', model_target: 'gemma4' });
    usePromptStore.setState({ prompts: [formal, casual, gemma] });

    const store = usePromptStore.getState();
    expect(store.getFilteredPrompts()).toHaveLength(3);

    store.setSearchQuery('casual');
    expect(usePromptStore.getState().getFilteredPrompts()).toEqual([casual]);

    store.setSearchQuery('SLANG');
    expect(usePromptStore.getState().getFilteredPrompts()).toEqual([casual]);

    store.setSearchQuery('polite');
    expect(usePromptStore.getState().getFilteredPrompts()).toEqual([formal]);

    store.setSearchQuery('');
    store.setModelTargetFilter('gemma4');
    expect(usePromptStore.getState().getFilteredPrompts()).toEqual([gemma]);

    store.setModelTargetFilter('all');
    store.setSearchQuery('no match anywhere');
    expect(usePromptStore.getState().getFilteredPrompts()).toEqual([]);
  });

  it('appends created prompts and rethrows on failure', async () => {
    const created = makePrompt({ id: 'p9', name: 'New' });
    const create = vi.spyOn(promptApi, 'createPrompt').mockResolvedValue(created);
    const result = await usePromptStore
      .getState()
      .createPrompt('New', 'gemma4', 'sys', 'tpl', ['c1']);
    expect(create).toHaveBeenCalledWith('New', 'gemma4', 'sys', 'tpl', ['c1']);
    expect(result).toBe(created);
    expect(usePromptStore.getState().prompts).toContain(created);
    expect(usePromptStore.getState().isSaving).toBe(false);

    vi.spyOn(promptApi, 'createPrompt').mockRejectedValue(new Error('nope'));
    await expect(
      usePromptStore.getState().createPrompt('X', 'any', 's', 't')
    ).rejects.toThrow('nope');
    expect(usePromptStore.getState().error).toBe('nope');
    expect(usePromptStore.getState().isSaving).toBe(false);
  });

  it('replaces the edited prompt in the list and refreshes versions when it is selected', async () => {
    const original = makePrompt({ id: 'p1', name: 'Formal' });
    const newVersion = makePrompt({ id: 'p2', name: 'Formal', version: 2 });
    usePromptStore.setState({
      prompts: [original, makePrompt({ id: 'p3', name: 'Other' })],
      selectedPrompt: original,
    });
    vi.spyOn(promptApi, 'updatePrompt').mockResolvedValue(newVersion);
    const getVersions = vi.spyOn(promptApi, 'getPromptVersions').mockResolvedValue([newVersion]);

    const result = await usePromptStore.getState().updatePrompt('p1', 'Formal', 'any', 'new sys', 'new tpl');
    expect(result).toBe(newVersion);
    expect(usePromptStore.getState().prompts.map(p => p.id)).toEqual(['p2', 'p3']);
    expect(usePromptStore.getState().selectedPrompt).toBe(newVersion);
    expect(getVersions).toHaveBeenCalledWith('Formal');
  });

  it('does not reload versions when updating a prompt that is not selected', async () => {
    const selected = makePrompt({ id: 'sel', name: 'Selected' });
    const edited = makePrompt({ id: 'p1', name: 'Other' });
    usePromptStore.setState({ prompts: [selected, edited], selectedPrompt: selected });
    vi.spyOn(promptApi, 'updatePrompt').mockResolvedValue({ ...edited, version: 2 });
    const getVersions = vi.spyOn(promptApi, 'getPromptVersions');

    await usePromptStore.getState().updatePrompt('p1', 'Other');
    expect(getVersions).not.toHaveBeenCalled();
    expect(usePromptStore.getState().selectedPrompt?.id).toBe('sel');
  });

  it('deletes prompts and clears the selection when the selected prompt is deleted', async () => {
    const target = makePrompt({ id: 'p1' });
    const keep = makePrompt({ id: 'p2', name: 'Keep' });
    usePromptStore.setState({
      prompts: [target, keep],
      selectedPrompt: target,
      promptVersions: [target],
    });
    vi.spyOn(promptApi, 'deletePrompt').mockResolvedValue();

    await usePromptStore.getState().deletePrompt('p1');
    const state = usePromptStore.getState();
    expect(state.prompts).toEqual([keep]);
    expect(state.selectedPrompt).toBeNull();
    expect(state.promptVersions).toEqual([]);

    vi.spyOn(promptApi, 'deletePrompt').mockRejectedValue(new Error('cannot'));
    await expect(usePromptStore.getState().deletePrompt('p2')).rejects.toThrow('cannot');
    expect(usePromptStore.getState().prompts).toEqual([keep]);
    expect(usePromptStore.getState().error).toBe('cannot');
  });

  it('appends duplicates', async () => {
    const dupe = makePrompt({ id: 'p5', name: 'Formal copy' });
    const duplicate = vi.spyOn(promptApi, 'duplicatePrompt').mockResolvedValue(dupe);
    const result = await usePromptStore.getState().duplicatePrompt('p1', 'Formal copy');
    expect(duplicate).toHaveBeenCalledWith('p1', 'Formal copy');
    expect(result).toBe(dupe);
    expect(usePromptStore.getState().prompts).toContain(dupe);
  });
});
