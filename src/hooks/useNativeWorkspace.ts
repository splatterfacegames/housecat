import { useCallback, useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { DockLayout } from '@jethac/tools-frontend-stack/ui';
import { createNativeWorkspace, type NativeWorkspace, type NativeWorkspaceState } from '../lib/nativeWorkspace';
import { registerEditorIntentDispatcher } from '../lib/editorCommands';
import { registerLogoutDispatcher } from '../lib/sessionCommands';
import { registerWindowCommands } from '../lib/windowCommands';
import { isTauri } from '../lib/tauri';
import { editorToolIds, editorToolPanelId } from '../components/workspace/editorToolPanels';

const panelIds = ['housecat.navigation', 'housecat.workspace', ...editorToolIds.map(editorToolPanelId)];
const emptyState: NativeWorkspaceState = {
  host: null,
  ready: false,
  busy: false,
  error: null,
  ownsWorkspace: false,
  acceptedWorkspace: false,
  writableWorkspace: false,
};

/** Native lifecycle only; the rendered workspace explicitly acknowledges readiness. */
export function useNativeWorkspace(enabled: boolean) {
  const native = isTauri();
  const layoutRef = useRef<DockLayout | null>(null);
  const captureLayout = useCallback(() => layoutRef.current ? JSON.stringify(layoutRef.current) : '', []);
  const onLayoutChange = useCallback((layout: DockLayout) => { layoutRef.current = layout; }, []);
  const [runtime, setRuntime] = useState<NativeWorkspace | null>(null);
  const activeRuntime = useRef<NativeWorkspace | null>(null);
  const [state, setState] = useState<NativeWorkspaceState>(emptyState);
  const [readinessRevision, setReadinessRevision] = useState(0);
  const run = useCallback(async (operation: 'acknowledgeReady' | 'returnToMain') => {
    if (!runtime || activeRuntime.current !== runtime) return;
    try { await runtime[operation](); }
    catch (error) {
      if (activeRuntime.current === runtime) setState(previous => ({ ...previous, error: error instanceof Error ? error.message : String(error) }));
    }
  }, [runtime]);
  const acknowledgeReady = useCallback(() => run('acknowledgeReady'), [run]);
  const returnToMain = useCallback(() => run('returnToMain'), [run]);
  const detachPanel = useCallback(async (panelId: string) => {
    if (!runtime || activeRuntime.current !== runtime) return;
    try { await runtime.detachPanel(panelId); }
    catch (error) {
      if (activeRuntime.current === runtime) {
        setState(previous => ({ ...previous, error: error instanceof Error ? error.message : String(error) }));
      }
    }
  }, [runtime]);
  const clearError = useCallback(() => {
    if (!runtime || activeRuntime.current !== runtime) return;
    runtime.clearError();
    setState(runtime.getState());
  }, [runtime]);
  const retry = useCallback(async () => {
    if (!runtime || activeRuntime.current !== runtime) return;
    try {
      await runtime.retry();
      if (activeRuntime.current !== runtime) return;
      setState(runtime.getState());
      // The parent acknowledges in an effect after this recovered state is rendered.
      setReadinessRevision(revision => revision + 1);
    } catch (error) {
      if (activeRuntime.current === runtime) setState(previous => ({ ...previous, error: error instanceof Error ? error.message : String(error) }));
    }
  }, [runtime]);
  const retryRecovery = useCallback(async () => {
    if (!runtime || activeRuntime.current !== runtime) return;
    try { await runtime.retryRecovery(); }
    catch {
      // Batch recovery publishes its own persistent blocked reason. Keep it
      // distinct from the native connection error surface.
    } finally {
      if (activeRuntime.current === runtime) setState(runtime.getState());
    }
  }, [runtime]);

  useEffect(() => {
    if (!native || !enabled) { setRuntime(null); setState(emptyState); return; }
    let active = true;
    let workspace: NativeWorkspace | null = null;
    let stopClose: (() => void) | undefined;
    let stopState: (() => void) | undefined;
    let stopDispatch: (() => void) | undefined;
    let stopLogout: (() => void) | undefined;
    let stopDetach: (() => void) | undefined;
    const fail = (error: unknown) => {
      if (active) setState(previous => ({ ...previous, error: error instanceof Error ? error.message : String(error) }));
    };
    setState(emptyState);
    try {
      const nativeWindow = getCurrentWindow();
      const current = createNativeWorkspace({ panelIds, captureLayout, destroyWindow: () => nativeWindow.destroy() });
      workspace = current;
      activeRuntime.current = current;
      setRuntime(current);
      stopState = current.subscribe(() => { if (active) setState(current.getState()); });
      stopDispatch = registerEditorIntentDispatcher(current.dispatchIntent);
      stopLogout = registerLogoutDispatcher(current.requestLogout);
      stopDetach = registerWindowCommands({
        getHost: () => current.getState().host,
        isReady: () => current.getState().ready,
        isBusy: () => current.getState().busy,
      });
      setState(current.getState());
      void (async () => {
        const stop = await nativeWindow.onCloseRequested(event => {
          if (!active) return;
          // Tauri checks this synchronously when the callback returns.
          event.preventDefault();
          void (async () => { await current.requestClose(); })().catch(fail);
        });
        if (!active) { stop(); return; }
        stopClose = stop;
        await current.start();
      })().catch(fail);
    } catch (error) { fail(error); }
    return () => {
      active = false;
      if (activeRuntime.current === workspace) activeRuntime.current = null;
      stopClose?.(); stopState?.(); stopDispatch?.(); stopLogout?.(); stopDetach?.(); workspace?.dispose();
    };
  }, [native, enabled, captureLayout]);

  return { native, runtime: native && enabled ? runtime : null, state: native && enabled ? state : emptyState,
    captureLayout, onLayoutChange, layoutRef, acknowledgeReady, returnToMain, detachPanel, clearError, retry,
    retryRecovery, readinessRevision };
}
