/**
 * Chat API for LLM interactions
 *
 * Provides functions for sending messages to LLMs and receiving
 * streaming responses. Uses Ollama as the backend.
 */

import type { ChatMessage } from '../types/chat';

// Default Ollama endpoint
const DEFAULT_OLLAMA_ENDPOINT = 'http://localhost:11434';

/**
 * Check if we're running inside Tauri's native window
 */
const isTauri = (): boolean => {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
};

/**
 * Simulate network delay for mock mode
 */
const delay = (ms: number = 100) => new Promise(resolve => setTimeout(resolve, ms));

/**
 * Format messages for Ollama API
 */
function formatMessagesForOllama(messages: ChatMessage[]): Array<{ role: string; content: string }> {
  return messages.map(msg => ({
    role: msg.role,
    content: msg.content,
  }));
}

/**
 * Send a message and receive a complete response
 */
export async function sendMessage(
  messages: ChatMessage[],
  model: string,
  endpoint: string = DEFAULT_OLLAMA_ENDPOINT
): Promise<ChatMessage> {
  if (!isTauri()) {
    // Mock response for browser mode
    await delay(500);
    const userMessage = messages[messages.length - 1];
    let mockResponse = 'This is a mock response. ';

    if (userMessage?.content.toLowerCase().includes('analyze')) {
      mockResponse = 'Based on my analysis of the segments, I notice the following patterns:\n\n1. The source text uses formal register\n2. There are several technical terms that should be handled consistently\n3. Consider using the glossary terms for accuracy';
    } else if (userMessage?.content.toLowerCase().includes('prompt')) {
      mockResponse = 'Here is a suggested prompt for translation:\n\n```\nTranslate the following text from {source} to {target}, maintaining:\n- Formal register\n- Technical accuracy\n- Natural flow in the target language\n```';
    } else if (userMessage?.content.toLowerCase().includes('explain')) {
      mockResponse = 'The translation choice makes sense because:\n\n1. It preserves the original meaning\n2. It uses appropriate target language idioms\n3. The register matches the source text';
    }

    return {
      id: crypto.randomUUID(),
      role: 'assistant',
      content: mockResponse,
      timestamp: new Date().toISOString(),
    };
  }

  // Real API call via Ollama
  const response = await fetch(`${endpoint}/api/chat`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
    },
    body: JSON.stringify({
      model,
      messages: formatMessagesForOllama(messages),
      stream: false,
    }),
  });

  if (!response.ok) {
    const error = await response.text();
    throw new Error(`Ollama API error: ${error}`);
  }

  const data = await response.json();

  return {
    id: crypto.randomUUID(),
    role: 'assistant',
    content: data.message?.content || '',
    timestamp: new Date().toISOString(),
  };
}

/**
 * Send a message and stream the response
 */
export async function streamMessage(
  messages: ChatMessage[],
  model: string,
  onChunk: (text: string) => void,
  endpoint: string = DEFAULT_OLLAMA_ENDPOINT
): Promise<void> {
  if (!isTauri()) {
    // Mock streaming for browser mode
    const userMessage = messages[messages.length - 1];
    let mockResponse = 'This is a mock streaming response. ';

    if (userMessage?.content.toLowerCase().includes('analyze')) {
      mockResponse = 'Based on my analysis of the segments, I notice the following patterns:\n\n1. The source text uses formal register\n2. There are several technical terms that should be handled consistently\n3. Consider using the glossary terms for accuracy\n\nWould you like me to provide more specific suggestions for any particular segment?';
    } else if (userMessage?.content.toLowerCase().includes('prompt')) {
      mockResponse = 'Here is a suggested prompt for translation:\n\n```\nTranslate the following text from {source} to {target}, maintaining:\n- Formal register\n- Technical accuracy\n- Natural flow in the target language\n\nContext: This is part of a software user interface.\n```\n\nYou can customize this prompt based on your specific needs.';
    } else if (userMessage?.content.toLowerCase().includes('explain')) {
      mockResponse = 'The translation choice makes sense because:\n\n1. It preserves the original meaning accurately\n2. It uses appropriate target language idioms\n3. The register matches the source text\n4. Technical terms are translated consistently\n\nIs there a specific aspect you would like me to elaborate on?';
    } else if (userMessage?.content.toLowerCase().includes('character')) {
      mockResponse = 'Character Voice Analysis:\n\nBased on the dialogue patterns, this character appears to:\n\n1. Use informal speech patterns\n2. Frequently use contractions\n3. Have a direct, confident tone\n4. Occasionally use humor\n\nFor translations, maintain these characteristics by:\n- Using informal pronouns where applicable\n- Keeping sentences short and punchy\n- Preserving humor and wit';
    } else if (userMessage?.content.toLowerCase().includes('terminology')) {
      mockResponse = 'Terminology Suggestions:\n\n| Source Term | Suggested Translation | Notes |\n|------------|----------------------|-------|\n| interface | - | Keep consistent throughout |\n| settings | - | Use formal variant |\n| dashboard | - | Consider localization |\n\nWould you like me to add any of these to your glossary?';
    }

    // Simulate streaming by sending chunks
    const words = mockResponse.split(' ');
    for (let i = 0; i < words.length; i++) {
      await delay(30);
      onChunk(words[i] + (i < words.length - 1 ? ' ' : ''));
    }
    return;
  }

  // Real streaming API call via Ollama
  const response = await fetch(`${endpoint}/api/chat`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
    },
    body: JSON.stringify({
      model,
      messages: formatMessagesForOllama(messages),
      stream: true,
    }),
  });

  if (!response.ok) {
    const error = await response.text();
    throw new Error(`Ollama API error: ${error}`);
  }

  if (!response.body) {
    throw new Error('No response body');
  }

  const reader = response.body.getReader();
  const decoder = new TextDecoder();

  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;

      const chunk = decoder.decode(value, { stream: true });
      const lines = chunk.split('\n').filter(line => line.trim());

      for (const line of lines) {
        try {
          const data = JSON.parse(line);
          if (data.message?.content) {
            onChunk(data.message.content);
          }
        } catch {
          // Skip invalid JSON lines
        }
      }
    }
  } finally {
    reader.releaseLock();
  }
}

/**
 * List available models from Ollama
 */
export async function listModels(
  endpoint: string = DEFAULT_OLLAMA_ENDPOINT
): Promise<Array<{ name: string; model: string }>> {
  if (!isTauri()) {
    // Mock models for browser mode
    await delay(200);
    return [
      { name: 'gemma4:e4b', model: 'gemma4:e4b' },
      { name: 'llama3.2:latest', model: 'llama3.2:latest' },
      { name: 'mistral:latest', model: 'mistral:latest' },
      { name: 'qwen2.5:latest', model: 'qwen2.5:latest' },
    ];
  }

  const response = await fetch(`${endpoint}/api/tags`);

  if (!response.ok) {
    throw new Error('Failed to list models');
  }

  const data = await response.json();
  return data.models || [];
}

/**
 * Check if Ollama is available
 */
export async function checkOllamaConnection(
  endpoint: string = DEFAULT_OLLAMA_ENDPOINT
): Promise<boolean> {
  if (!isTauri()) {
    return true; // Always available in mock mode
  }

  try {
    const response = await fetch(`${endpoint}/api/tags`, {
      method: 'GET',
      signal: AbortSignal.timeout(5000),
    });
    return response.ok;
  } catch {
    return false;
  }
}

export const chatApi = {
  sendMessage,
  streamMessage,
  listModels,
  checkOllamaConnection,
};

export default chatApi;
