import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { runLogout, registerLogoutDispatcher } from './sessionCommands';
import { useEditorStore } from '../stores/editorStore';
import { useAuthStore } from '../stores/authStore';
const environment = vi.hoisted(() => ({ native: false }));
vi.mock('./tauri', () => ({ isTauri: () => environment.native }));
beforeEach(() => { environment.native = false; });
afterEach(() => vi.restoreAllMocks());
it('retains browser logout with a clean saved editor', async () => {
  vi.spyOn(useEditorStore.getState(), 'saveSegment').mockResolvedValue(true);
  useEditorStore.setState({ isDirty: false }); const logout = vi.spyOn(useAuthStore.getState(), 'logout').mockImplementation(() => {});
  await runLogout(); expect(logout).toHaveBeenCalledOnce();
});
it('blocks account logout when native preparation rejects even with a clean local editor', async () => {
  useEditorStore.setState({ isDirty: false }); const logout = vi.spyOn(useAuthStore.getState(), 'logout').mockImplementation(() => {});
  const remove = registerLogoutDispatcher(async () => { throw new Error('children remain'); });
  try { await expect(runLogout()).rejects.toThrow('children remain'); expect(logout).not.toHaveBeenCalled(); } finally { remove(); }
});
it('does not call browser logout after a failed save', async () => {
  vi.spyOn(useEditorStore.getState(), 'saveSegment').mockResolvedValue(false);
  const logout = vi.spyOn(useAuthStore.getState(), 'logout').mockImplementation(() => {});
  await expect(runLogout()).rejects.toThrow('draft'); expect(logout).not.toHaveBeenCalled();
});
it('refuses native logout when its lifecycle dispatcher is not registered', async () => {
  environment.native = true;
  const save = vi.spyOn(useEditorStore.getState(), 'saveSegment').mockResolvedValue(true);
  const logout = vi.spyOn(useAuthStore.getState(), 'logout').mockImplementation(() => {});
  await expect(runLogout()).rejects.toThrow('unavailable');
  expect(save).not.toHaveBeenCalled(); expect(logout).not.toHaveBeenCalled();
});
it('refuses fallback logout if a native runtime was removed while the save was pending', async () => {
  let finish!: (saved: boolean) => void;
  vi.spyOn(useEditorStore.getState(), 'saveSegment').mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const logout = vi.spyOn(useAuthStore.getState(), 'logout').mockImplementation(() => {});
  const pending = runLogout();
  environment.native = true; const remove = registerLogoutDispatcher(async finishLogout => finishLogout()); remove();
  finish(true); await expect(pending).rejects.toThrow('unavailable'); expect(logout).not.toHaveBeenCalled();
});
it('refuses a stale native completion after its dispatcher is removed during a pending flush', async () => {
  environment.native = true;
  let finish!: () => void; const saved = new Promise<void>(resolve => { finish = resolve; });
  const logout = vi.spyOn(useAuthStore.getState(), 'logout').mockImplementation(() => {});
  const remove = registerLogoutDispatcher(async finishLogout => { await saved; finishLogout(); });
  const pending = runLogout(); remove(); finish();
  await expect(pending).rejects.toThrow('unavailable'); expect(logout).not.toHaveBeenCalled();
});
