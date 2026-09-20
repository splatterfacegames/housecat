import { beforeEach, describe, expect, it, vi } from 'vitest';
import { chatApi } from '../lib/chatApi';
import { useChatStore } from './chatStore';
import type { ChatMessage } from '../types/chat';

const assistantReply: ChatMessage = {
  id: 'a1',
  role: 'assistant',
  content: 'Hola',
  timestamp: '2026-01-01T00:00:00Z',
};

const resetState = () =>
  useChatStore.setState({
    sessions: [],
    currentSessionId: null,
    isLoading: false,
    isStreaming: false,
    error: null,
    model: 'test-model',
    endpoint: 'http://localhost:1234/v1',
    protocol: 'openai_compatible',
    apiKey: '',
    availableModels: [],
    isConnected: false,
  });

const persistedState = () => {
  const raw = localStorage.getItem('housecat-chat');
  if (!raw) return null;
  return (JSON.parse(raw) as { state: Record<string, unknown> }).state;
};

describe('chat store', () => {
  beforeEach(() => {
    resetState();
    localStorage.removeItem('housecat-chat');
    vi.restoreAllMocks();
  });

  it('creates sessions, selecting each new one', () => {
    const first = useChatStore.getState().createSession();
    const second = useChatStore.getState().createSession({ projectId: 'p1', segmentIds: ['s1'] });
    const { sessions, currentSessionId } = useChatStore.getState();
    expect(sessions.map(s => s.name)).toEqual(['Chat 1', 'Chat 2']);
    expect(currentSessionId).toBe(second);
    expect(sessions[0]?.id).toBe(first);
    expect(sessions[1]?.context).toEqual({ projectId: 'p1', segmentIds: ['s1'] });
    expect('context' in (sessions[0] ?? {})).toBe(false);
  });

  it('reassigns the current session only when the current one is deleted', () => {
    const first = useChatStore.getState().createSession();
    const second = useChatStore.getState().createSession();
    useChatStore.getState().setCurrentSession(first);
    useChatStore.getState().deleteSession(second);
    expect(useChatStore.getState().currentSessionId).toBe(first);

    useChatStore.getState().deleteSession(first);
    expect(useChatStore.getState().currentSessionId).toBeNull();
  });

  it('sends a message and appends the assistant reply', async () => {
    const send = vi.spyOn(chatApi, 'sendMessage').mockResolvedValue(assistantReply);
    const id = useChatStore.getState().createSession();
    await useChatStore.getState().sendMessage('Hello');

    const session = useChatStore.getState().currentSession();
    expect(session?.id).toBe(id);
    expect(session?.messages.map(m => m.role)).toEqual(['user', 'assistant']);
    expect(session?.messages[0]?.content).toBe('Hello');
    expect(session?.messages[1]).toBe(assistantReply);
    expect(send).toHaveBeenCalledWith(
      [expect.objectContaining({ role: 'user', content: 'Hello' })],
      'test-model',
      { endpoint: 'http://localhost:1234/v1', protocol: 'openai_compatible', apiKey: '' }
    );
    expect(useChatStore.getState().isLoading).toBe(false);
  });

  it('records an error when sending fails and keeps the user message', async () => {
    vi.spyOn(chatApi, 'sendMessage').mockRejectedValue(new Error('server down'));
    useChatStore.getState().createSession();
    await useChatStore.getState().sendMessage('Hello');
    const state = useChatStore.getState();
    expect(state.error).toBe('server down');
    expect(state.isLoading).toBe(false);
    expect(state.currentSession()?.messages.map(m => m.role)).toEqual(['user']);
  });

  it('streams chunks into the placeholder assistant message', async () => {
    let sent: ChatMessage[] = [];
    vi.spyOn(chatApi, 'streamMessage').mockImplementation(async (messages, _model, onChunk) => {
      sent = messages;
      onChunk('Hel');
      onChunk('lo');
      return;
    });
    useChatStore.getState().createSession();
    await useChatStore.getState().sendMessageStreaming('Hi');

    // The empty streaming placeholder must not be sent to the API.
    expect(sent.map(m => m.role)).toEqual(['user']);
    const messages = useChatStore.getState().currentSession()?.messages ?? [];
    expect(messages.map(m => m.role)).toEqual(['user', 'assistant']);
    expect(messages[1]?.content).toBe('Hello');
    expect(messages[1]?.isStreaming).toBe(false);
    expect(useChatStore.getState().isStreaming).toBe(false);
  });

  it('records an error when streaming fails', async () => {
    vi.spyOn(chatApi, 'streamMessage').mockRejectedValue(new Error('stream broke'));
    useChatStore.getState().createSession();
    await useChatStore.getState().sendMessageStreaming('Hi');
    expect(useChatStore.getState().isStreaming).toBe(false);
    expect(useChatStore.getState().error).toBe('stream broke');
  });

  it('manages segment context without duplicates', () => {
    useChatStore.getState().createSession();
    const store = useChatStore.getState();
    store.addSegmentToContext('s1');
    store.addSegmentToContext('s2');
    store.addSegmentToContext('s1');
    expect(useChatStore.getState().currentSession()?.context?.segmentIds).toEqual(['s1', 's2']);

    useChatStore.getState().removeSegmentFromContext('s1');
    expect(useChatStore.getState().currentSession()?.context?.segmentIds).toEqual(['s2']);

    useChatStore.getState().setContext(
      useChatStore.getState().currentSessionId!,
      { segmentIds: ['s2'], characterCardId: 'c9' }
    );
    useChatStore.getState().clearContext();
    expect(useChatStore.getState().currentSession()?.context).toBeUndefined();
  });

  it('setProtocol invalidates the previous connection and model list', () => {
    useChatStore.setState({ availableModels: [{ name: 'm1', model: 'm1' }], isConnected: true });
    useChatStore.getState().setProtocol('ollama');
    expect(useChatStore.getState().availableModels).toEqual([]);
    expect(useChatStore.getState().isConnected).toBe(false);
  });

  it('loadModels keeps a listed model and falls back to the first entry otherwise', async () => {
    const models = [{ name: 'a-model', model: 'a-model' }, { name: 'test-model', model: 'test-model' }];
    vi.spyOn(chatApi, 'listModels').mockResolvedValue(models);
    await useChatStore.getState().loadModels();
    expect(useChatStore.getState().model).toBe('test-model');
    expect(useChatStore.getState().isConnected).toBe(true);
    expect(useChatStore.getState().availableModels).toEqual(models);

    useChatStore.setState({ model: 'gone-model' });
    await useChatStore.getState().loadModels();
    expect(useChatStore.getState().model).toBe('a-model');
  });

  it('loadModels marks the connection down on failure', async () => {
    vi.spyOn(chatApi, 'listModels').mockRejectedValue(new Error('refused'));
    await useChatStore.getState().loadModels();
    expect(useChatStore.getState().isConnected).toBe(false);
    expect(useChatStore.getState().error).toBe('refused');
  });

  it('checkConnection reflects the API verdict', async () => {
    const check = vi.spyOn(chatApi, 'checkConnection').mockResolvedValue(true);
    await expect(useChatStore.getState().checkConnection()).resolves.toBe(true);
    expect(useChatStore.getState().isConnected).toBe(true);
    check.mockResolvedValue(false);
    await expect(useChatStore.getState().checkConnection()).resolves.toBe(false);
    expect(useChatStore.getState().isConnected).toBe(false);
  });

  it('persists only the whitelisted fields and caps stored sessions at ten', () => {
    for (let i = 0; i < 12; i++) useChatStore.getState().createSession();
    const persisted = persistedState();
    expect(persisted).not.toBeNull();
    expect(Object.keys(persisted!).sort()).toEqual(
      ['currentSessionId', 'endpoint', 'model', 'protocol', 'sessions'].sort()
    );
    expect((persisted!.sessions as unknown[]).length).toBe(10);
  });

  it('migrates v1 persisted state by inferring the protocol from the endpoint', () => {
    const migrate = useChatStore.persist.getOptions().migrate;
    expect(migrate?.({ endpoint: 'http://localhost:11434/v1' }, 1)).toMatchObject({
      protocol: 'ollama',
    });
    expect(migrate?.({ endpoint: 'http://localhost:1234/v1' }, 1)).toMatchObject({
      protocol: 'openai_compatible',
    });
    // Already-migrated or explicit protocols are left alone.
    expect(
      migrate?.({ endpoint: 'http://localhost:11434/v1', protocol: 'openai_compatible' }, 1)
    ).toMatchObject({ protocol: 'openai_compatible' });
    expect(migrate?.({ endpoint: 'http://localhost:11434/v1' }, 2)).not.toHaveProperty('protocol');
  });
});
