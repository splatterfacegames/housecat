import { useAuthStore } from '../stores/authStore';
import { useEditorStore } from '../stores/editorStore';
import { isTauri } from './tauri';

type LogoutDispatcher = (finishLogout: () => void) => Promise<void>;
let active: { dispatch: LogoutDispatcher } | null = null;
const currentDispatcher = () => active;
export function registerLogoutDispatcher(dispatch: LogoutDispatcher): () => void {
  const registration = { dispatch }; active = registration;
  return () => { if (active === registration) active = null; };
}
/** Native logout must release the live host before authentication disables its runtime. */
export async function runLogout(): Promise<void> {
  const finish = (expected: ReturnType<typeof currentDispatcher>) => () => {
    if (isTauri() && (!expected || currentDispatcher() !== expected)) throw new Error('Native logout session is unavailable');
    useAuthStore.getState().logout();
  };
  const registration = currentDispatcher();
  if (registration) return registration.dispatch(finish(registration));
  if (isTauri()) throw new Error('Native logout session is unavailable');
  if (!await useEditorStore.getState().saveSegment() || useEditorStore.getState().isDirty) throw new Error('Save the current draft before logging out');
  // A native runtime may have been installed while a browser save was pending.
  const afterSave = currentDispatcher();
  if (afterSave) return afterSave.dispatch(finish(afterSave));
  finish(null)();
}
