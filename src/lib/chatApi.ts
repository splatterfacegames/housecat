/** Provider-agnostic chat API for local and hosted LLM servers. */

import type { ChatMessage } from '../types/chat';

export type ChatProtocol = 'openai_compatible' | 'ollama';

export interface ChatConnection {
  protocol: ChatProtocol;
  endpoint: string;
  apiKey?: string;
}

const DEFAULT_OPENAI_ENDPOINT = 'http://localhost:1234/v1';

const isTauri = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

const delay = (ms = 100) => new Promise(resolve => setTimeout(resolve, ms));

const messagesForApi = (messages: ChatMessage[]) => messages.map(({ role, content }) => ({
  role,
  content,
}));

const apiRoot = (endpoint: string) => endpoint.trim().replace(/\/+$/, '');

const authHeaders = (apiKey?: string): Record<string, string> => ({
  'Content-Type': 'application/json',
  ...(apiKey ? { Authorization: `Bearer ${apiKey}` } : {}),
});

const modelListHeaders = (apiKey?: string): Record<string, string> =>
  apiKey ? { Authorization: `Bearer ${apiKey}` } : {};

function connectionOrDefault(connection?: Partial<ChatConnection>): ChatConnection {
  return {
    protocol: connection?.protocol ?? 'openai_compatible',
    endpoint: connection?.endpoint?.trim() || DEFAULT_OPENAI_ENDPOINT,
    ...(connection?.apiKey ? { apiKey: connection.apiKey } : {}),
  };
}

export async function sendMessage(
  messages: ChatMessage[],
  model: string,
  connection?: Partial<ChatConnection>
): Promise<ChatMessage> {
  if (!isTauri()) {
    await delay(300);
    return {
      id: crypto.randomUUID(),
      role: 'assistant',
      content: 'This is a browser preview response. Run the Tauri app to connect to your configured LLM endpoint.',
      timestamp: new Date().toISOString(),
    };
  }

  const config = connectionOrDefault(connection);
  const isOpenAi = config.protocol === 'openai_compatible';
  const response = await fetch(
    isOpenAi ? `${apiRoot(config.endpoint)}/chat/completions` : `${apiRoot(config.endpoint)}/api/chat`,
    {
      method: 'POST',
      headers: authHeaders(config.apiKey),
      body: JSON.stringify({
        model,
        messages: messagesForApi(messages),
        stream: false,
      }),
    }
  );

  if (!response.ok) {
    const detail = await response.text();
    throw new Error(`LLM endpoint returned ${response.status}: ${detail}`);
  }

  const data = await response.json();
  const content = isOpenAi ? data.choices?.[0]?.message?.content : data.message?.content;
  return {
    id: crypto.randomUUID(),
    role: 'assistant',
    content: content || '',
    timestamp: new Date().toISOString(),
  };
}

export async function streamMessage(
  messages: ChatMessage[],
  model: string,
  onChunk: (text: string) => void,
  connection?: Partial<ChatConnection>
): Promise<void> {
  if (!isTauri()) {
    const preview = 'Browser preview mode. Run the Tauri app to stream from your configured LLM endpoint.';
    for (const word of preview.split(' ')) {
      await delay(25);
      onChunk(`${word} `);
    }
    return;
  }

  const config = connectionOrDefault(connection);
  const isOpenAi = config.protocol === 'openai_compatible';
  const response = await fetch(
    isOpenAi ? `${apiRoot(config.endpoint)}/chat/completions` : `${apiRoot(config.endpoint)}/api/chat`,
    {
      method: 'POST',
      headers: authHeaders(config.apiKey),
      body: JSON.stringify({
        model,
        messages: messagesForApi(messages),
        stream: true,
      }),
    }
  );

  if (!response.ok) {
    const detail = await response.text();
    throw new Error(`LLM endpoint returned ${response.status}: ${detail}`);
  }
  if (!response.body) throw new Error('LLM endpoint returned no response body');

  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const lines = buffer.split('\n');
      buffer = lines.pop() || '';

      for (const rawLine of lines) {
        const line = rawLine.trim();
        if (!line) continue;
        const payload = isOpenAi ? line.replace(/^data:\s*/, '') : line;
        if (payload === '[DONE]') continue;
        try {
          const data = JSON.parse(payload);
          const text = isOpenAi
            ? data.choices?.[0]?.delta?.content
            : data.message?.content;
          if (text) onChunk(text);
        } catch {
          // Servers may include keep-alive or non-JSON event lines.
        }
      }
    }
  } finally {
    reader.releaseLock();
  }
}

export async function listModels(
  connection?: Partial<ChatConnection>
): Promise<Array<{ name: string; model: string }>> {
  if (!isTauri()) {
    await delay(100);
    return [{ name: 'preview-model', model: 'preview-model' }];
  }

  const config = connectionOrDefault(connection);
  const response = await fetch(
    config.protocol === 'openai_compatible'
      ? `${apiRoot(config.endpoint)}/models`
      : `${apiRoot(config.endpoint)}/api/tags`,
    { headers: modelListHeaders(config.apiKey), signal: AbortSignal.timeout(5000) }
  );
  if (!response.ok) throw new Error(`Could not list models (${response.status})`);

  const data = await response.json();
  if (config.protocol === 'openai_compatible') {
    return (data.data || []).map((item: { id: string }) => ({ name: item.id, model: item.id }));
  }
  return (data.models || []).map((item: { name: string; model?: string }) => ({
    name: item.name,
    model: item.model || item.name,
  }));
}

export async function checkConnection(connection?: Partial<ChatConnection>): Promise<boolean> {
  try {
    await listModels(connection);
    return true;
  } catch {
    return false;
  }
}

export const chatApi = { sendMessage, streamMessage, listModels, checkConnection };
export default chatApi;
