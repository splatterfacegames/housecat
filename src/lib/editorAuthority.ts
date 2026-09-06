export interface EditorAuthority {
  canEdit(): boolean;
  canSave(): boolean;
}

let registration: { authority: EditorAuthority } | undefined;

/** Native runtimes supply live ownership checks; standalone editors stay usable. */
export function registerEditorAuthority(authority: EditorAuthority): () => void {
  const current = { authority };
  registration = current;
  return () => {
    if (registration === current) registration = undefined;
  };
}

export const canEditEditor = (): boolean => registration?.authority.canEdit() ?? true;
export const canSaveEditor = (): boolean => registration?.authority.canSave() ?? true;
