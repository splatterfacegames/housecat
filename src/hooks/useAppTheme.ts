import { useSyncExternalStore } from 'react';
import { useSettingsStore } from '../stores/settingsStore';
import type { Theme } from '../types';

let previewTheme: Theme | null = null;
const previewListeners = new Set<() => void>();

export function setThemePreview(theme: Theme | null) {
  previewTheme = theme;
  if (typeof document !== 'undefined') {
    const effective = currentTheme();
    document.documentElement.setAttribute('data-theme', effective);
    document.documentElement.classList.toggle('dark', effective === 'dark');
  }
  for (const listener of previewListeners) listener();
}

function subscribe(listener: () => void) {
  previewListeners.add(listener);
  const media = window.matchMedia?.('(prefers-color-scheme: dark)');
  media?.addEventListener('change', listener);
  const unsubscribe = useSettingsStore.subscribe(listener);
  return () => { previewListeners.delete(listener); media?.removeEventListener('change', listener); unsubscribe(); };
}

function currentTheme(): 'light' | 'dark' {
  const theme = previewTheme ?? useSettingsStore.getState().settings.theme;
  return theme === 'system' ? (window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : theme;
}

/** Both committed settings and temporary settings previews theme every surface. */
export function useAppTheme() {
  return useSyncExternalStore(subscribe, currentTheme, () => 'light' as const);
}
