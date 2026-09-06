import { invoke } from '@tauri-apps/api/core';
import { createTauriWindowHost, type WindowHostOptions, type WindowHostSession } from '@jethac/tools-frontend-stack/host';
import type { ProjectTransition } from '../stores/projectStore';

export interface HousecatWindowHostState {
  host: WindowHostSession | null;
  loading: boolean;
  ready: boolean;
  busy: boolean;
  error: string | null;
}
export interface HousecatWindowHostOptions {
  panelIds: readonly string[];
  secondary?: boolean;
  search?: string;
  captureLayout?: () => string;
  createHost?: (options: WindowHostOptions) => Promise<WindowHostSession>;
  connectProject: (projectId: string) => Promise<void>;
  flushDraft: () => Promise<boolean>;
  isDraftDirty: () => boolean;
}
export function isSecondaryHostRoute(search = window.location.search): boolean {
  const params = new URLSearchParams(search);
  return params.has('hostWindow') || params.has('hostSession');
}

/** App lifecycle only; native ownership, transfer rollback and polling belong to the shared host. */
export function createHousecatWindowHost(options: HousecatWindowHostOptions) {
  let state: HousecatWindowHostState = { host: null, loading: false, ready: false, busy: false, error: null };
  let raw: WindowHostSession | null = null;
  let disposed = false;
  let connecting: Promise<void> | null = null;
  let acceptance: { host: WindowHostSession; promise: Promise<void> } | null = null;
  let authoritativeOpening: string | null = null;
  const listeners = new Set<() => void>();
  const search = options.search ?? window.location.search;
  const route = new URLSearchParams(search);
  const secondary = options.secondary ?? isSecondaryHostRoute(search);
  const publish = (patch: Partial<HousecatWindowHostState>) => {
    if (disposed) return;
    state = { ...state, ...patch };
    for (const listener of listeners) listener();
  };
  const fail = (error: unknown) => publish({ error: error instanceof Error ? error.message : String(error) });
  const createHost = options.createHost ?? ((config: WindowHostOptions) => createTauriWindowHost({ ...config, invoke }));
  async function guarded(operation: (host: WindowHostSession) => Promise<void>, allowBeforeReady = false): Promise<void> {
    if (disposed || !raw) throw new Error('Window host is unavailable');
    if (state.busy || (!allowBeforeReady && !state.ready)) throw new Error('Window host is not ready');
    const host = raw;
    publish({ busy: true, error: null });
    try {
      if (!await options.flushDraft() || options.isDraftDirty()) throw new Error('Save the current draft before moving panels or changing projects');
      if (disposed || host !== raw) throw new Error('Window host is unavailable');
      await operation(host);
    } catch (error) { fail(error); throw error; }
    finally { publish({ busy: false }); }
  }
  function wrap(host: WindowHostSession): WindowHostSession {
    const current = async (operation: () => Promise<void>) => {
      if (host !== raw) throw new Error('Window host shell is stale');
      await operation();
    };
    return {
      identity: host.identity, persistenceScope: host.persistenceScope,
      get ownedPanelIds() { return host.ownedPanelIds; },
      subscribeOwnedPanels: (listener) => host.subscribeOwnedPanels(listener),
      subscribeReturnedPanels: (listener) => host.subscribeReturnedPanels(listener),
      detachPanel: (panelId) => current(() => guarded((active) => active.detachPanel(panelId))),
      returnToMain: () => current(() => guarded((active) => active.returnToMain())),
      acceptPanels: () => current(acknowledgeReady),
      endSession: () => current(() => guarded(release)),
      dispose: () => { if (host === raw) dispose(); },
    };
  }
  async function release(host: WindowHostSession): Promise<void> {
    await host.endSession();
    raw = null;
    publish({ host: null, ready: false, loading: true });
  }
  async function connect(projectId: string | null): Promise<void> {
    if (disposed) return;
    if (connecting) { await connecting; if (disposed) return; }
    if (raw) {
      if (projectId === raw.identity.projectId || (secondary && projectId === null)) return;
      throw new Error(secondary ? 'A secondary window cannot switch projects' : 'Release the window host before switching projects');
    }
    if (!secondary && !projectId) { publish({ loading: false, ready: false, error: null }); return; }
    publish({ loading: true, ready: false, error: null });
    connecting = (async () => {
      let host: WindowHostSession | null = null;
      try {
        host = await createHost({ appId: 'housecat', projectId: secondary ? 'housecat-secondary-bootstrap' : projectId!, panelIds: options.panelIds,
          ...(options.captureLayout ? { captureLayout: options.captureLayout } : {}), onError: fail });
        if (disposed) { host.dispose(); return; }
        if (host.identity.appId !== 'housecat' || host.identity.secondary !== secondary
          || (route.has('hostWindow') && route.get('hostWindow') !== host.identity.windowId)
          || (route.has('hostSession') && route.get('hostSession') !== host.identity.sessionId)) {
          throw new Error('Window host identity does not match this application window');
        }
        if (host.identity.secondary) {
          authoritativeOpening = host.identity.projectId;
          try { await options.connectProject(host.identity.projectId); }
          finally { authoritativeOpening = null; }
        } else if (secondary || host.identity.projectId !== projectId) {
          throw new Error('Window host project identity does not match the requested project');
        }
        if (disposed) { host.dispose(); return; }
        raw = host;
        publish({ host: wrap(host) });
      } catch (error) {
        host?.dispose();
        publish({ loading: false }); fail(error); throw error;
      }
    })();
    try { await connecting; } finally { connecting = null; }
  }
  async function acknowledgeReady(): Promise<void> {
    if (disposed || !raw || state.ready) return;
    const host = raw;
    if (acceptance?.host === host) return acceptance.promise;
    const promise = (async () => {
      try {
        await host.acceptPanels();
        if (!disposed && raw === host) publish({ loading: false, ready: true, error: null });
      } catch (error) {
        if (!disposed && raw === host) fail(error);
        throw error;
      }
    })();
    acceptance = { host, promise };
    try { await promise; }
    finally { if (acceptance?.promise === promise) acceptance = null; }
  }
  async function beforeProjectTransition(transition: ProjectTransition): Promise<void> {
    if (disposed) return;
    if (secondary) {
      if (authoritativeOpening === transition.toProjectId && transition.kind === 'open') return;
      throw new Error('A secondary window cannot change projects');
    }
    if (connecting) await connecting;
    if (disposed) return;
    if (!raw) return;
    await guarded(release);
  }
  function dispose(): void {
    if (disposed) return;
    disposed = true; raw?.dispose(); raw = null;
    state = { ...state, host: null, loading: false, ready: false, busy: false };
    listeners.clear();
  }
  return { getState: () => state, subscribe: (listener: () => void) => { listeners.add(listener); return () => { listeners.delete(listener); }; },
    connect, acknowledgeReady, beforeProjectTransition, clearError: () => publish({ error: null }),
    // Failed domain bootstrap must not trap a clean main window; native release still refuses children.
    endSessionForClose: () => guarded(release, true),
    detachPanel: (panelId: string) => guarded((host) => host.detachPanel(panelId)),
    returnToMain: () => guarded((host) => host.returnToMain()), dispose };
}
export type HousecatWindowHost = ReturnType<typeof createHousecatWindowHost>;
