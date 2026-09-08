import { afterEach, describe, expect, it, vi } from 'vitest';
import type { WindowHostSession } from '@jethac/tools-frontend-stack/host';
import type { EditorSessionMessage, EditorSessionTransport } from './editorSession';
import { createNativeWorkspace, createStoreNativeWorkspaceDomain,
  type NativeWorkspaceDomain, type NativeWorkspaceSnapshot } from './nativeWorkspace';
import { useEditorStore } from '../stores/editorStore';
import { useProjectStore } from '../stores/projectStore';
import { segmentApi } from './api';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
}
function fixture(secondary = false, owns = true) {
  const callbacks = new Set<(ids: readonly string[]) => void>();
  let ids: readonly string[] = owns ? ['housecat.workspace'] : [];
  const host: WindowHostSession = {
    identity: { appId: 'housecat', projectId: 'p1', sessionId: 's1', windowId: secondary ? 'child' : 'main', generation: 1, secondary, panelIds: ['housecat.workspace'] },
    get ownedPanelIds() { return ids; }, persistenceScope: { workspaceId: 'housecat:p1', windowId: 'main' },
    subscribeOwnedPanels: callback => { callbacks.add(callback); callback(ids); return () => { callbacks.delete(callback); }; },
    subscribeReturnedPanels: () => () => {}, detachPanel: vi.fn(async () => {}), returnToMain: vi.fn(async () => {}),
    acceptPanels: vi.fn(async () => {}), endSession: vi.fn(async () => {}), dispose: vi.fn(),
  };
  const subscribers = new Set<() => void>();
  let snapshot: NativeWorkspaceSnapshot = {
    projectId: secondary ? null : 'p1', transitioning: false,
    selection: { fileId: 'f1', segmentId: 'a' },
  };
  const domain: NativeWorkspaceDomain = {
    snapshot: () => snapshot, subscribe: listener => { subscribers.add(listener); return () => { subscribers.delete(listener); }; },
    connectProject: vi.fn(async id => { snapshot = { ...snapshot, projectId: id }; }),
    hydrateSelection: vi.fn(async () => {}), refreshCommitted: vi.fn(async () => {}), executeIntent: vi.fn(async () => {}),
    recoverBatchOperations: vi.fn(async () => {}),
    flushDraft: vi.fn(async () => true), flushForClose: vi.fn(async () => true), isDirty: () => false,
    registerBeforeTransition: vi.fn(() => () => {}), registerAuthority: vi.fn(() => () => {}),
    registerNativeBindingProvider: vi.fn(() => () => {}),
  };
  let receive: ((message: EditorSessionMessage) => void) | null = null;
  const transport: EditorSessionTransport = { listen: vi.fn(async callback => { receive = callback; return () => { receive = null; }; }), send: vi.fn() };
  const destroyWindow = vi.fn(async () => {});
  const runtime = createNativeWorkspace({ panelIds: ['housecat.workspace'], secondary, search: '', createHost: async () => host,
    domain, transport, destroyWindow, refreshIntervalMs: 100000 });
  return { runtime, domain, host, transport, destroyWindow,
    own(next: boolean) { ids = next ? ['housecat.workspace'] : []; callbacks.forEach(callback => callback(ids)); },
    change(next: Partial<typeof snapshot>) { snapshot = { ...snapshot, ...next }; subscribers.forEach(callback => callback()); },
    receive(message: EditorSessionMessage) { receive?.(message); },
  };
}
describe('native workspace runtime', () => {
  it('accepts the native owner before recovery and grants write authority only after convergence', async () => {
    const f = fixture();
    const recovered = deferred<void>();
    vi.mocked(f.domain.recoverBatchOperations).mockImplementation(() => recovered.promise);
    await f.runtime.start();
    const authority = vi.mocked(f.domain.registerAuthority).mock.calls[0]![0];
    const provider = vi.mocked(f.domain.registerNativeBindingProvider).mock.calls[0]![0];

    const accepted = f.runtime.acknowledgeReady();
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce());
    expect(f.host.acceptPanels).toHaveBeenCalledOnce();
    expect(vi.mocked(f.host.acceptPanels).mock.invocationCallOrder[0]).toBeLessThan(
      vi.mocked(f.domain.recoverBatchOperations).mock.invocationCallOrder[0]!,
    );
    expect(f.runtime.getState()).toMatchObject({
      acceptedWorkspace: true, writableWorkspace: false, ready: false,
    });
    expect(authority.canEdit()).toBe(false);
    expect(authority.canSave()).toBe(false);
    expect(provider()).toBeNull();

    const [projectId, binding, current] = vi.mocked(f.domain.recoverBatchOperations).mock.calls[0]!;
    expect(projectId).toBe('p1');
    expect(binding).toEqual({
      app_id: 'housecat', project_id: 'p1', session_id: 's1', window_id: 'main', generation: 1,
    });
    expect(Object.isFrozen(binding)).toBe(true);
    expect(current()).toBe(true);

    recovered.resolve();
    await accepted;
    expect(f.runtime.getState()).toMatchObject({
      acceptedWorkspace: true, writableWorkspace: true, ready: true,
    });
    expect(authority.canEdit()).toBe(true);
    expect(authority.canSave()).toBe(true);
    expect(provider()).toEqual(binding);
    f.runtime.dispose();
  });

  it('rehydrates and recovers when ownership returns on the unchanged host', async () => {
    const f = fixture();
    await f.runtime.start();
    await f.runtime.acknowledgeReady();
    expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce();

    f.own(false);
    expect(f.runtime.getState()).toMatchObject({ ownsWorkspace: false, writableWorkspace: false });
    f.own(true);
    expect(f.runtime.getState()).toMatchObject({ ownsWorkspace: true, ready: false, writableWorkspace: false });
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(f.runtime.getState()).toMatchObject({ ready: true, writableWorkspace: true }));
    expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(2);
    f.runtime.dispose();
  });

  it('does not unlock or publish a late recovery result after ownership loss', async () => {
    const f = fixture();
    const recovered = deferred<void>();
    vi.mocked(f.domain.recoverBatchOperations).mockImplementation(() => recovered.promise);
    await f.runtime.start();
    const accepted = f.runtime.acknowledgeReady();
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce());
    const current = vi.mocked(f.domain.recoverBatchOperations).mock.calls[0]![2];

    f.own(false);
    expect(current()).toBe(false);
    recovered.resolve();
    await accepted;
    expect(f.runtime.getState()).toMatchObject({ ownsWorkspace: false, writableWorkspace: false });
    f.runtime.dispose();
  });

  it('restarts recovery for a changed frozen selection without accepting the stale completion', async () => {
    const f = fixture();
    const staleRecovery = deferred<void>();
    const currentRecovery = deferred<void>();
    vi.mocked(f.domain.hydrateSelection).mockImplementationOnce(async () => {}).mockImplementationOnce(async () => {
      // The real hydrator clears the old selection before publishing the
      // selected committed row. Neither notification may recursively hydrate.
      f.change({ selection: { fileId: null, segmentId: null } });
      f.change({ selection: { fileId: 'f1', segmentId: 'b' } });
    });
    vi.mocked(f.domain.recoverBatchOperations)
      .mockImplementationOnce(() => staleRecovery.promise)
      .mockImplementationOnce(() => currentRecovery.promise);
    await f.runtime.start();
    const accepted = f.runtime.acknowledgeReady();
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce());
    const current = vi.mocked(f.domain.recoverBatchOperations).mock.calls[0]![2];

    f.change({ selection: { fileId: 'f1', segmentId: 'b' } });
    expect(current()).toBe(false);
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(2));
    staleRecovery.resolve();
    await accepted;
    expect(f.runtime.getState()).toMatchObject({ ready: false, writableWorkspace: false });
    currentRecovery.resolve();
    await vi.waitFor(() => expect(f.runtime.getState()).toMatchObject({ ready: true, writableWorkspace: true }));
    expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(2);
    f.runtime.dispose();
  });

  it('carries an external selection that replaces an in-flight hydration into recovery', async () => {
    const f = fixture();
    const staleRecovery = deferred<void>();
    const replacedHydration = deferred<void>();
    const currentRecovery = deferred<void>();
    vi.mocked(f.domain.hydrateSelection)
      .mockImplementationOnce(async () => {})
      .mockImplementationOnce(() => replacedHydration.promise)
      .mockImplementationOnce(async () => {});
    vi.mocked(f.domain.recoverBatchOperations)
      .mockImplementationOnce(() => staleRecovery.promise)
      .mockImplementationOnce(() => currentRecovery.promise);
    await f.runtime.start();
    const accepted = f.runtime.acknowledgeReady();
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce());

    f.change({ selection: { fileId: 'f1', segmentId: 'b' } });
    await vi.waitFor(() => expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(2));
    f.change({ selection: { fileId: 'f1', segmentId: 'c' } });
    replacedHydration.reject(new Error('editor context changed'));

    await vi.waitFor(() => expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(3));
    expect(f.domain.hydrateSelection).toHaveBeenLastCalledWith(
      'p1', { fileId: 'f1', segmentId: 'c' }, expect.any(Function),
    );
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(2));
    staleRecovery.resolve();
    await accepted;
    expect(f.runtime.getState()).toMatchObject({ ready: false, error: null });
    currentRecovery.resolve();
    await vi.waitFor(() => expect(f.runtime.getState()).toMatchObject({ ready: true, writableWorkspace: true }));
    f.runtime.dispose();
  });

  it.each(['resolve', 'reject'] as const)(
    'ignores a late hydration %s after a replacement ownership epoch is writable',
    async outcome => {
      const f = fixture();
      await f.runtime.start();
      await f.runtime.acknowledgeReady();
      const staleRecovery = deferred<void>();
      vi.mocked(f.domain.recoverBatchOperations).mockImplementationOnce(() => staleRecovery.promise);
      const obsoleteRecovery = f.runtime.retryRecovery();
      await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(2));
      const staleHydration = deferred<void>();
      vi.mocked(f.domain.hydrateSelection).mockImplementationOnce(() => staleHydration.promise);

      f.change({ selection: { fileId: 'f1', segmentId: 'b' } });
      await vi.waitFor(() => expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(2));
      f.own(false);
      (f.host.identity as { sessionId: string; generation: number }).sessionId = 's2';
      (f.host.identity as { sessionId: string; generation: number }).generation = 2;
      f.own(true);
      await vi.waitFor(() => expect(f.runtime.getState()).toMatchObject({ ready: true, writableWorkspace: true }));
      expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(3);

      if (outcome === 'resolve') staleHydration.resolve();
      else staleHydration.reject(new Error('late hydration failed'));
      staleRecovery.resolve();
      await obsoleteRecovery;
      await Promise.resolve();
      await Promise.resolve();
      expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(3);
      expect(f.runtime.getState()).toMatchObject({ ready: true, writableWorkspace: true, error: null });
      f.runtime.dispose();
    },
  );

  it('keeps a late stale recovery rejection off the native connection error surface', async () => {
    const f = fixture();
    const recovered = deferred<void>();
    vi.mocked(f.domain.recoverBatchOperations).mockImplementation(() => recovered.promise);
    await f.runtime.start();
    const accepted = f.runtime.acknowledgeReady();
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce());

    f.own(false);
    recovered.reject(new Error('stored operation is malformed'));
    await accepted;
    expect(f.runtime.getState()).toMatchObject({ error: null, writableWorkspace: false });
    f.runtime.dispose();
  });

  it('coalesces recovery retries in the same ownership epoch', async () => {
    const f = fixture();
    vi.mocked(f.domain.recoverBatchOperations).mockRejectedValueOnce(new Error('temporarily unavailable'));
    await f.runtime.start();
    await f.runtime.acknowledgeReady();
    expect(f.runtime.getState()).toMatchObject({ acceptedWorkspace: true, writableWorkspace: false });

    const retried = deferred<void>();
    vi.mocked(f.domain.recoverBatchOperations).mockImplementation(() => retried.promise);
    const first = f.runtime.retryRecovery();
    const second = f.runtime.retryRecovery();
    expect(first).toBe(second);
    expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(2);
    retried.resolve();
    await Promise.all([first, second]);
    expect(f.runtime.getState()).toMatchObject({ ready: true, writableWorkspace: true });
    f.runtime.dispose();
  });

  it('refuses handoff while recovery is blocked', async () => {
    const f = fixture();
    vi.mocked(f.domain.recoverBatchOperations).mockRejectedValue(new Error('unsupported durable operation'));
    await f.runtime.start();
    await f.runtime.acknowledgeReady();
    vi.mocked(f.domain.flushDraft).mockResolvedValue(false);

    await expect(f.runtime.detachPanel('housecat.workspace')).rejects.toThrow('draft');
    expect(f.host.detachPanel).not.toHaveBeenCalled();
    expect(f.runtime.getState()).toMatchObject({ acceptedWorkspace: true, writableWorkspace: false });
    f.runtime.dispose();
  });

  it('closes a clean main window whose only blocker is durable recovery', async () => {
    const f = fixture();
    vi.mocked(f.domain.recoverBatchOperations).mockRejectedValueOnce(new Error('unsupported durable operation'));
    vi.mocked(f.domain.flushDraft).mockResolvedValue(false);
    await f.runtime.start();
    await f.runtime.acknowledgeReady();
    expect(f.runtime.getState()).toMatchObject({ acceptedWorkspace: true, writableWorkspace: false });

    await f.runtime.requestClose();

    expect(f.domain.flushForClose).toHaveBeenCalledOnce();
    expect(f.domain.flushDraft).not.toHaveBeenCalled();
    expect(f.host.endSession).toHaveBeenCalledOnce();
    expect(f.destroyWindow).toHaveBeenCalledOnce();
    f.runtime.dispose();
  });

  it('drains the captured recovery call and refuses concurrent host handoff before close release', async () => {
    const f = fixture();
    const recovered = deferred<void>();
    vi.mocked(f.domain.recoverBatchOperations).mockImplementationOnce(() => recovered.promise);
    await f.runtime.start();
    const accepting = f.runtime.acknowledgeReady();
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce());

    const closing = f.runtime.requestClose();
    await expect(f.runtime.getState().host!.detachPanel('housecat.workspace')).rejects.toThrow('closing');
    expect(f.host.endSession).not.toHaveBeenCalled();
    expect(f.destroyWindow).not.toHaveBeenCalled();
    expect(f.domain.flushForClose).not.toHaveBeenCalled();

    recovered.resolve();
    await accepting;
    await closing;

    expect(f.domain.flushForClose).toHaveBeenCalledOnce();
    expect(f.host.endSession).toHaveBeenCalledOnce();
    expect(f.destroyWindow).toHaveBeenCalledOnce();
    f.runtime.dispose();
  });

  it('resets close-only settlement after a refused close', async () => {
    const f = fixture();
    await f.runtime.start();
    await f.runtime.acknowledgeReady();
    vi.mocked(f.domain.flushForClose).mockResolvedValueOnce(false);

    await expect(f.runtime.requestClose()).rejects.toThrow('draft');
    expect(f.host.endSession).not.toHaveBeenCalled();
    expect(f.destroyWindow).not.toHaveBeenCalled();

    await f.runtime.detachPanel('housecat.workspace');
    expect(f.domain.flushDraft).toHaveBeenCalledOnce();
    expect(f.domain.flushForClose).toHaveBeenCalledOnce();
    expect(f.host.detachPanel).toHaveBeenCalledOnce();
    f.runtime.dispose();
  });

  it('checks close settlement for a hydrated nonowner before releasing its main host', async () => {
    const f = fixture();
    await f.runtime.start();
    await f.runtime.acknowledgeReady();
    f.own(false);
    vi.mocked(f.domain.flushForClose).mockResolvedValueOnce(false);

    await expect(f.runtime.requestClose()).rejects.toThrow('draft');

    expect(f.domain.flushForClose).toHaveBeenCalledOnce();
    expect(f.host.endSession).not.toHaveBeenCalled();
    expect(f.destroyWindow).not.toHaveBeenCalled();
    f.runtime.dispose();
  });

  it('does not lend close-only settlement to concurrent detach or project transition calls', async () => {
    const f = fixture();
    await f.runtime.start();
    await f.runtime.acknowledgeReady();
    const closeFlushed = deferred<boolean>();
    vi.mocked(f.domain.flushForClose).mockImplementationOnce(() => closeFlushed.promise);

    const closing = f.runtime.requestClose();
    await vi.waitFor(() => expect(f.domain.flushForClose).toHaveBeenCalledOnce());
    const transition = vi.mocked(f.domain.registerBeforeTransition).mock.calls[0]![0];
    await expect(f.runtime.getState().host!.detachPanel('housecat.workspace')).rejects.toThrow('ready');
    await expect(transition({ fromProjectId: 'p1', toProjectId: 'p2', kind: 'open' })).rejects.toThrow('ready');
    expect(f.domain.flushDraft).not.toHaveBeenCalled();
    expect(f.host.detachPanel).not.toHaveBeenCalled();

    closeFlushed.resolve(true);
    await closing;
    expect(f.host.endSession).toHaveBeenCalledOnce();
    expect(f.destroyWindow).toHaveBeenCalledOnce();
    f.runtime.dispose();
  });

  it('restarts an interrupted recovery when native children refuse the close release', async () => {
    const f = fixture();
    const recovered = deferred<void>();
    vi.mocked(f.domain.recoverBatchOperations).mockImplementationOnce(() => recovered.promise);
    vi.mocked(f.host.endSession).mockRejectedValueOnce(new Error('children remain'));
    await f.runtime.start();
    const accepting = f.runtime.acknowledgeReady();
    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledOnce());

    const closing = f.runtime.requestClose();
    recovered.resolve();
    await accepting;
    await expect(closing).rejects.toThrow('children remain');

    await vi.waitFor(() => expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(f.runtime.getState()).toMatchObject({ ready: true, writableWorkspace: true }));
    expect(f.destroyWindow).not.toHaveBeenCalled();
    f.runtime.dispose();
  });

  it('installs listeners and hydrates committed rows before accepting rendered ownership', async () => {
    const f = fixture(); const hydrated = deferred<void>(); vi.mocked(f.domain.hydrateSelection).mockImplementation(() => hydrated.promise);
    const started = f.runtime.start();
    await vi.waitFor(() => expect(f.domain.hydrateSelection).toHaveBeenCalled());
    expect(f.transport.listen).toHaveBeenCalledOnce(); expect(f.host.acceptPanels).not.toHaveBeenCalled();
    const accepted = f.runtime.acknowledgeReady(); expect(f.runtime.getState().ready).toBe(false);
    hydrated.resolve(); await started; await accepted;
    expect(f.host.acceptPanels).toHaveBeenCalledOnce(); expect(f.runtime.getState()).toMatchObject({ ready: true, ownsWorkspace: true });
    f.runtime.dispose();
  });
  it('projects only the current ready native owner and reads a fresh identity for every request', async () => {
    const f = fixture();
    const started = f.runtime.start();
    await vi.waitFor(() => expect(f.domain.registerNativeBindingProvider).toHaveBeenCalledOnce());
    const provider = vi.mocked(f.domain.registerNativeBindingProvider).mock.calls[0]![0];
    expect(provider()).toBeNull();
    await started;
    expect(provider()).toBeNull();
    await f.runtime.acknowledgeReady();
    expect(provider()).toEqual({ app_id: 'housecat', project_id: 'p1', session_id: 's1', window_id: 'main', generation: 1 });
    (f.host.identity as { sessionId: string; generation: number }).sessionId = 's2';
    (f.host.identity as { sessionId: string; generation: number }).generation = 2;
    expect(provider()).toEqual({ app_id: 'housecat', project_id: 'p1', session_id: 's2', window_id: 'main', generation: 2 });
    f.own(false);
    expect(provider()).toBeNull();
    f.own(true);
    await vi.waitFor(() => expect(f.runtime.getState().ready).toBe(true));
    f.change({ transitioning: true });
    expect(provider()).toBeNull();
    f.change({ transitioning: false });
    f.runtime.dispose();
    expect(provider()).toBeNull();
  });
  it('withholds the grid binding while a native transfer is busy but preserves save authority for flush', async () => {
    const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
    const provider = vi.mocked(f.domain.registerNativeBindingProvider).mock.calls[0]![0];
    const authority = vi.mocked(f.domain.registerAuthority).mock.calls[0]![0];
    const flushed = deferred<boolean>();
    vi.mocked(f.domain.flushDraft).mockImplementation(() => flushed.promise);
    const transfer = f.runtime.detachPanel('housecat.workspace');
    expect(provider()).toBeNull();
    expect(authority.canEdit()).toBe(false);
    expect(authority.canSave()).toBe(true);
    flushed.resolve(false);
    await expect(transfer).rejects.toThrow('draft');
    expect(provider()).toMatchObject({ session_id: 's1', window_id: 'main' });
    f.runtime.dispose();
  });
  it('freezes store edits before a deferred flush while continuing to answer selection requests', async () => {
    const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
    const flushed = deferred<boolean>(); vi.mocked(f.domain.flushDraft).mockImplementation(() => flushed.promise);
    const pending = f.runtime.getState().host!.detachPanel('housecat.workspace');
    const authority = vi.mocked(f.domain.registerAuthority).mock.calls[0]![0];
    expect(authority.canEdit()).toBe(false); expect(authority.canSave()).toBe(true);
    f.receive({ appId: 'housecat', projectId: 'p1', sessionId: 's1', sender: { windowId: 'child', generation: 1 }, kind: 'selection-request', requestId: 'r1' });
    await vi.waitFor(() => expect(f.transport.send).toHaveBeenCalledWith(expect.objectContaining({ kind: 'selection', requestId: 'r1' })));
    flushed.resolve(false); await expect(pending).rejects.toThrow('draft');
    expect(authority.canEdit()).toBe(true); expect(f.host.detachPanel).not.toHaveBeenCalled(); f.runtime.dispose();
  });
  it('hydrates a returning owner before allowing writes', async () => {
    const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
    f.own(false); const hydrated = deferred<void>(); vi.mocked(f.domain.hydrateSelection).mockImplementation(() => hydrated.promise);
    f.own(true);
    expect(f.runtime.getState().ready).toBe(false);
    const authority = vi.mocked(f.domain.registerAuthority).mock.calls[0]![0]; expect(authority.canEdit()).toBe(false);
    hydrated.resolve(); await vi.waitFor(() => expect(f.runtime.getState().ready).toBe(true)); f.runtime.dispose();
  });
  it('refuses main close with children and never destroys the window on failed release', async () => {
    const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
    vi.mocked(f.host.endSession).mockRejectedValue(new Error('children remain'));
    await expect(f.runtime.requestClose()).rejects.toThrow('children remain');
    expect(f.destroyWindow).not.toHaveBeenCalled(); expect(f.runtime.getState().ready).toBe(true); f.runtime.dispose();
  });
  it('ignores late initialization and stops the host on dispose', async () => {
    const f = fixture(); const hydrated = deferred<void>(); vi.mocked(f.domain.hydrateSelection).mockImplementation(() => hydrated.promise);
    const pending = f.runtime.start(); await vi.waitFor(() => expect(f.domain.hydrateSelection).toHaveBeenCalled());
    f.runtime.dispose(); hydrated.resolve(); await pending;
    expect(f.host.acceptPanels).not.toHaveBeenCalled(); expect(f.host.dispose).toHaveBeenCalledOnce(); expect(f.runtime.getState().host).toBeNull();
  });
});

it('allows the owner flush during a project transition while denying new edits', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  f.change({ transitioning: true });
  const authority = vi.mocked(f.domain.registerAuthority).mock.calls[0]![0];
  expect(authority.canEdit()).toBe(false); expect(authority.canSave()).toBe(true);
  f.runtime.dispose();
});

it('hydrates a pending destination from its frozen owner before accepting workspace ownership', async () => {
  const main = fixture(); const child = fixture(true, false);
  vi.mocked(main.transport.send).mockImplementation(message => child.receive(message));
  vi.mocked(child.transport.send).mockImplementation(message => main.receive(message));
  await main.runtime.start(); await main.runtime.acknowledgeReady();
  const transfer = deferred<void>(); vi.mocked(main.host.detachPanel).mockImplementation(() => transfer.promise);
  const detach = main.runtime.getState().host!.detachPanel('housecat.workspace');
  await vi.waitFor(() => expect(main.host.detachPanel).toHaveBeenCalled());
  await child.runtime.start();
  expect(child.domain.hydrateSelection).toHaveBeenCalledWith('p1', expect.objectContaining({ fileId: 'f1', segmentId: 'a' }), expect.any(Function));
  expect(child.host.acceptPanels).not.toHaveBeenCalled();
  vi.mocked(child.host.acceptPanels).mockImplementation(async () => { main.own(false); child.own(true); transfer.resolve(); });
  await child.runtime.acknowledgeReady(); await detach;
  expect(main.runtime.getState().ownsWorkspace).toBe(false); expect(child.runtime.getState()).toMatchObject({ ready: true, ownsWorkspace: true });
  main.runtime.dispose(); child.runtime.dispose();
});

it('coalesces committed refreshes while a database read is pending', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  const refreshed = deferred<void>(); vi.mocked(f.domain.refreshCommitted).mockImplementation(() => refreshed.promise);
  const first = f.runtime.refreshCommitted(); const second = f.runtime.refreshCommitted();
  expect(f.domain.refreshCommitted).toHaveBeenCalledOnce();
  refreshed.resolve(); await first; await second; f.runtime.dispose();
});

it('loads committed rows when the local owner changes file outside an editor panel mount', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  vi.mocked(f.domain.hydrateSelection).mockClear();
  f.change({ selection: { fileId: 'new-file', segmentId: 'a' } });
  await vi.waitFor(() => expect(f.domain.hydrateSelection).toHaveBeenCalled());
  f.runtime.dispose();
});

it('reconnects the same project after a create/delete failure released the previous session', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  f.change({ transitioning: true });
  const transition = vi.mocked(f.domain.registerBeforeTransition).mock.calls[0]![0];
  await transition({ fromProjectId: 'p1', toProjectId: null, kind: 'create' });
  expect(f.runtime.getState()).toMatchObject({ host: null, ready: false });
  f.change({ transitioning: false });
  await vi.waitFor(() => expect(f.runtime.getState().host).not.toBeNull());
  await f.runtime.acknowledgeReady();
  expect(f.runtime.getState().ready).toBe(true); expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(2);
  expect(f.domain.recoverBatchOperations).toHaveBeenCalledTimes(2); f.runtime.dispose();
});

it('keeps ownership unwritable when committed hydration fails on return', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady(); f.own(false);
  vi.mocked(f.domain.hydrateSelection).mockRejectedValue(new Error('database unavailable')); f.own(true);
  await vi.waitFor(() => expect(f.runtime.getState().error).toBe('database unavailable'));
  const authority = vi.mocked(f.domain.registerAuthority).mock.calls[0]![0];
  expect(authority.canEdit()).toBe(false); expect(f.runtime.getState().ready).toBe(false); f.runtime.dispose();
});

it('drains an older committed refresh before hydrating a returning owner', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  const refreshed = deferred<void>(); vi.mocked(f.domain.refreshCommitted).mockImplementation(() => refreshed.promise);
  const refresh = f.runtime.refreshCommitted(); f.own(false); f.own(true);
  expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(1);
  refreshed.resolve(); await refresh;
  await vi.waitFor(() => expect(f.domain.hydrateSelection).toHaveBeenCalledTimes(2)); f.runtime.dispose();
});

it('refuses another host transfer while newly returned ownership is still hydrating', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady(); f.own(false);
  const response = deferred<void>(); vi.mocked(f.domain.hydrateSelection).mockImplementation(() => response.promise); f.own(true);
  const transfer = f.runtime.getState().host!.detachPanel('housecat.workspace');
  await expect(transfer).rejects.toThrow('hydrating'); expect(f.host.detachPanel).not.toHaveBeenCalled();
  response.resolve(); f.runtime.dispose();
});

it('retries failed initialization without accepting before another rendered readiness signal', async () => {
  const f = fixture(); vi.mocked(f.domain.hydrateSelection).mockRejectedValueOnce(new Error('database unavailable'));
  await expect(f.runtime.start()).rejects.toThrow('database unavailable');
  expect(f.runtime.getState().ready).toBe(false);
  await f.runtime.retry();
  expect(f.runtime.getState().error).toBeNull(); expect(f.host.acceptPanels).not.toHaveBeenCalled();
  await f.runtime.acknowledgeReady(); expect(f.runtime.getState().ready).toBe(true); f.runtime.dispose();
});

it('can close a clean main window whose initial hydration failed', async () => {
  const f = fixture(); vi.mocked(f.domain.hydrateSelection).mockRejectedValue(new Error('database unavailable'));
  await expect(f.runtime.start()).rejects.toThrow('database unavailable');
  await f.runtime.requestClose();
  expect(f.host.endSession).toHaveBeenCalledOnce(); expect(f.destroyWindow).toHaveBeenCalledOnce();
  expect(f.host.acceptPanels).not.toHaveBeenCalled(); f.runtime.dispose();
});

it('preserves a dirty draft when closing a failed startup', async () => {
  const f = fixture(); vi.mocked(f.domain.hydrateSelection).mockRejectedValue(new Error('database unavailable'));
  await expect(f.runtime.start()).rejects.toThrow('database unavailable');
  f.domain.isDirty = () => true;
  await expect(f.runtime.requestClose()).rejects.toThrow('draft');
  expect(f.destroyWindow).not.toHaveBeenCalled(); expect(f.host.endSession).not.toHaveBeenCalled(); f.runtime.dispose();
});

it('closes an unaccepted secondary after selection transport startup fails', async () => {
  const f = fixture(true, false); vi.mocked(f.transport.listen).mockRejectedValueOnce(new Error('listener failed'));
  await expect(f.runtime.start()).rejects.toThrow('listener failed');
  await f.runtime.requestClose();
  expect(f.destroyWindow).toHaveBeenCalledOnce(); expect(f.host.returnToMain).not.toHaveBeenCalled();
  expect(f.host.acceptPanels).not.toHaveBeenCalled(); expect(f.host.dispose).toHaveBeenCalledOnce();
});

it('preserves local uncertain state when an unaccepted secondary asks to close', async () => {
  const f = fixture(true, false);
  vi.mocked(f.transport.listen).mockRejectedValueOnce(new Error('listener failed'));
  vi.mocked(f.domain.flushForClose).mockResolvedValueOnce(false);
  await expect(f.runtime.start()).rejects.toThrow('listener failed');

  await expect(f.runtime.requestClose()).rejects.toThrow('Save or recover');

  expect(f.domain.flushForClose).toHaveBeenCalledOnce();
  expect(f.destroyWindow).not.toHaveBeenCalled();
  expect(f.host.returnToMain).not.toHaveBeenCalled();
  f.runtime.dispose();
});

it('retries a failed pending-destination selection request without replaying editor intents', async () => {
  const f = fixture(true, false); vi.mocked(f.transport.send).mockImplementation(() => { throw new Error('transport unavailable'); });
  await expect(f.runtime.start()).rejects.toThrow('transport unavailable');
  vi.mocked(f.transport.send).mockImplementation(message => {
    if (message.kind === 'selection-request') f.receive({ appId: 'housecat', projectId: 'p1', sessionId: 's1',
      sender: { windowId: 'main', generation: 1 }, kind: 'selection', recipient: { windowId: 'child', generation: 1 },
      requestId: message.requestId, selection: { fileId: 'f1', segmentId: 'a', sequence: 1, owner: { windowId: 'main', generation: 1 } } });
  });
  await f.runtime.retry();
  expect(f.domain.hydrateSelection).toHaveBeenCalledOnce(); expect(f.domain.executeIntent).not.toHaveBeenCalled();
  expect(f.host.acceptPanels).not.toHaveBeenCalled(); await f.runtime.acknowledgeReady();
  expect(f.runtime.getState().ready).toBe(true); f.runtime.dispose();
});

it('preserves owner announcement sequence when retrying its committed hydration', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  f.change({ selection: { fileId: 'f1', segmentId: 'b' } });
  await Promise.resolve();
  const announcements = () => vi.mocked(f.transport.send).mock.calls.map(([message]) => message).filter(message => message.kind === 'selection');
  const previous = announcements().at(-1)!.selection.sequence;
  await f.runtime.retry(); await f.runtime.acknowledgeReady();
  expect(announcements().at(-1)!.selection.sequence).toBeGreaterThanOrEqual(previous);
  f.runtime.dispose();
});

it('dismisses a refused-close error without retrying hydration or releasing the live session', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  vi.mocked(f.host.endSession).mockRejectedValue(new Error('children remain'));
  await expect(f.runtime.requestClose()).rejects.toThrow('children remain');
  const host = f.runtime.getState().host;
  f.runtime.clearError();
  expect(f.runtime.getState()).toMatchObject({ host, ready: true, error: null });
  expect(f.domain.hydrateSelection).toHaveBeenCalledOnce();
  f.change({ selection: { fileId: 'f1', segmentId: 'b' } });
  expect(f.runtime.getState().error).toBeNull(); f.runtime.dispose();
});

it('does not log out a clean nonowner main while its native child still exists', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady(); f.own(false);
  vi.mocked(f.host.endSession).mockRejectedValue(new Error('children remain'));
  const logout = vi.fn(); await expect(f.runtime.requestLogout(logout)).rejects.toThrow('children remain');
  expect(logout).not.toHaveBeenCalled(); expect(f.runtime.getState().ready).toBe(true); f.runtime.dispose();
});

it('flushes and releases the native main session before account logout without closing the window', async () => {
  const f = fixture(); await f.runtime.start(); await f.runtime.acknowledgeReady();
  const logout = vi.fn(() => { expect(f.host.endSession).toHaveBeenCalledOnce(); expect(f.runtime.getState().host).toBeNull(); });
  await f.runtime.requestLogout(logout);
  expect(f.domain.flushDraft).toHaveBeenCalledOnce(); expect(logout).toHaveBeenCalledOnce(); expect(f.destroyWindow).not.toHaveBeenCalled(); f.runtime.dispose();
});

it('rejects secondary account logout without abandoning its session', async () => {
  const f = fixture(true, true); await f.runtime.start(); await f.runtime.acknowledgeReady();
  const logout = vi.fn(); await expect(f.runtime.requestLogout(logout)).rejects.toThrow('main window');
  expect(logout).not.toHaveBeenCalled(); expect(f.host.dispose).not.toHaveBeenCalled(); f.runtime.dispose();
});

describe('the real store-backed domain', () => {
  afterEach(() => {
    useEditorStore.setState({
      isDirty: false,
      committedConflict: null,
      pendingPropagationOperation: null,
      pendingGridPropagationOperation: null,
      pendingUndoOperation: null,
      batchRecovery: { phase: 'idle' },
    });
  });

  it('can select an empty file from a clean editor', async () => {
    vi.restoreAllMocks();
    const domain = createStoreNativeWorkspaceDomain();
    useEditorStore.setState({ currentSegment: null, isDirty: false, error: null });
    useProjectStore.setState({ currentProject: { id: 'p1' } as never, currentFile: null,
      isTransitioning: false, files: [{ id: 'f2', project_id: 'p1' }] as never });
    vi.spyOn(useProjectStore.getState(), 'refreshFiles').mockResolvedValue(undefined);
    vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([]);
    try {
      await expect(domain.executeIntent({ type: 'select-file', fileId: 'f2' },
        { fileId: null, segmentId: null, sequence: 0, owner: { windowId: 'main', generation: 1 } }, () => true)).resolves.toBeUndefined();
      expect(useProjectStore.getState().currentFile?.id).toBe('f2');
    } finally { vi.restoreAllMocks(); }
  });

  it('treats a clean editor as already flushed', async () => {
    // saveSegment() reports false when there is nothing to save. Read as a
    // failed flush, that refused every panel move and project change made from
    // a saved editor - which is the normal case, and is exactly what the
    // native detach hit.
    const domain = createStoreNativeWorkspaceDomain();
    const saveSegment = vi.spyOn(useEditorStore.getState(), 'saveSegment');
    useEditorStore.setState({ isDirty: false });

    await expect(domain.flushDraft()).resolves.toBe(true);
    expect(saveSegment).not.toHaveBeenCalled();
  });

  it('uses a separate close settlement path for a clean durable recovery blocker', async () => {
    const domain = createStoreNativeWorkspaceDomain();
    const saveSegment = vi.spyOn(useEditorStore.getState(), 'saveSegment');
    useEditorStore.setState({
      isDirty: false,
      committedConflict: null,
      pendingPropagationOperation: null,
      pendingGridPropagationOperation: null,
      pendingUndoOperation: null,
      batchRecovery: {
        phase: 'blocked', projectId: '10000000-0000-4000-8000-000000000001', projectSessionToken: 1,
        reason: 'unsupported', message: 'A compatible version is required.',
        operation: {
          operationId: '40000000-0000-4000-8000-000000000001', kind: 'future_batch', requestSchema: 2,
        },
      },
    });

    await expect(domain.flushDraft()).resolves.toBe(false);
    await expect(domain.flushForClose()).resolves.toBe(true);
    expect(saveSegment).not.toHaveBeenCalled();
  });

  it('does not discard a dirty draft through close settlement', async () => {
    const domain = createStoreNativeWorkspaceDomain();
    useEditorStore.setState({
      isDirty: true,
      committedConflict: null,
      pendingPropagationOperation: null,
      pendingGridPropagationOperation: null,
      pendingUndoOperation: null,
      batchRecovery: {
        phase: 'blocked', projectId: '10000000-0000-4000-8000-000000000001', projectSessionToken: 1,
        reason: 'malformed', message: 'Stored recovery data is malformed.',
      },
    });
    const saveSegment = vi.spyOn(useEditorStore.getState(), 'saveSegment').mockResolvedValue(false);

    await expect(domain.flushForClose()).resolves.toBe(false);
    expect(saveSegment).toHaveBeenCalledOnce();
  });

  it('still requires a dirty editor to save successfully', async () => {
    const domain = createStoreNativeWorkspaceDomain();
    useEditorStore.setState({ isDirty: true });
    const saveSegment = vi
      .spyOn(useEditorStore.getState(), 'saveSegment')
      .mockResolvedValue(false);

    await expect(domain.flushDraft()).resolves.toBe(false);
    expect(saveSegment).toHaveBeenCalledOnce();

    saveSegment.mockResolvedValue(true);
    await expect(domain.flushDraft()).resolves.toBe(true);
  });
});
