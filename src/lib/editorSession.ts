import { createOwnerSession, type OwnerSessionMessage, type OwnerSessionTransport, type OwnerSessionOptions } from '@jethac/tools-frontend-stack/host';
import { emit, listen } from '@tauri-apps/api/event';

export interface EditorSessionIdentity { windowId: string; generation: number }
export interface EditorSelectionIds { fileId: string | null; segmentId: string | null }
export interface EditorSelection extends EditorSelectionIds { sequence: number; owner: EditorSessionIdentity }
export type EditorIntent = { type: 'insert-text'; text: string } | { type: 'copy-source' } | { type: 'confirm' }
  | { type: 'select-file'; fileId: string } | { type: 'navigate'; direction: 'next' | 'previous' };
export type EditorSessionMessage = OwnerSessionMessage<EditorSelectionIds, EditorIntent>;
export type EditorSessionTransport = OwnerSessionTransport<EditorSelectionIds, EditorIntent>;
export type EditorSessionOptions = Omit<OwnerSessionOptions<EditorSelectionIds, EditorIntent>,
  'appId' | 'cleanSelection' | 'sameSelection' | 'cleanIntent' | 'validateIntent'>;
const EVENT = 'housecat-editor-session-v1';
export function createTauriEditorSessionTransport(): EditorSessionTransport {
  return { listen: callback => listen<EditorSessionMessage>(EVENT, event => callback(event.payload)), send: message => emit(EVENT, message) };
}
function cleanIntent(intent: EditorIntent): EditorIntent {
  switch (intent?.type) {
    case 'insert-text': if (typeof intent.text === 'string' && intent.text.length <= 1_000_000) return { type: intent.type, text: intent.text }; break;
    case 'select-file': if (typeof intent.fileId === 'string') return { type: intent.type, fileId: intent.fileId }; break;
    case 'navigate': if (intent.direction === 'next' || intent.direction === 'previous') return { type: intent.type, direction: intent.direction }; break;
    case 'copy-source': case 'confirm': return { type: intent.type };
  }
  throw new Error('Invalid editor intent');
}

export function createEditorSession(options: EditorSessionOptions) {
  return createOwnerSession<EditorSelectionIds, EditorIntent>({ ...options, appId: 'housecat',
    cleanSelection(raw) {
      if (!raw || typeof raw !== 'object') throw new Error('Invalid editor selection');
      const value = raw as EditorSelectionIds;
      if ((value.fileId !== null && typeof value.fileId !== 'string') ||
        (value.segmentId !== null && typeof value.segmentId !== 'string')) throw new Error('Invalid editor selection');
      return { fileId: value.fileId, segmentId: value.segmentId };
    },
    sameSelection: (a, b) => a.fileId === b.fileId && a.segmentId === b.segmentId,
    cleanIntent: value => cleanIntent(value as EditorIntent),
    validateIntent(intent, value) {
      if (intent.type !== 'select-file' && !value.segmentId) throw new Error('No editor segment selected');
    },
  });
}
