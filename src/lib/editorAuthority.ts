import { createEditAuthority, type EditAuthority } from '@jethac/tools-frontend-stack/host';
import { isTauri } from './tauri';

export type EditorAuthority = EditAuthority;
const authority = createEditAuthority({ canEdit: () => !isTauri(), canSave: () => !isTauri() });
export const registerEditorAuthority = authority.register;
export const canEditEditor = authority.canEdit;
export const canSaveEditor = authority.canSave;
