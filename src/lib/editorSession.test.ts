import { afterEach, describe, expect, it, vi } from 'vitest';
import { createEditorSession, type EditorSessionMessage, type EditorSessionTransport } from './editorSession';

function bus() {
  const listeners = new Set<(message: EditorSessionMessage) => void>();
  const messages: EditorSessionMessage[] = [];
  let drop = false;
  const transport: EditorSessionTransport = {
    async listen(listener) { listeners.add(listener); return () => { listeners.delete(listener); }; },
    async send(message) { messages.push(message); if (!drop) for (const listener of listeners) listener(message); },
  };
  return { transport, messages, listeners, drop: () => { drop = true; } };
}
function peers() {
  const wire = bus();
  let owns = true;
  let selection = { fileId: 'file', segmentId: 'first', editingTarget: 'UNSAVED SECRET' };
  const execute = vi.fn(async () => {});
  const base = { projectId: 'project', sessionId: 'session', transport: wire.transport, ready: () => true, timeoutMs: 20 };
  const owner = createEditorSession({ ...base, identity: { windowId: 'main', generation: 1 }, ownsWorkspace: () => owns,
    getSelection: () => selection, executeIntent: execute });
  const remote = createEditorSession({ ...base, identity: { windowId: 'detached', generation: 1 }, ownsWorkspace: () => false,
    getSelection: () => ({ fileId: null, segmentId: null }), executeIntent: async () => { throw Error('remote executed'); } });
  return { wire, owner, remote, execute, loseOwnership: () => { owns = false; }, change: () => { selection = { ...selection, segmentId: 'second' }; } };
}
afterEach(() => vi.useRealTimers());
describe('editor session', () => {
  it('executes segment intents in project-wide mode while preserving its null file filter', async () => {
    const wire = bus(); const execute = vi.fn(async () => {});
    let segmentId: string | null = 'selected';
    const base = { projectId: 'project', sessionId: 'session', transport: wire.transport, ready: () => true, timeoutMs: 100,
      getSelection: () => ({ fileId: null, segmentId }) };
    const owner = createEditorSession({ ...base, identity: { windowId: 'main', generation: 1 }, ownsWorkspace: () => true, executeIntent: execute });
    const remote = createEditorSession({ ...base, identity: { windowId: 'tool', generation: 1 }, ownsWorkspace: () => false,
      executeIntent: async () => { throw Error('Remote must not execute'); } });
    await owner.start(); await remote.start(); await remote.requestSelection();
    expect(remote.getSelection()).toMatchObject({ fileId: null, segmentId: 'selected' });
    await remote.dispatchIntent({ type: 'insert-text', text: 'translation' });
    await remote.dispatchIntent({ type: 'copy-source' });
    await remote.dispatchIntent({ type: 'confirm' });
    await remote.dispatchIntent({ type: 'navigate', direction: 'next' });
    expect(execute).toHaveBeenCalledTimes(4);
    expect(execute).toHaveBeenLastCalledWith({ type: 'navigate', direction: 'next' }, expect.objectContaining({ fileId: null, segmentId: 'selected' }));
    segmentId = null; await owner.publishSelection();
    await expect(remote.dispatchIntent({ type: 'confirm' })).rejects.toThrow(/No editor segment/i);
    expect(execute).toHaveBeenCalledTimes(4);
    owner.dispose(); remote.dispose();
  });
  it('starts its listener before workspace readiness without requesting selection', async () => {
    vi.useFakeTimers(); const wire = bus(); let ready = false;
    const session = createEditorSession({ projectId: 'p', sessionId: 's', identity: { windowId: 'w', generation: 1 },
      transport: wire.transport, ownsWorkspace: () => true, ready: () => ready,
      getSelection: () => ({ fileId: 'f', segmentId: 's' }), executeIntent: async () => {} });
    let started = false; void session.start().then(() => { started = true; }, () => {});
    await vi.advanceTimersByTimeAsync(0);
    expect(started).toBe(true); expect(wire.messages).toHaveLength(0);
    ready = true; await expect(session.requestSelection()).resolves.toMatchObject({ segmentId: 's' }); session.dispose();
  });
  it('keeps accepting writes beyond outcome cache capacity and never reexecutes an expired duplicate', async () => {
    const p = peers(); await p.owner.start(); await p.remote.start(); await p.remote.requestSelection();
    for (let i = 0; i < 2050; i++) await p.remote.dispatchIntent({ type: 'confirm' });
    expect(p.execute).toHaveBeenCalledTimes(2050);
    const first = p.wire.messages.find(m => m.kind === 'intent')!;
    await p.wire.transport.send(first); await Promise.resolve(); await Promise.resolve();
    expect(p.execute).toHaveBeenCalledTimes(2050);
    expect(p.wire.messages.at(-1)).toMatchObject({ kind: 'result', error: expect.stringMatching(/expired/i) });
    p.owner.dispose(); p.remote.dispose();
  });
  it('acknowledges a successful write even if its selection announcement fails', async () => {
    const wire = bus(); let fail = false; const execute = vi.fn(async () => {});
    const session = createEditorSession({ projectId: 'p', sessionId: 's', identity: { windowId: 'w', generation: 1 },
      transport: { ...wire.transport, send: message => { if (fail && message.kind === 'selection') throw Error('broadcast failed'); return wire.transport.send(message); } },
      ownsWorkspace: () => true, ready: () => true,
      getSelection: () => ({ fileId: 'f', segmentId: 's' }), executeIntent: execute });
    await session.start(); fail = true;
    await expect(session.dispatchIntent({ type: 'confirm' })).resolves.toBeUndefined(); expect(execute).toHaveBeenCalledOnce(); session.dispose();
  });
  it('bootstraps listener first, sends only selection IDs, and executes insert at the owner', async () => {
    const p = peers(); await p.owner.start(); await p.remote.start(); await p.remote.requestSelection();
    expect(p.remote.getSelection()?.segmentId).toBe('first');
    expect(JSON.stringify(p.wire.messages)).not.toContain('UNSAVED');
    await p.remote.dispatchIntent({ type: 'insert-text', text: 'translation' });
    expect(p.execute).toHaveBeenCalledTimes(1);
    expect(p.execute.mock.calls[0]).toEqual([{ type: 'insert-text', text: 'translation' }, expect.objectContaining({ segmentId: 'first' })]);
    p.owner.dispose(); p.remote.dispose(); expect(p.wire.listeners.size).toBe(0);
  });
  it('rejects a stale selection even before its announcement and rejects lost ownership', async () => {
    const p = peers(); await p.owner.start(); await p.remote.start(); await p.remote.requestSelection(); p.change();
    await expect(p.remote.dispatchIntent({ type: 'confirm' })).rejects.toThrow(/stale/i);
    expect(p.execute).not.toHaveBeenCalled();
    await p.owner.publishSelection(); p.loseOwnership();
    await expect(p.remote.dispatchIntent({ type: 'confirm' })).rejects.toThrow(/owner/i);
    p.owner.dispose(); p.remote.dispose();
  });
  it('singleflights duplicate confirms and ignores wrong sessions', async () => {
    const p = peers(); await p.owner.start(); await p.remote.start(); await p.remote.requestSelection();
    let finish!: () => void; p.execute.mockImplementation(() => new Promise<void>(resolve => { finish = resolve; }));
    const result = p.remote.dispatchIntent({ type: 'confirm' });
    await Promise.resolve();
    const request = p.wire.messages.find(message => message.kind === 'intent')!;
    await p.wire.transport.send(request);
    await p.wire.transport.send({ ...request, sessionId: 'other' });
    expect(p.execute).toHaveBeenCalledTimes(1); finish(); await result;
    await p.wire.transport.send(request); expect(p.execute).toHaveBeenCalledTimes(1);
    p.owner.dispose(); p.remote.dispose();
  });
  it('surfaces timeouts without retrying writes and cleans pending requests on cancellation/disposal', async () => {
    vi.useFakeTimers(); const p = peers(); await p.owner.start(); await p.remote.start(); await p.remote.requestSelection(); p.wire.drop();
    const failed = expect(p.remote.dispatchIntent({ type: 'confirm' })).rejects.toThrow(/timed out/i);
    await vi.advanceTimersByTimeAsync(21); await failed;
    expect(p.wire.messages.filter(m => m.kind === 'intent')).toHaveLength(1);
    const controller = new AbortController();
    const cancelled = expect(p.remote.dispatchIntent({ type: 'confirm' }, { signal: controller.signal })).rejects.toThrow(/cancel/i);
    controller.abort(); await cancelled;
    const disposed = expect(p.remote.dispatchIntent({ type: 'confirm' })).rejects.toThrow(/disposed/i);
    p.remote.dispose(); await disposed; p.owner.dispose(); expect(vi.getTimerCount()).toBe(0);
  });
  it('unsubscribes a listener that resolves after disposal', async () => {
    let resolve!: (stop: () => void) => void; const stop = vi.fn();
    const session = createEditorSession({ projectId: 'p', sessionId: 's', identity: { windowId: 'w', generation: 1 },
      transport: { listen: () => new Promise(r => { resolve = r; }), send: vi.fn() }, ownsWorkspace: () => true,
      ready: () => true, getSelection: () => ({ fileId: null, segmentId: null }), executeIntent: async () => {} });
    const starting = session.start(); session.dispose(); resolve(stop); await starting; expect(stop).toHaveBeenCalledOnce();
  });
  it('answers fresh selection while busy but rejects writes until execution is enabled', async () => {
    const wire = bus(); let busy = true; let ready = true; const execute = vi.fn(async () => {});
    const base = { projectId: 'p', sessionId: 's', transport: wire.transport, ready: () => ready, timeoutMs: 20,
      getSelection: () => ({ fileId: 'f', segmentId: 's' }), executeIntent: execute };
    const owner = createEditorSession({ ...base, identity: { windowId: 'main', generation: 2 }, ownsWorkspace: () => true, canExecute: () => !busy });
    const remote = createEditorSession({ ...base, identity: { windowId: 'panel', generation: 2 }, ownsWorkspace: () => false });
    await owner.start(); await remote.start(); await remote.requestSelection();
    await expect(remote.requestSelection()).resolves.toMatchObject({ segmentId: 's' });
    await expect(remote.dispatchIntent({ type: 'confirm' })).rejects.toThrow(/busy/i); expect(execute).not.toHaveBeenCalled();
    busy = false; await remote.dispatchIntent({ type: 'copy-source' }); expect(execute).toHaveBeenCalledTimes(1);
    ready = false; await expect(remote.dispatchIntent({ type: 'confirm' })).rejects.toThrow(/owner/i);
    owner.dispose(); remote.dispose();
  });
  it('ignores wrong owner generations and delayed lower sequence announcements', async () => {
    const p = peers(); await p.owner.start(); await p.remote.start(); await p.remote.requestSelection();
    const old = p.wire.messages.find(message => message.kind === 'selection')!;
    p.change(); await p.owner.publishSelection(); await p.wire.transport.send(old);
    expect(p.remote.getSelection()?.segmentId).toBe('second');
    await p.remote.dispatchIntent({ type: 'confirm' });
    const request = p.wire.messages.find(message => message.kind === 'intent');
    if (!request || request.kind !== 'intent') throw Error('missing intent');
    await p.wire.transport.send({ ...request, requestId: 'new', expected: { ...request.expected, owner: { windowId: 'main', generation: 0 } } });
    await Promise.resolve(); expect(p.execute).toHaveBeenCalledTimes(1);
    p.owner.dispose(); p.remote.dispose();
  });
});
