import { afterEach, expect, it } from 'vitest';
import { canEditEditor, canSaveEditor, registerEditorAuthority } from './editorAuthority';

afterEach(() => { delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__; });
it('refuses native writes before registration and after the native owner is disposed', () => {
  (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  expect(canEditEditor()).toBe(false); expect(canSaveEditor()).toBe(false);
  const stop = registerEditorAuthority({ canEdit: () => false, canSave: () => true });
  expect(canSaveEditor()).toBe(true); stop();
  expect(canEditEditor()).toBe(false); expect(canSaveEditor()).toBe(false);
});
it('retains standalone browser editing', () => {
  expect(canEditEditor()).toBe(true); expect(canSaveEditor()).toBe(true);
});
