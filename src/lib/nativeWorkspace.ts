import type { WindowHostSession } from '@jethac/tools-frontend-stack/host';
import { createHousecatWindowHost, isSecondaryHostRoute, type HousecatWindowHostOptions } from './windowHost';
import { createEditorSession, createTauriEditorSessionTransport, type EditorIntent, type EditorSelection, type EditorSelectionIds, type EditorSessionTransport } from './editorSession';
import { registerEditorAuthority, type EditorAuthority } from './editorAuthority';
import { registerBeforeProjectTransition, useProjectStore, type ProjectTransition } from '../stores/projectStore';
import { registerEditorNativeBindingProvider, settleEditorCloseWrites, settleEditorWrites, useEditorStore } from '../stores/editorStore';
import type { EditorNativeBindingProvider } from '../stores/editorStore';
import type { NativeWindowHostBinding } from '../types/batchOperation';
import { segmentApi } from './api';

const WORKSPACE_PANEL = 'housecat.workspace';
export interface NativeWorkspaceSnapshot { projectId: string | null; transitioning: boolean; selection: EditorSelectionIds }
export interface NativeWorkspaceDomain {
  snapshot(): NativeWorkspaceSnapshot;
  subscribe(listener: () => void): () => void;
  connectProject(projectId: string): Promise<void>;
  hydrateSelection(projectId: string, selection: EditorSelectionIds | null, current: () => boolean): Promise<void>;
  recoverBatchOperations(projectId: string, binding: NativeWindowHostBinding, current: () => boolean): Promise<void>;
  refreshCommitted(): Promise<void>;
  executeIntent(intent: EditorIntent, expected: EditorSelection, current: () => boolean): Promise<void>;
  flushDraft(): Promise<boolean>;
  flushForClose(): Promise<boolean>;
  isDirty(): boolean;
  registerBeforeTransition(callback: (transition: ProjectTransition) => Promise<void>): () => void;
  registerAuthority(authority: EditorAuthority): () => void;
  registerNativeBindingProvider(provider: EditorNativeBindingProvider): () => void;
}
export interface NativeWorkspaceOptions extends Pick<HousecatWindowHostOptions, 'panelIds' | 'secondary' | 'search' | 'captureLayout' | 'createHost'> {
  domain?: NativeWorkspaceDomain;
  transport?: EditorSessionTransport;
  destroyWindow(): Promise<void>;
  refreshIntervalMs?: number;
}
export interface NativeWorkspaceState {
  host: WindowHostSession | null;
  ready: boolean;
  busy: boolean;
  error: string | null;
  ownsWorkspace: boolean;
  acceptedWorkspace: boolean;
  writableWorkspace: boolean;
}
const sameSelection = (a: EditorSelectionIds, b: EditorSelectionIds) => a.fileId === b.fileId && a.segmentId === b.segmentId;
class CommittedHydrationChanged extends Error {
  constructor() { super('Editor context changed during committed hydration'); }
}
class NativeHydrationReplaced extends Error {
  constructor(readonly selection: EditorSelectionIds, readonly fileChanged: boolean) {
    super('Native hydration was replaced by a newer editor selection');
  }
}

/** DB-only hydration: no authority bypass is opened while requests are in flight. */
export function createStoreNativeWorkspaceDomain(): NativeWorkspaceDomain {
  const snapshot = (): NativeWorkspaceSnapshot => {
    const project = useProjectStore.getState();
    const segment = useEditorStore.getState().currentSegment;
    return { projectId: project.currentProject?.id ?? null, transitioning: project.isTransitioning,
      selection: { fileId: project.currentFile?.id ?? null,
        segmentId: segment?.project_id === project.currentProject?.id ? segment?.id ?? null : null } };
  };
  async function hydrateSelection(projectId: string, selection: EditorSelectionIds | null, current: () => boolean) {
    if (selection !== null) return hydrateSelectionOnce(projectId, selection, current);
    // Initial local selection follows auto-import completion. Explicit remote IDs never do.
    const deadline = Date.now() + 10000;
    for (let attempt = 0; attempt < 4; attempt++) {
      // The editor's own load has to be settled too, not just the project's.
      // Master loads segments asynchronously after the project opens, so a
      // hydration that started while that was still running had currentSegment
      // change under it on every attempt and exhausted the retries — which is
      // what a detached window hit, leaving it frozen on "Editor context
      // changed during committed hydration" with only Retry reachable.
      while (current() && snapshot().projectId === projectId &&
        (useProjectStore.getState().isLoading || useEditorStore.getState().isLoading
          || snapshot().transitioning)) {
        if (useEditorStore.getState().isDirty) throw new Error('Committed hydration cannot replace a dirty draft');
        if (Date.now() >= deadline) throw new Error('Project initialization has not settled; retry when imports finish');
        await new Promise(resolve => setTimeout(resolve, 25));
      }
      if (!current()) return;
      try { await hydrateSelectionOnce(projectId, null, current); return; }
      catch (error) {
        if (!(error instanceof CommittedHydrationChanged) || snapshot().projectId !== projectId || attempt === 3) throw error;
      }
    }
  }
  async function hydrateSelectionOnce(projectId: string, selection: EditorSelectionIds | null, current: () => boolean) {
    const initial = snapshot();
    const initialSegment = useEditorStore.getState().currentSegment;
    const valid = () => {
      if (!current()) return false;
      if (useEditorStore.getState().isDirty) throw new Error('Committed hydration cannot replace a dirty draft');
      if (snapshot().projectId !== projectId || snapshot().transitioning || (selection === null && useProjectStore.getState().isLoading)
        || !sameSelection(initial.selection, snapshot().selection)
        || useEditorStore.getState().currentSegment !== initialSegment) throw new CommittedHydrationChanged();
      return true;
    };
    if (!valid()) return;
    // Another native window may have imported this file since our last poll.
    await useProjectStore.getState().refreshFiles();
    if (!valid()) return;
    const fileId = selection ? selection.fileId : initial.selection.fileId;
    const file = fileId ? useProjectStore.getState().files.find(row => row.id === fileId && row.project_id === projectId) : null;
    if (fileId && !file) throw new Error('Selected file is no longer available in this project');
    const rows = fileId ? await segmentApi.listByFile(fileId) : await segmentApi.listByProject(projectId);
    if (!valid()) return;
    if (rows.some(row => row.project_id !== projectId || (fileId && row.file_id !== fileId))) throw new Error('Committed editor rows belong to another project or file');
    const selected = selection ? rows.find(row => row.id === selection.segmentId) ?? null
      : rows.find(row => row.id === initial.selection.segmentId) ?? rows[0] ?? null;
    if (selection?.segmentId && !selected) throw new Error('Selected segment is no longer available');
    const context = selected ? await segmentApi.getWithContext(selected.id, { notification: 'interactive' }) : null;
    if (!valid()) return;
    if (context && (context.current.id !== selected?.id || context.current.project_id !== projectId)) throw new Error('Committed editor context has changed');
    useProjectStore.getState().selectFile(file ?? null);
    useEditorStore.setState({ segments: rows, filteredSegments: rows, currentSegment: selected,
      currentSegmentIndex: selected ? rows.findIndex(row => row.id === selected.id) : -1,
      // The draft takes the row's pair; presence is never read off the text.
      editingTarget: selected?.target ?? '', editingTargetPresent: selected?.target_present ?? false,
      isDirty: false, isLoading: false, segmentContext: context,
      error: null, committedConflict: null, filterStatus: 'all', filterMatchType: 'all', filterQaIssues: false, searchQuery: '',
      undoStack: [], redoStack: [], navigationHistory: [], navigationHistoryIndex: -1 });
  }
  return {
    snapshot, hydrateSelection,
    recoverBatchOperations: (projectId, binding, current) =>
      useEditorStore.getState().recoverBatchOperations(projectId, binding, current),
    subscribe(listener) { const project = useProjectStore.subscribe(listener); const editor = useEditorStore.subscribe(listener); return () => { project(); editor(); }; },
    connectProject: async projectId => {
      await useProjectStore.getState().openProject(projectId);
      if (useProjectStore.getState().currentProject?.id !== projectId) throw new Error(useProjectStore.getState().error ?? 'Could not connect the authoritative project');
    },
    async refreshCommitted() {
      const before = snapshot();
      if (!before.projectId || before.transitioning) return;
      await useProjectStore.getState().refreshFiles();
      const after = snapshot();
      if (after.projectId !== before.projectId || after.transitioning || after.selection.fileId !== before.selection.fileId) return;
      await useEditorStore.getState().refreshCommittedSegments();
    },
    // A clean editor is a flushed one. saveSegment() reports false when there
    // is nothing to save, which is not a failure — treating it as one refused
    // every panel move and project change made from a saved editor, which is
    // the normal case.
    flushDraft: async () => await settleEditorWrites() &&
      (!useEditorStore.getState().isDirty || useEditorStore.getState().saveSegment()),
    flushForClose: async () => await settleEditorCloseWrites() &&
      (!useEditorStore.getState().isDirty || useEditorStore.getState().saveSegment()),
    isDirty: () => useEditorStore.getState().isDirty,
    registerBeforeTransition: registerBeforeProjectTransition, registerAuthority: registerEditorAuthority,
    registerNativeBindingProvider: registerEditorNativeBindingProvider,
    async executeIntent(intent, expected, current) {
      const assertExpected = () => {
        if (!current() || !sameSelection(snapshot().selection, expected)) throw new Error('Editor ownership or selection changed');
      };
      assertExpected();
      const editor = useEditorStore.getState();
      switch (intent.type) {
        case 'insert-text': editor.insertMatch(intent.text); break;
        case 'copy-source': editor.copySourceToTarget(); break;
        case 'confirm': await editor.confirmSegment(); break;
        case 'navigate': await (intent.direction === 'next' ? editor.nextSegment() : editor.previousSegment()); break;
        case 'select-file': {
          if (!await settleEditorWrites() ||
            (useEditorStore.getState().isDirty && !await useEditorStore.getState().saveSegment()) ||
            useEditorStore.getState().isDirty) throw new Error('Save the current draft before changing files');
          assertExpected();
          await useProjectStore.getState().refreshFiles();
          assertExpected();
          const projectId = snapshot().projectId;
          const file = useProjectStore.getState().files.find(row => row.id === intent.fileId && row.project_id === projectId);
          if (!file || !projectId) throw new Error('Selected file is no longer available');
          const rows = await segmentApi.listByFile(file.id);
          assertExpected();
          await hydrateSelection(projectId, { fileId: file.id, segmentId: rows[0]?.id ?? null }, current);
          break;
        }
      }
      if (useEditorStore.getState().error) throw new Error(useEditorStore.getState().error!);
    },
  };
}

/** Joins native panel authority to HouseCat's committed data and selection protocol. */
export function createNativeWorkspace(options: NativeWorkspaceOptions) {
  const domain = options.domain ?? createStoreNativeWorkspaceDomain();
  const secondary = options.secondary ?? isSecondaryHostRoute(options.search);
  const transport = options.transport ?? createTauriEditorSessionTransport();
  let disposed = false;
  let started: Promise<void> | null = null;
  let boundHost: WindowHostSession | null = null;
  let editorSession: ReturnType<typeof createEditorSession> | null = null;
  let hydrated = false;
  let rendered = false;
  let recovered = false;
  let initializing = false;
  let executingIntent = false;
  let revision = 0;
  let hydrationRevision = 0;
  let initialization: Promise<void> = Promise.resolve();
  let hydration: Promise<void> = Promise.resolve();
  let refresh: Promise<void> | null = null;
  let closing: Promise<void> | null = null;
  let loggingOut: Promise<void> | null = null;
  let closeRequested = false;
  let closeRecoveryDrain = false;
  let closeRelease = false;
  let retrying: Promise<void> | null = null;
  let recoveryEpoch = 0;
  let recoveryAttempt: { epoch: number; promise: Promise<void> } | null = null;
  let hydrationObservation: {
    version: number;
    initial: EditorSelectionIds;
    latest: EditorSelectionIds | null;
  } | null = null;
  let localError: string | null = null;
  let ownershipStop: (() => void) | null = null;
  let selectionStop: (() => void) | null = null;
  let timer: ReturnType<typeof setInterval> | null = null;
  let lastSnapshot = domain.snapshot();
  const stops: Array<() => void> = [];
  const listeners = new Set<() => void>();
  let state: NativeWorkspaceState = {
    host: null, ready: false, busy: false, error: null, ownsWorkspace: false,
    acceptedWorkspace: false, writableWorkspace: false,
  };
  const owns = () => !!boundHost?.ownedPanelIds.includes(WORKSPACE_PANEL);
  const accepted = () => !disposed && rendered && hydrated && coordinator.getState().ready && !domain.snapshot().transitioning;
  const writableOwner = () => accepted() && owns() && recovered;
  // Save authority survives the already-authorized handoff/close flush. New
  // edits still require an idle, accepted workspace through canEdit().
  const canSave = () => !disposed && hydrated && coordinator.getState().ready && owns() && recovered;
  // A non-owner remains a readable shell. An owner is not ready until its
  // accepted native identity has completed durable recovery.
  const connected = () => accepted() && (!owns() || recovered);
  const canEdit = () => writableOwner() && !coordinator.getState().busy && !closeRequested;
  const coordinator = createHousecatWindowHost({ ...options, secondary,
    connectProject: projectId => domain.connectProject(projectId),
    isDraftDirty: () => domain.isDirty(),
    async flushDraft() {
      if (closeRecoveryDrain) throw new Error('Native workspace is closing');
      if (!hydrated) {
        if (closeRelease) return domain.flushForClose();
        if (closeRequested && !domain.isDirty()) return true;
        throw new Error(closeRequested ? 'Save or recover the current draft before closing' : 'Native workspace is still hydrating');
      }
      if (closeRelease) {
        const saved = await domain.flushForClose();
        if (saved && !domain.isDirty() && connected()) await editorSession?.publishSelection();
        return saved;
      }
      if (!owns()) return !domain.isDirty();
      const saved = await domain.flushDraft();
      if (saved && !domain.isDirty() && connected()) await editorSession?.publishSelection();
      return saved;
    },
  });
  function publish() {
    if (disposed) return;
    const host = coordinator.getState();
    state = { host: host.host, ready: connected(), busy: host.busy || !!closing || domain.snapshot().transitioning,
      error: localError ?? host.error, ownsWorkspace: owns(),
      acceptedWorkspace: accepted() && owns(), writableWorkspace: writableOwner() };
    for (const listener of listeners) listener();
  }
  function fail(error: unknown) { if (!disposed) { localError = error instanceof Error ? error.message : String(error); publish(); } }
  function invalidateRecoveryAttempt() {
    recoveryEpoch++;
    recoveryAttempt = null;
  }
  function invalidateRecovery() {
    invalidateRecoveryAttempt();
    recovered = false;
  }
  function bindingFor(host: WindowHostSession): NativeWindowHostBinding {
    const identity = host.identity;
    return Object.freeze({
      app_id: identity.appId,
      project_id: identity.projectId,
      session_id: identity.sessionId,
      window_id: identity.windowId,
      generation: identity.generation,
    });
  }
  function recoverOwnedWorkspace(): Promise<void> {
    const host = boundHost;
    if (!host || !accepted() || !owns() || closeRequested || coordinator.getState().busy) {
      return Promise.reject(new Error('Native workspace recovery is unavailable'));
    }
    const epoch = recoveryEpoch;
    if (recoveryAttempt?.epoch === epoch) return recoveryAttempt.promise;
    const binding = bindingFor(host);
    const selection = domain.snapshot().selection;
    const current = () => {
      const identity = host.identity;
      const snapshot = domain.snapshot();
      return !disposed && boundHost === host && recoveryEpoch === epoch && accepted() && owns() &&
        !closeRequested && !coordinator.getState().busy &&
        snapshot.projectId === binding.project_id && sameSelection(snapshot.selection, selection) &&
        identity.appId === binding.app_id && identity.projectId === binding.project_id &&
        identity.sessionId === binding.session_id && identity.windowId === binding.window_id &&
        identity.generation === binding.generation;
    };
    recovered = false;
    publish();
    const attempt = { epoch, promise: Promise.resolve() };
    attempt.promise = (async () => {
      await domain.recoverBatchOperations(binding.project_id, binding, current);
      if (!current()) return;
      recovered = true;
      publish();
    })().finally(() => {
      if (recoveryAttempt === attempt) recoveryAttempt = null;
    });
    recoveryAttempt = attempt;
    return attempt.promise;
  }
  function clearBinding() {
    revision++; hydrationRevision++; invalidateRecovery(); hydrated = false; rendered = false;
    ownershipStop?.(); ownershipStop = null; selectionStop?.(); selectionStop = null;
    editorSession?.dispose(); editorSession = null; boundHost = null;
  }
  function hydrate(selection: EditorSelectionIds | null): Promise<void> {
    const host = boundHost;
    if (!host) return Promise.resolve();
    const version = ++hydrationRevision;
    const observation = {
      version,
      initial: { ...domain.snapshot().selection },
      latest: null as EditorSelectionIds | null,
    };
    hydrationObservation = observation;
    hydrated = false; publish();
    const current = () => !disposed && boundHost === host && version === hydrationRevision;
    hydration = (async () => {
      try {
        // Older polling results must settle before the new ownership baseline is read.
        if (refresh) await refresh.catch(() => {});
        if (!current()) return;
        await domain.hydrateSelection(host.identity.projectId, selection, current);
        if (!current()) return;
        hydrated = true; localError = null; publish();
        if (connected() && owns()) await editorSession?.publishSelection();
      } catch (error) {
        if (current() && observation.latest && !sameSelection(observation.latest, observation.initial)) {
          throw new NativeHydrationReplaced(
            observation.latest,
            observation.latest.fileId !== observation.initial.fileId,
          );
        }
        throw error;
      } finally {
        if (hydrationObservation === observation) hydrationObservation = null;
      }
    })();
    void hydration.catch(error => {
      if (current() && !(error instanceof NativeHydrationReplaced)) fail(error);
    });
    return hydration;
  }
  function hydrateAndRecover(selection: EditorSelectionIds | null): Promise<void> {
    invalidateRecovery();
    const host = boundHost;
    const epoch = recoveryEpoch;
    const current = () => !disposed && !!host && boundHost === host && recoveryEpoch === epoch;
    return (async () => {
      try { await hydrate(selection); }
      catch (error) {
        if (error instanceof NativeHydrationReplaced && current()) {
          await hydrateAndRecover(error.fileChanged ? null : error.selection);
        }
        return; // hydrate() reports other failures only against its own host/version.
      }
      if (!current()) return;
      try { await recoverOwnedWorkspace(); }
      catch { return; }
      if (current() && connected() && owns()) {
        try { await editorSession?.publishSelection(); }
        catch (error) { if (current()) fail(error); }
      }
    })();
  }
  function bind(host: WindowHostSession) {
    clearBinding(); boundHost = host;
    const version = revision;
    const current = () => !disposed && boundHost === host && revision === version;
    initializing = true;
    editorSession = createEditorSession({ projectId: host.identity.projectId, sessionId: host.identity.sessionId,
      identity: host.identity, transport, ownsWorkspace: owns, ready: connected, canExecute: canEdit,
      getSelection: () => domain.snapshot().selection,
      async executeIntent(intent, expected) {
        executingIntent = true;
        try { await domain.executeIntent(intent, expected, () => current() && canEdit()); }
        finally { executingIntent = false; }
      },
    });
    const session = editorSession;
    selectionStop = session.subscribe(selection => {
      if (current() && selection && !owns() && !initializing) void hydrate(selection).catch(() => {});
    });
    let wasOwner = owns();
    ownershipStop = host.subscribeOwnedPanels(() => {
      if (!current()) return;
      const owner = owns();
      const gained = owner && !wasOwner;
      const lost = !owner && wasOwner;
      wasOwner = owner;
      if (lost) invalidateRecovery();
      if (gained && !initializing) {
        void hydrateAndRecover(session.getSelection() ?? domain.snapshot().selection);
      }
      publish();
    });
    initialization = (async () => {
      await session.start(); if (!current()) return;
      const selection = owns() ? domain.snapshot().selection : await session.requestSelection();
      if (!current()) return;
      // An empty fresh main project needs an initial selection from committed rows.
      await hydrate(owns() && !selection.segmentId ? null : selection);
      if (!current()) return;
      initializing = false;
    })();
    void initialization.catch(error => { if (current()) { initializing = false; fail(error); } });
  }
  let hostWasBusy = false;
  function onHostChange() {
    const coordinatorState = coordinator.getState();
    // A handoff invalidates any in-flight recovery continuation, but a
    // previously converged owner retains save authority long enough for the
    // handoff guard to flush its draft.
    if (coordinatorState.busy && !hostWasBusy) invalidateRecoveryAttempt();
    hostWasBusy = coordinatorState.busy;
    const host = coordinatorState.host;
    if (host !== boundHost) { if (host) bind(host); else clearBinding(); }
    publish();
  }
  async function reconcileProject() {
    if (disposed || domain.snapshot().transitioning) return;
    await coordinator.connect(domain.snapshot().projectId);
    await initialization;
  }
  function onDomainChange() {
    const next = domain.snapshot(); const previous = lastSnapshot; lastSnapshot = next;
    const selectionChanged = !sameSelection(next.selection, previous.selection);
    if (!hydrated && selectionChanged && hydrationObservation?.version === hydrationRevision) {
      hydrationObservation.latest = { ...next.selection };
    }
    if (next.projectId !== previous.projectId) invalidateRecovery();
    else if (next.transitioning !== previous.transitioning) invalidateRecoveryAttempt();
    publish();
    if (!secondary && (next.projectId !== previous.projectId || (previous.transitioning && !next.transitioning))) {
      void reconcileProject().catch(fail);
    }
    // hydrate() closes `hydrated` before it asks the store to clear and set the
    // selected row. Ignore those synchronous notifications; once hydration
    // settles recoverOwnedWorkspace captures the final resulting selection.
    if (!recovered && hydrated && selectionChanged && owns() && rendered && coordinator.getState().ready &&
      !next.transitioning && !initializing) {
      // The store intentionally rejects a recovery whose file/selection
      // context changed. Begin a fresh hydrate/recovery cycle for that current
      // context so the unchanged host cannot remain stuck in `recovering`.
      void hydrateAndRecover(next.selection.fileId !== previous.selection.fileId ? null : next.selection);
    } else if (connected() && owns() && !executingIntent) {
      if (next.selection.fileId !== previous.selection.fileId) void hydrate(null).catch(() => {});
      else if (selectionChanged) void editorSession?.publishSelection().catch(fail);
    }
  }
  async function refreshCommitted() {
    if (disposed || !connected()) return;
    if (refresh) return refresh;
    refresh = domain.refreshCommitted();
    try { await refresh; } catch (error) { fail(error); }
    finally { refresh = null; }
  }
  function start(): Promise<void> {
    if (disposed) return Promise.reject(new Error('Native workspace is disposed'));
    return started ??= (async () => {
      stops.push(domain.registerAuthority({ canEdit, canSave }));
      stops.push(domain.registerNativeBindingProvider(() => {
        const host = boundHost;
        if (!host || !connected() || !owns() || coordinator.getState().busy || closeRequested || closing) return null;
        const identity = host.identity;
        return {
          app_id: identity.appId,
          project_id: identity.projectId,
          session_id: identity.sessionId,
          window_id: identity.windowId,
          generation: identity.generation,
        };
      }));
      stops.push(domain.registerBeforeTransition(coordinator.beforeProjectTransition));
      stops.push(coordinator.subscribe(onHostChange));
      stops.push(domain.subscribe(onDomainChange));
      window.addEventListener('focus', onFocus);
      timer = setInterval(onFocus, options.refreshIntervalMs ?? 1000);
      await reconcileProject();
    })().catch(error => { fail(error); throw error; });
  }
  function onFocus() { void refreshCommitted(); }
  async function acknowledgeReady() {
    rendered = true;
    const host = boundHost;
    await initialization; await hydration;
    if (disposed || !host || boundHost !== host || !rendered || !hydrated) return;
    await coordinator.acknowledgeReady();
    await hydration;
    if (accepted() && owns()) {
      try { await recoverOwnedWorkspace(); }
      catch { /* The store publishes a distinct persistent recovery failure. */ }
    }
    if (connected() && owns()) await editorSession?.publishSelection();
    publish();
  }
  async function dispatchIntent(intent: EditorIntent, config: { signal?: AbortSignal } = {}) {
    if (!connected() || coordinator.getState().busy || !editorSession) throw new Error('Editor session is not ready');
    try { await editorSession.dispatchIntent(intent, config); } catch (error) { fail(error); throw error; }
  }
  function retry(): Promise<void> {
    if (retrying) return retrying;
    if (disposed || closeRequested || coordinator.getState().busy || domain.snapshot().transitioning) return Promise.reject(new Error('Native workspace is busy or unavailable'));
    if (domain.isDirty()) return Promise.reject(new Error('Preserve the current draft before retrying workspace hydration'));
    retrying = (async () => {
      await initialization.catch(() => {});
      if (disposed) return;
      invalidateRecovery();
      localError = null;
      if (boundHost && editorSession) {
        const host = boundHost;
        const session = editorSession;
        rendered = false; hydrated = false; initializing = true;
        publish();
        // Retain request deduplication and the owner's monotonic selection sequence.
        initialization = (async () => {
          try {
            await session.start();
            if (disposed || boundHost !== host) return;
            const selection = owns() ? session.getSelection() ?? domain.snapshot().selection : await session.requestSelection();
            if (disposed || boundHost !== host) return;
            await hydrate(owns() && !selection.segmentId ? null : selection);
          } finally { if (boundHost === host) initializing = false; }
        })();
        await initialization;
      } else await reconcileProject();
    })();
    return retrying.catch(error => { fail(error); throw error; }).finally(() => { retrying = null; });
  }
  function retryRecovery(): Promise<void> {
    if (recoveryAttempt?.epoch === recoveryEpoch) return recoveryAttempt.promise;
    if (disposed || closeRequested || coordinator.getState().busy || domain.snapshot().transitioning ||
      !accepted() || !owns()) return Promise.reject(new Error('Native workspace recovery is unavailable'));
    return recoverOwnedWorkspace();
  }
  function requestClose(): Promise<void> {
    if (loggingOut) return Promise.reject(new Error('Account logout is still pending'));
    if (closing) return closing;
    const activeRecovery = recoveryAttempt?.promise ?? null;
    let restartInterruptedRecovery = false;
    closeRequested = true;
    closeRecoveryDrain = true;
    invalidateRecoveryAttempt();
    closing = (async () => {
      await activeRecovery?.catch(() => {});
      if (disposed) return;
      closeRecoveryDrain = false;
      closeRelease = true;
      const host = boundHost;
      try {
        if (host?.identity.secondary && coordinator.getState().ready && hydrated) await coordinator.returnToMain();
        else {
          if (host && !host.identity.secondary) await coordinator.endSessionForClose();
          else if (!await domain.flushForClose() || domain.isDirty()) {
            throw new Error('Save or recover the current draft before closing');
          }
          await options.destroyWindow();
        }
      } finally {
        closeRelease = false;
      }
      dispose();
    })();
    publish();
    return closing.catch(error => {
      restartInterruptedRecovery = Boolean(activeRecovery);
      fail(error);
      throw error;
    }).finally(() => {
      closing = null;
      closeRequested = false;
      closeRecoveryDrain = false;
      closeRelease = false;
      publish();
      if (restartInterruptedRecovery && !disposed && accepted() && owns()) {
        void recoverOwnedWorkspace().catch(() => {});
      }
    });
  }
  function requestLogout(finishLogout: () => void): Promise<void> {
    if (loggingOut) return loggingOut;
    if (disposed || closing || domain.snapshot().transitioning) return Promise.reject(new Error('Native workspace is busy or unavailable'));
    if (secondary) return Promise.reject(new Error('Return to the main window to log out'));
    if (!boundHost && domain.snapshot().projectId) return Promise.reject(new Error('Wait for the project session before logging out'));
    closeRequested = true;
    invalidateRecoveryAttempt();
    loggingOut = (async () => {
      const host = boundHost;
      try {
        if (host) await host.endSession();
        else if (domain.isDirty()) throw new Error('Save the current draft before logging out');
        if (disposed) throw new Error('Native workspace is unavailable');
        finishLogout();
      } catch (error) {
        if (host && !boundHost && !disposed) await reconcileProject().catch(fail);
        fail(error); throw error;
      } finally { closeRequested = false; publish(); }
    })();
    return loggingOut.finally(() => { loggingOut = null; });
  }
  function dispose() {
    if (disposed) return;
    disposed = true; if (timer) clearInterval(timer); window.removeEventListener('focus', onFocus);
    for (const stop of stops.splice(0)) stop();
    clearBinding(); coordinator.dispose(); listeners.clear();
    state = { host: null, ready: false, busy: false, error: null, ownsWorkspace: false,
      acceptedWorkspace: false, writableWorkspace: false };
  }
  return { start, dispose, retry, retryRecovery, acknowledgeReady, dispatchIntent, requestClose, requestLogout, refreshCommitted,
    clearError() { localError = null; coordinator.clearError(); publish(); },
    /** Move a panel into its own native window. Guarded like every other
        ownership operation: the draft is flushed first and a stale shell is
        refused. */
    detachPanel: (panelId: string) => coordinator.detachPanel(panelId),
    returnToMain: () => coordinator.returnToMain(), getState: () => state,
    subscribe(listener: () => void) { listeners.add(listener); return () => { listeners.delete(listener); }; } };
}
export type NativeWorkspace = ReturnType<typeof createNativeWorkspace>;
