import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useNativeWorkspace } from './useNativeWorkspace';
import { runLogout } from '../lib/sessionCommands';

const mocks = vi.hoisted(() => ({ native: true, create: vi.fn(), close: vi.fn(), destroy: vi.fn(), register: vi.fn() }));
vi.mock('../lib/tauri', () => ({ isTauri: () => mocks.native }));
vi.mock('../lib/nativeWorkspace', () => ({ createNativeWorkspace: mocks.create }));
vi.mock('../lib/editorCommands', () => ({ registerEditorIntentDispatcher: mocks.register }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ onCloseRequested: mocks.close, destroy: mocks.destroy }) }));
vi.mock('../components/workspace/editorToolPanels', () => ({ editorToolIds: ['tm', 'qa', 'glossary', 'mt', 'notes', 'chat'], editorToolPanelId: (id: string) => `housecat.tool.${id}` }));
function runtime() {
  let state = { host: null, ready: false, busy: false, error: null as string | null, ownsWorkspace: false };
  const listeners = new Set<() => void>();
  return { start: vi.fn(async () => {}), retry: vi.fn(async () => {}), dispose: vi.fn(), acknowledgeReady: vi.fn(async () => {}), returnToMain: vi.fn(async () => {}), requestClose: vi.fn(async () => {}), requestLogout: vi.fn(async (_finish: () => void) => {}), dispatchIntent: vi.fn(async () => {}),
    getState: () => state, subscribe: (listener: () => void) => { listeners.add(listener); return () => listeners.delete(listener); },
    clearError: vi.fn(() => { state = { ...state, error: null }; for (const listener of listeners) listener(); }),
    publish(error: string) { state = { ...state, error }; for (const listener of listeners) listener(); } };
}
beforeEach(() => { vi.clearAllMocks(); mocks.native = true; mocks.create.mockImplementation(runtime); mocks.close.mockResolvedValue(vi.fn()); mocks.register.mockReturnValue(vi.fn()); });
afterEach(cleanup);
it('dismisses an error without recreating the runtime or retrying hydration', async () => {
  const active = runtime(); mocks.create.mockReturnValue(active);
  const hook = renderHook(() => useNativeWorkspace(true)); await act(async () => {});
  act(() => active.publish('Request failed')); expect(hook.result.current.state.error).toBe('Request failed');
  act(() => hook.result.current.clearError()); expect(hook.result.current.state.error).toBeNull();
  expect(active.clearError).toHaveBeenCalledOnce(); expect(active.retry).not.toHaveBeenCalled();
  expect(hook.result.current.runtime).toBe(active); expect(mocks.create).toHaveBeenCalledOnce();
  const dismiss = hook.result.current.clearError; hook.unmount(); dismiss(); expect(active.clearError).toHaveBeenCalledOnce();
});
it('retries hydration and signals a new render before readiness acknowledgement', async () => {
  const active = runtime(); mocks.create.mockReturnValue(active);
  const hook = renderHook(() => useNativeWorkspace(true)); await act(async () => {});
  active.retry.mockRejectedValueOnce(Error('Still unavailable'));
  await act(async () => { await hook.result.current.retry(); });
  expect(hook.result.current.state.error).toBe('Still unavailable'); expect(hook.result.current.readinessRevision).toBe(0);
  await act(async () => { await hook.result.current.retry(); });
  expect(hook.result.current.state.error).toBeNull(); expect(hook.result.current.readinessRevision).toBe(1);
  expect(active.acknowledgeReady).not.toHaveBeenCalled();
  await act(async () => { await hook.result.current.acknowledgeReady(); }); expect(active.acknowledgeReady).toHaveBeenCalledOnce();
});
it('creates no native runtime in browser or before app setup is enabled', () => {
  mocks.native = false; const hook = renderHook(() => useNativeWorkspace(true));
  expect(hook.result.current.native).toBe(false); expect(mocks.create).not.toHaveBeenCalled(); hook.unmount();
  mocks.native = true; renderHook(() => useNativeWorkspace(false)); expect(mocks.create).not.toHaveBeenCalled();
});
it('installs close protection before starting and reports close errors after preventing default synchronously', async () => {
  const active = runtime(); mocks.create.mockReturnValue(active);
  let stopListening!: (stop: () => void) => void;
  mocks.close.mockImplementation(() => new Promise(resolve => { stopListening = resolve; }));
  const hook = renderHook(() => useNativeWorkspace(true));
  expect(active.start).not.toHaveBeenCalled();
  await act(async () => { stopListening(vi.fn()); }); expect(active.start).toHaveBeenCalledOnce();
  const preventDefault = vi.fn();
  active.requestClose.mockImplementation(async () => { expect(preventDefault).toHaveBeenCalledOnce(); throw Error('Draft could not save'); });
  await act(async () => { mocks.close.mock.calls[0]![0]({ preventDefault }); });
  expect(hook.result.current.state.error).toBe('Draft could not save');
  expect(mocks.register).toHaveBeenCalledWith(active.dispatchIntent);
  const options = mocks.create.mock.calls[0]![0];
  expect(options.panelIds).toContain('housecat.workspace'); expect(options.panelIds).toContain('housecat.tool.chat');
  await options.destroyWindow(); expect(mocks.destroy).toHaveBeenCalledOnce();
});
it('cleans late StrictMode listeners and ignores callbacks from disposed runtimes', async () => {
  const registrations: Array<(stop: () => void) => void> = []; const stops = [vi.fn(), vi.fn()];
  mocks.close.mockImplementation(() => new Promise(resolve => registrations.push(resolve)));
  const hook = renderHook(() => useNativeWorkspace(true), { reactStrictMode: true });
  expect(mocks.create).toHaveBeenCalledTimes(2);
  const old = mocks.create.mock.results[0]!.value as ReturnType<typeof runtime>;
  const current = mocks.create.mock.results[1]!.value as ReturnType<typeof runtime>;
  expect(old.dispose).toHaveBeenCalledOnce();
  await act(async () => { registrations[0]!(stops[0]!); registrations[1]!(stops[1]!); });
  expect(stops[0]).toHaveBeenCalledOnce(); expect(old.start).not.toHaveBeenCalled(); expect(current.start).toHaveBeenCalledOnce();
  act(() => { old.publish('stale'); }); expect(hook.result.current.state.error).toBeNull();
  const preventDefault = vi.fn(); mocks.close.mock.calls[0]![0]({ preventDefault }); expect(preventDefault).not.toHaveBeenCalled();
  hook.unmount(); expect(stops[1]).toHaveBeenCalledOnce(); expect(current.dispose).toHaveBeenCalledOnce();
});
it('surfaces start failure and captures the latest docking layout without recreating runtime', async () => {
  const active = runtime(); active.start.mockRejectedValue(Error('Could not connect host')); mocks.create.mockReturnValue(active);
  const hook = renderHook(() => useNativeWorkspace(true));
  await waitFor(() => expect(hook.result.current.state.error).toBe('Could not connect host'));
  const layout = { version: 1 as const, root: null, floating: [] };
  act(() => hook.result.current.onLayoutChange(layout));
  expect(JSON.parse(mocks.create.mock.calls[0]![0].captureLayout())).toEqual(layout);
  expect(mocks.create).toHaveBeenCalledOnce();
});
it('surfaces readiness and return failures and ignores late readiness failures after disposal', async () => {
  const active = runtime(); mocks.create.mockReturnValue(active);
  const hook = renderHook(({ enabled }) => useNativeWorkspace(enabled), { initialProps: { enabled: true } });
  await act(async () => {});
  active.acknowledgeReady.mockRejectedValueOnce(Error('Hydration failed'));
  await act(async () => { await hook.result.current.acknowledgeReady(); });
  expect(hook.result.current.state.error).toBe('Hydration failed');
  active.returnToMain.mockRejectedValueOnce(Error('Return failed'));
  await act(async () => { await hook.result.current.returnToMain(); });
  expect(hook.result.current.state.error).toBe('Return failed');
  let reject!: (error: Error) => void;
  active.acknowledgeReady.mockImplementation(() => new Promise((_resolve, fail) => { reject = fail; }));
  const pending = hook.result.current.acknowledgeReady();
  hook.rerender({ enabled: false });
  await act(async () => { reject(Error('Late')); await pending; });
  expect(hook.result.current.state.error).toBeNull();
});

it('installs the runtime logout boundary before exposing commands', async () => {
  const active = runtime(); active.requestLogout.mockRejectedValue(new Error('children remain')); mocks.create.mockReturnValue(active);
  const hook = renderHook(() => useNativeWorkspace(true)); await act(async () => {});
  await expect(runLogout()).rejects.toThrow('children remain');
  expect(active.requestLogout).toHaveBeenCalledOnce(); hook.unmount();
});
