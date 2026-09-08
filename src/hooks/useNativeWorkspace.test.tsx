import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { NativeWorkspaceState } from '../lib/nativeWorkspace';

const mocks = vi.hoisted(() => ({
  createNativeWorkspace: vi.fn(),
  isTauri: vi.fn(() => true),
  onCloseRequested: vi.fn(async () => () => {}),
  destroy: vi.fn(async () => {}),
  registerEditorIntentDispatcher: vi.fn(() => () => {}),
  registerLogoutDispatcher: vi.fn(() => () => {}),
  registerWindowCommands: vi.fn(() => () => {}),
}));

vi.mock('../lib/nativeWorkspace', () => ({ createNativeWorkspace: mocks.createNativeWorkspace }));
vi.mock('../lib/tauri', () => ({ isTauri: mocks.isTauri }));
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({ onCloseRequested: mocks.onCloseRequested, destroy: mocks.destroy }),
}));
vi.mock('../lib/editorCommands', () => ({ registerEditorIntentDispatcher: mocks.registerEditorIntentDispatcher }));
vi.mock('../lib/sessionCommands', () => ({ registerLogoutDispatcher: mocks.registerLogoutDispatcher }));
vi.mock('../lib/windowCommands', () => ({ registerWindowCommands: mocks.registerWindowCommands }));

import { useNativeWorkspace } from './useNativeWorkspace';

const readyState: NativeWorkspaceState = {
  host: null,
  ready: true,
  busy: false,
  error: null,
  ownsWorkspace: true,
  acceptedWorkspace: true,
  writableWorkspace: true,
};

function runtimeFixture() {
  let state = readyState;
  const runtime = {
    start: vi.fn(async () => {}),
    dispose: vi.fn(),
    subscribe: vi.fn(() => () => {}),
    getState: vi.fn(() => state),
    retry: vi.fn(async () => {}),
    retryRecovery: vi.fn(async () => {}),
    acknowledgeReady: vi.fn(async () => {}),
    returnToMain: vi.fn(async () => {}),
    detachPanel: vi.fn(async () => {}),
    clearError: vi.fn(),
    dispatchIntent: vi.fn(async () => {}),
    requestLogout: vi.fn(async () => {}),
    requestClose: vi.fn(async () => {}),
  };
  return { runtime, setState(next: NativeWorkspaceState) { state = next; } };
}

describe('useNativeWorkspace recovery boundary', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.isTauri.mockReturnValue(true);
  });

  it('keeps recovery failures separate from native connection errors', async () => {
    const fixture = runtimeFixture();
    fixture.runtime.retryRecovery.mockRejectedValue(new Error('stored operation is malformed'));
    fixture.runtime.retry.mockRejectedValue(new Error('native session unavailable'));
    mocks.createNativeWorkspace.mockReturnValue(fixture.runtime);
    const { result, unmount } = renderHook(() => useNativeWorkspace(true));
    await waitFor(() => expect(result.current.runtime).toBe(fixture.runtime));

    await act(async () => { await result.current.retryRecovery(); });
    expect(result.current.state.error).toBeNull();

    await act(async () => { await result.current.retry(); });
    expect(result.current.state.error).toBe('native session unavailable');
    unmount();
  });

  it('disposes the runtime and ignores a late recovery retry after unmount', async () => {
    const fixture = runtimeFixture();
    let reject!: (reason: unknown) => void;
    fixture.runtime.retryRecovery.mockImplementation(() => new Promise<void>((_resolve, fail) => { reject = fail; }));
    mocks.createNativeWorkspace.mockReturnValue(fixture.runtime);
    const { result, unmount } = renderHook(() => useNativeWorkspace(true));
    await waitFor(() => expect(result.current.runtime).toBe(fixture.runtime));

    let retry!: Promise<void>;
    act(() => { retry = result.current.retryRecovery(); });
    unmount();
    reject(new Error('late failure'));
    await act(async () => { await retry; });
    expect(fixture.runtime.dispose).toHaveBeenCalledOnce();
  });
});
