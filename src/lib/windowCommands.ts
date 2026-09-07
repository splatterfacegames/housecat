import { isTauri } from './tauri';

type DetachDispatcher = (panelId: string) => Promise<void>;

let active: { dispatch: DetachDispatcher } | null = null;

/**
 * Register the live native workspace as the thing that detaches panels.
 *
 * Same shape as the editor-intent and logout dispatchers: the action catalog
 * is built without knowing whether a native host exists, and the host installs
 * itself here while it is running.
 */
export function registerDetachDispatcher(dispatch: DetachDispatcher): () => void {
  const registration = { dispatch };
  active = registration;
  return () => {
    if (active === registration) active = null;
  };
}

/**
 * Move a panel into its own native window.
 *
 * The dock's own affordances for this are a drag and an overflow menu item,
 * neither of which is keyboard-reachable. Routing it through the action
 * catalog puts it where every other command lives.
 */
export async function runDetachPanel(panelId: string): Promise<void> {
  const registration = active;
  if (!registration) {
    throw new Error(
      isTauri()
        ? 'The workspace is still connecting; try again in a moment.'
        : 'Separate windows require the desktop application.'
    );
  }
  await registration.dispatch(panelId);
}

/** Whether a detach can be attempted at all. */
export const canDetachPanel = (): boolean => active !== null;
