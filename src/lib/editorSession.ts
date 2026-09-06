import { emit, listen } from '@tauri-apps/api/event';

export interface EditorSessionIdentity { windowId: string; generation: number }
export interface EditorSelectionIds { fileId: string | null; segmentId: string | null }
export interface EditorSelection extends EditorSelectionIds { sequence: number; owner: EditorSessionIdentity }
export type EditorIntent = { type: 'insert-text'; text: string } | { type: 'copy-source' } | { type: 'confirm' }
  | { type: 'select-file'; fileId: string } | { type: 'navigate'; direction: 'next' | 'previous' };
interface Envelope { appId: 'housecat'; projectId: string; sessionId: string; sender: EditorSessionIdentity }
export type EditorSessionMessage = Envelope & (
  | { kind: 'selection-request'; requestId: string }
  | { kind: 'selection'; selection: EditorSelection; requestId: string | null; recipient: EditorSessionIdentity | null }
  | { kind: 'intent'; requestId: string; incarnation: string; requestSequence: number; expected: EditorSelection; intent: EditorIntent }
  | { kind: 'result'; requestId: string; recipient: EditorSessionIdentity; error: string | null });
export interface EditorSessionTransport {
  listen(listener: (message: EditorSessionMessage) => void): Promise<() => void>;
  send(message: EditorSessionMessage): Promise<void> | void;
}
export interface EditorSessionOptions {
  projectId: string; sessionId: string; identity: EditorSessionIdentity; transport: EditorSessionTransport;
  ownsWorkspace(): boolean; ready(): boolean; canExecute?(): boolean;
  getSelection(): EditorSelectionIds;
  executeIntent(intent: EditorIntent, expected: EditorSelection): Promise<void>;
  timeoutMs?: number;
}
const EVENT = 'housecat-editor-session-v1';
export function createTauriEditorSessionTransport(): EditorSessionTransport {
  return { listen: callback => listen<EditorSessionMessage>(EVENT, event => callback(event.payload)), send: message => emit(EVENT, message) };
}
const sameOwner = (a: EditorSessionIdentity, b: EditorSessionIdentity) => a.windowId === b.windowId && a.generation === b.generation;
const sameIds = (a: EditorSelectionIds, b: EditorSelectionIds) => a.fileId === b.fileId && a.segmentId === b.segmentId;
const identityValid = (value: unknown): value is EditorSessionIdentity => {
  if (!value || typeof value !== 'object') return false;
  const v = value as EditorSessionIdentity;
  return typeof v.windowId === 'string' && Number.isSafeInteger(v.generation) && v.generation >= 0;
};
const idsValid = (v: EditorSelectionIds) => (v.fileId === null || typeof v.fileId === 'string') && (v.segmentId === null || typeof v.segmentId === 'string');
const selectionValid = (v: EditorSelection) => v && idsValid(v) && identityValid(v.owner) && Number.isSafeInteger(v.sequence) && v.sequence >= 0;
function cleanIntent(intent: EditorIntent): EditorIntent {
  switch (intent?.type) {
    case 'insert-text': if (typeof intent.text === 'string' && intent.text.length <= 1_000_000) return { type: intent.type, text: intent.text }; break;
    case 'select-file': if (typeof intent.fileId === 'string') return { type: intent.type, fileId: intent.fileId }; break;
    case 'navigate': if (intent.direction === 'next' || intent.direction === 'previous') return { type: intent.type, direction: intent.direction }; break;
    case 'copy-source': case 'confirm': return { type: intent.type };
  }
  throw new Error('Invalid editor intent');
}

/** Owner announcements are routing hints. Only the receiver's live host ownership authorizes writes. */
export function createEditorSession(options: EditorSessionOptions) {
  const { transport } = options;
  const identity = { windowId: options.identity.windowId, generation: options.identity.generation };
  const envelope: Envelope = { appId: 'housecat', projectId: options.projectId, sessionId: options.sessionId, sender: identity };
  let disposed = false;
  let unlisten: (() => void) | undefined;
  let starting: Promise<void> | undefined;
  let selection: EditorSelection | null = null;
  let local: EditorSelection | null = null;
  let sequence = 0;
  const incarnation = crypto.randomUUID();
  let requestSequence = 0;
  const listeners = new Set<(selection: EditorSelection | null) => void>();
  const pending = new Map<string, { owner: EditorSessionIdentity | null; resolve(value: EditorSelection | void): void; reject(error: Error): void }>();
  // Keep small recent outcomes plus a high-water mark for each sender incarnation.
  // Evicted/reordered requests are rejected, never executed a second time.
  const requests = new Map<string, Promise<string | null>>();
  const completed: string[] = [];
  const highWater = new Map<string, number>();
  let inFlight = 0;
  let execution = Promise.resolve();
  const activeOwner = () => !disposed && options.ready() && options.ownsWorkspace();
  const send = async (body: Omit<Extract<EditorSessionMessage, { kind: 'selection-request' }>, keyof Envelope>
    | Omit<Extract<EditorSessionMessage, { kind: 'selection' }>, keyof Envelope>
    | Omit<Extract<EditorSessionMessage, { kind: 'intent' }>, keyof Envelope>
    | Omit<Extract<EditorSessionMessage, { kind: 'result' }>, keyof Envelope>) => { await transport.send({ ...envelope, ...body }); };
  const notify = (next: EditorSelection) => { selection = next; for (const listener of listeners) listener(next); };
  function current(): EditorSelection {
    const ids = options.getSelection();
    if (!local || !sameIds(local, ids)) local = { fileId: ids.fileId, segmentId: ids.segmentId, sequence: ++sequence, owner: identity };
    return local;
  }
  async function publishSelection() {
    if (!activeOwner()) return;
    const value = current(); notify(value);
    await send({ kind: 'selection', selection: value, requestId: null, recipient: null });
  }
  function waitFor(requestId: string, owner: EditorSessionIdentity | null, signal?: AbortSignal) {
    return new Promise<EditorSelection | void>((resolve, reject) => {
      if (disposed || signal?.aborted) { reject(new Error(disposed ? 'Editor session disposed' : 'Editor request cancelled')); return; }
      if (pending.size >= 128) { reject(new Error('Too many pending editor requests')); return; }
      const cleanup = () => { clearTimeout(timer); pending.delete(requestId); signal?.removeEventListener('abort', abort); };
      const fail = (error: Error) => { cleanup(); reject(error); };
      const abort = () => fail(new Error('Editor request cancelled; execution may already have occurred'));
      const timer = setTimeout(() => fail(new Error('Editor request timed out; resync selection before trying again')), options.timeoutMs ?? 5000);
      pending.set(requestId, { owner, resolve: value => { cleanup(); resolve(value); }, reject: fail });
      signal?.addEventListener('abort', abort, { once: true });
    });
  }
  async function requestSelection(): Promise<EditorSelection> {
    if (disposed) throw new Error('Editor session disposed');
    if (activeOwner()) { await publishSelection(); return current(); }
    const requestId = crypto.randomUUID();
    const result = waitFor(requestId, null);
    void send({ kind: 'selection-request', requestId }).catch(error => pending.get(requestId)?.reject(new Error(String(error))));
    return await result as EditorSelection;
  }
  async function dispatchIntent(raw: EditorIntent, config: { signal?: AbortSignal } = {}): Promise<void> {
    if (disposed) throw new Error('Editor session disposed');
    const intent = cleanIntent(raw);
    if (config.signal?.aborted) throw new Error('Editor request cancelled');
    if (activeOwner()) notify(current());
    if (!selection) throw new Error('Editor selection unavailable; resync selection');
    const requestId = crypto.randomUUID();
    const expected = { fileId: selection.fileId, segmentId: selection.segmentId, sequence: selection.sequence, owner: { ...selection.owner } };
    const result = waitFor(requestId, expected.owner, config.signal);
    if (pending.has(requestId)) {
      const message: EditorSessionMessage = { ...envelope, kind: 'intent', requestId, incarnation, requestSequence: ++requestSequence, expected, intent };
      if (sameOwner(expected.owner, identity)) receive(message);
      else void send(message).catch(error => pending.get(requestId)?.reject(new Error(String(error))));
    }
    await result;
  }
  function receive(message: EditorSessionMessage) {
    if (disposed || !message || message.appId !== 'housecat' || message.projectId !== options.projectId
      || message.sessionId !== options.sessionId || !identityValid(message.sender)) return;
    if (message.kind === 'selection-request') {
      if (activeOwner() && typeof message.requestId === 'string') void send({ kind: 'selection', selection: current(), requestId: message.requestId, recipient: message.sender }).catch(() => {});
    } else if (message.kind === 'selection') {
      if (!selectionValid(message.selection) || !sameOwner(message.sender, message.selection.owner)
        || (message.recipient && (!identityValid(message.recipient) || !sameOwner(message.recipient, identity)))) return;
      if (activeOwner() && !sameOwner(message.sender, identity)) return;
      if (selection && sameOwner(selection.owner, message.selection.owner) && message.selection.sequence < selection.sequence) return;
      const value = message.selection;
      notify({ fileId: value.fileId, segmentId: value.segmentId, sequence: value.sequence, owner: { windowId: value.owner.windowId, generation: value.owner.generation } });
      if (message.requestId && pending.get(message.requestId)?.owner === null) pending.get(message.requestId)?.resolve(selection!);
    } else if (message.kind === 'result') {
      if (!identityValid(message.recipient) || !sameOwner(message.recipient, identity)) return;
      const request = pending.get(message.requestId);
      if (!request?.owner || !sameOwner(request.owner, message.sender)) return;
      if (message.error === null) request.resolve();
      else if (typeof message.error === 'string') request.reject(new Error(message.error));
    } else if (message.kind === 'intent') {
      if (typeof message.requestId !== 'string' || typeof message.incarnation !== 'string' || !message.incarnation
        || !Number.isSafeInteger(message.requestSequence) || message.requestSequence < 1
        || !selectionValid(message.expected) || !sameOwner(message.expected.owner, identity)) return;
      const senderKey = JSON.stringify([message.sender.windowId, message.sender.generation, message.incarnation]);
      const key = JSON.stringify([senderKey, message.requestId, message.requestSequence]);
      let result = requests.get(key);
      if (!result) {
        if (message.requestSequence <= (highWater.get(senderKey) ?? 0)) result = Promise.resolve('Expired editor request; resync selection');
        else {
          highWater.set(senderKey, message.requestSequence);
          if (inFlight >= 128) result = Promise.resolve('Editor owner is busy; too many pending requests');
          else {
            inFlight++;
            result = execution.then(async () => {
              if (!activeOwner()) throw new Error('Editor owner is unavailable or changed');
              if (options.canExecute && !options.canExecute()) throw new Error('Editor owner is busy');
              const value = current();
              if (message.expected.sequence !== value.sequence || !sameIds(message.expected, value)) throw new Error('Stale editor selection; resync selection');
              const intent = cleanIntent(message.intent);
              if (intent.type !== 'select-file' && (!value.fileId || !value.segmentId)) throw new Error('No editor segment selected');
              await options.executeIntent(intent, value);
              // A failed announcement must not turn a completed write into a failed write.
              await publishSelection().catch(() => {});
              return null;
            }).catch(error => error instanceof Error ? error.message : String(error));
            requests.set(key, result);
            execution = result.then(() => {
              inFlight--;
              if (disposed) return;
              completed.push(key);
              if (completed.length > 256) requests.delete(completed.shift()!);
            });
          }
        }
      }
      void result.then(error => {
        if (disposed) return;
        const response: EditorSessionMessage = { ...envelope, kind: 'result', requestId: message.requestId, recipient: message.sender, error };
        if (sameOwner(message.sender, identity)) receive(response);
        else return transport.send(response);
      }).catch(() => {});
    }
  }
  /** Installs the listener only. Once the host is ready, explicitly request/publish selection. */
  function start(): Promise<void> {
    if (disposed) return Promise.reject(new Error('Editor session disposed'));
    return starting ??= (async () => {
      const stop = await transport.listen(receive);
      if (disposed) { stop(); return; }
      unlisten = stop;
    })().catch(error => { starting = undefined; throw error; });
  }
  function dispose() {
    if (disposed) return;
    disposed = true; unlisten?.(); unlisten = undefined;
    for (const request of pending.values()) request.reject(new Error('Editor session disposed'));
    listeners.clear(); requests.clear(); completed.length = 0; highWater.clear(); selection = null; local = null;
  }
  return { start, dispose, publishSelection, requestSelection, dispatchIntent, getSelection: () => selection,
    subscribe(listener: (selection: EditorSelection | null) => void) { if (!disposed) listeners.add(listener); return () => { listeners.delete(listener); }; } };
}
