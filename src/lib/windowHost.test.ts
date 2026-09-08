import { describe, expect, it, vi } from 'vitest';
import type { WindowHostSession } from '@jethac/tools-frontend-stack/host';
import { createHousecatWindowHost } from './windowHost';

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => { resolve = done; });
  return { promise, resolve };
}
function session(secondary = false): WindowHostSession {
  return {
    identity: { appId: 'housecat', projectId: 'project-1', sessionId: 'session', windowId: secondary ? 'child' : 'main', generation: 1, panelIds: ['editor'], secondary },
    ownedPanelIds: ['editor'], persistenceScope: { workspaceId: 'housecat:project-1', windowId: 'main' },
    subscribeOwnedPanels: vi.fn(() => () => {}), subscribeReturnedPanels: vi.fn(() => () => {}),
    detachPanel: vi.fn(async () => {}), returnToMain: vi.fn(async () => {}),
    acceptPanels: vi.fn(async () => {}), endSession: vi.fn(async () => {}), dispose: vi.fn(),
  };
}
function setup(host = session(), secondary = false) {
  const dependencies = {
    panelIds: ['editor', 'files'], secondary, createHost: vi.fn(async () => host),
    connectProject: vi.fn(async (_id: string) => {}), flushDraft: vi.fn(async () => true), isDraftDirty: vi.fn(() => false),
  };
  return { host, dependencies, coordinator: createHousecatWindowHost(dependencies) };
}
describe('HouseCat native window lifecycle', () => {
  it('waits for a main project and explicit rendered readiness', async () => {
    const { coordinator, dependencies, host } = setup();
    await coordinator.connect(null);
    expect(dependencies.createHost).not.toHaveBeenCalled();
    await coordinator.connect('project-1');
    expect(dependencies.createHost).toHaveBeenCalledWith(expect.objectContaining({ projectId: 'project-1', panelIds: ['editor', 'files'] }));
    expect(coordinator.getState()).toMatchObject({ loading: true, ready: false });
    expect(host.acceptPanels).not.toHaveBeenCalled();
    await coordinator.acknowledgeReady();
    expect(coordinator.getState()).toMatchObject({ loading: false, ready: true });
  });
  it('connects secondary authority before exposing a host and rejects later project transitions', async () => {
    const { coordinator, dependencies, host } = setup(session(true), true);
    const connected = deferred<void>();
    dependencies.connectProject.mockImplementation(() => connected.promise);
    const pending = coordinator.connect(null);
    await vi.waitFor(() => expect(dependencies.connectProject).toHaveBeenCalledWith('project-1'));
    expect(coordinator.getState().host).toBeNull();
    expect(host.acceptPanels).not.toHaveBeenCalled();
    connected.resolve(); await pending;
    expect(dependencies.createHost).toHaveBeenCalledWith(expect.objectContaining({ projectId: 'housecat-secondary-bootstrap' }));
    await expect(coordinator.beforeProjectTransition({ fromProjectId: 'project-1', toProjectId: null, kind: 'close' })).rejects.toThrow('secondary');
    await expect(coordinator.connect('other')).rejects.toThrow('secondary');
  });
  it('disposes a late bootstrap without releasing native authority', async () => {
    const { coordinator, dependencies, host } = setup();
    const boot = deferred<WindowHostSession>(); dependencies.createHost.mockImplementation(() => boot.promise);
    const pending = coordinator.connect('project-1'); coordinator.dispose(); boot.resolve(host); await pending;
    expect(host.dispose).toHaveBeenCalledOnce(); expect(host.endSession).not.toHaveBeenCalled();
    expect(coordinator.getState().host).toBeNull();
  });
  it('freezes interaction while saving and preserves host on failed save or transfer', async () => {
    const { coordinator, dependencies, host } = setup();
    await coordinator.connect('project-1'); await coordinator.acknowledgeReady();
    const saving = deferred<boolean>(); dependencies.flushDraft.mockImplementation(() => saving.promise);
    const guarded = coordinator.getState().host!;
    const pending = guarded.detachPanel('editor');
    expect(coordinator.getState().busy).toBe(true); expect(host.detachPanel).not.toHaveBeenCalled();
    saving.resolve(false); await expect(pending).rejects.toThrow('draft');
    expect(coordinator.getState()).toMatchObject({ host: guarded, busy: false });
    dependencies.flushDraft.mockResolvedValue(true); dependencies.isDraftDirty.mockReturnValue(true);
    await expect(guarded.returnToMain()).rejects.toThrow('draft'); expect(host.returnToMain).not.toHaveBeenCalled();
    dependencies.isDraftDirty.mockReturnValue(false); vi.mocked(host.detachPanel).mockRejectedValue(new Error('creation failed'));
    await expect(guarded.detachPanel('editor')).rejects.toThrow('creation failed');
    expect(coordinator.getState().host).toBe(guarded);
  });
  it('releases before transition and reconnects the original project after a domain failure', async () => {
    const { coordinator, dependencies, host } = setup();
    await coordinator.connect('project-1'); await coordinator.acknowledgeReady();
    await coordinator.beforeProjectTransition({ fromProjectId: 'project-1', toProjectId: null, kind: 'create' });
    expect(host.endSession).toHaveBeenCalledOnce();
    expect(coordinator.getState()).toMatchObject({ host: null, ready: false, loading: true });
    const replacement = session(); dependencies.createHost.mockResolvedValue(replacement);
    await coordinator.connect('project-1');
    expect(dependencies.createHost).toHaveBeenCalledTimes(2);
    expect(coordinator.getState().ready).toBe(false);
    await coordinator.acknowledgeReady(); expect(coordinator.getState().ready).toBe(true);
  });
  it('retains readiness and the original host when session release is rejected', async () => {
    const { coordinator, host } = setup();
    await coordinator.connect('project-1'); await coordinator.acknowledgeReady();
    const original = coordinator.getState().host; vi.mocked(host.endSession).mockRejectedValue(new Error('children remain'));
    await expect(coordinator.beforeProjectTransition({ fromProjectId: 'project-1', toProjectId: 'other', kind: 'open' })).rejects.toThrow('children remain');
    expect(coordinator.getState()).toMatchObject({ host: original, ready: true, busy: false });
  });
});

it('rejects actions from a released shell instead of moving panels in its replacement', async () => {
  const { coordinator, dependencies, host } = setup();
  await coordinator.connect('project-1'); await coordinator.acknowledgeReady();
  const original = coordinator.getState().host!;
  await coordinator.beforeProjectTransition({ fromProjectId: 'project-1', toProjectId: null, kind: 'create' });
  const replacement = session(); dependencies.createHost.mockResolvedValue(replacement);
  await coordinator.connect('project-1'); await coordinator.acknowledgeReady();
  await expect(original.detachPanel('editor')).rejects.toThrow('stale');
  expect(replacement.detachPanel).not.toHaveBeenCalled(); expect(host.detachPanel).not.toHaveBeenCalled();
});

it('does not let a main transition bypass an in-flight bootstrap', async () => {
  const { coordinator, dependencies, host } = setup();
  const boot = deferred<WindowHostSession>(); dependencies.createHost.mockImplementation(() => boot.promise);
  const pending = coordinator.connect('project-1');
  let transitioned = false;
  const transition = coordinator.beforeProjectTransition({ fromProjectId: 'project-1', toProjectId: 'other', kind: 'open' }).then(() => { transitioned = true; });
  await Promise.resolve();
  expect(transitioned).toBe(false);
  boot.resolve(host); await pending;
  await expect(transition).rejects.toThrow('not ready');
  expect(host.endSession).not.toHaveBeenCalled();
});

it('shares one readiness acknowledgement across concurrent renders', async () => {
  const { coordinator, host } = setup();
  const acceptance = deferred<void>(); vi.mocked(host.acceptPanels).mockImplementation(() => acceptance.promise);
  await coordinator.connect('project-1');
  const first = coordinator.acknowledgeReady(); const second = coordinator.acknowledgeReady();
  expect(host.acceptPanels).toHaveBeenCalledOnce();
  acceptance.resolve(); await Promise.all([first, second]);
  expect(coordinator.getState()).toMatchObject({ ready: true, error: null });
});

it.each([
  ['role', { secondary: true }],
  ['application', { appId: 'other-app' }],
])('rejects bootstrap with an unexpected %s before connecting project authority', async (_label, identity) => {
  const { coordinator, dependencies, host } = setup();
  Object.assign(host.identity, identity);
  await expect(coordinator.connect('project-1')).rejects.toThrow('identity');
  expect(dependencies.connectProject).not.toHaveBeenCalled();
  expect(host.dispose).toHaveBeenCalledOnce(); expect(coordinator.getState().host).toBeNull();
});

it('rejects secondary route identity disagreement before project connection', async () => {
  const { dependencies, host } = setup(session(true), true);
  const coordinator = createHousecatWindowHost({ ...dependencies, search: '?hostWindow=child&hostSession=stale-session' });
  await expect(coordinator.connect(null)).rejects.toThrow('identity');
  expect(dependencies.connectProject).not.toHaveBeenCalled(); expect(host.dispose).toHaveBeenCalledOnce();
});

it('keeps disposed state unchanged when readiness fails late', async () => {
  const { coordinator, host } = setup();
  const acceptance = deferred<void>();
  vi.mocked(host.acceptPanels).mockImplementation(async () => { await acceptance.promise; throw new Error('late readiness failure'); });
  await coordinator.connect('project-1');
  const pending = coordinator.acknowledgeReady();
  coordinator.dispose(); const disposedState = coordinator.getState();
  acceptance.resolve(); await expect(pending).rejects.toThrow('late readiness failure');
  expect(coordinator.getState()).toBe(disposedState);
});

it('can retry a failed readiness acknowledgement', async () => {
  const { coordinator, host } = setup();
  vi.mocked(host.acceptPanels).mockRejectedValueOnce(new Error('readiness unavailable'));
  await coordinator.connect('project-1');
  await expect(coordinator.acknowledgeReady()).rejects.toThrow('readiness unavailable');
  expect(coordinator.getState()).toMatchObject({ ready: false, error: 'readiness unavailable' });
  await coordinator.acknowledgeReady();
  expect(coordinator.getState()).toMatchObject({ ready: true, error: null });
});

it('releases a main session before readiness when startup failed, still flushing first', async () => {
  const { coordinator, dependencies, host } = setup();
  await coordinator.connect('project-1');
  await coordinator.endSessionForClose();
  expect(dependencies.flushDraft).toHaveBeenCalledOnce(); expect(host.endSession).toHaveBeenCalledOnce();
  expect(host.acceptPanels).not.toHaveBeenCalled(); expect(coordinator.getState().host).toBeNull();
});

it('clears a dismissed host error without changing the live session or readiness', async () => {
  const { coordinator, host } = setup(); await coordinator.connect('project-1'); await coordinator.acknowledgeReady();
  vi.mocked(host.endSession).mockRejectedValue(new Error('children remain'));
  await expect(coordinator.endSessionForClose()).rejects.toThrow('children remain');
  const current = coordinator.getState().host; coordinator.clearError();
  expect(coordinator.getState()).toMatchObject({ host: current, ready: true, error: null });
});
