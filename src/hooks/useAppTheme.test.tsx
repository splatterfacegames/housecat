import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useAppTheme, setThemePreview } from './useAppTheme';
import { useSettingsStore } from '../stores/settingsStore';

let dark = false;
const listeners = new Set<() => void>();
function ThemeProbe() { return <output>{useAppTheme()}</output>; }
beforeEach(() => {
  dark = false;
  vi.stubGlobal('matchMedia', () => ({ get matches() { return dark; }, addEventListener: (_: string, fn: () => void) => listeners.add(fn), removeEventListener: (_: string, fn: () => void) => listeners.delete(fn) }));
});
afterEach(() => { cleanup(); setThemePreview(null); listeners.clear(); vi.unstubAllGlobals(); });
function osTheme(value: boolean) { act(() => { dark = value; for (const listener of listeners) listener(); }); }

it('retains an explicit preview when the saved system theme changes', () => {
  useSettingsStore.setState(state => ({ settings: { ...state.settings, theme: 'system' } }));
  render(<ThemeProbe />);
  act(() => setThemePreview('light'));
  osTheme(true);
  expect(screen.getByRole('status').textContent).toBe('light');
  act(() => setThemePreview(null));
  expect(screen.getByRole('status').textContent).toBe('dark');
});

it('follows OS changes during a system preview of a fixed saved theme', () => {
  useSettingsStore.setState(state => ({ settings: { ...state.settings, theme: 'dark' } }));
  render(<ThemeProbe />);
  act(() => setThemePreview('system'));
  expect(screen.getByRole('status').textContent).toBe('light');
  osTheme(true);
  expect(screen.getByRole('status').textContent).toBe('dark');
  osTheme(false);
  expect(screen.getByRole('status').textContent).toBe('light');
  act(() => setThemePreview(null));
  expect(screen.getByRole('status').textContent).toBe('dark');
});
