import type { SettingFieldDefinition, SettingValue, SettingsRegistration } from '@jethac/tools-frontend-stack/ui';
import { useSettingsStore } from '../stores/settingsStore';
import { setThemePreview } from '../hooks/useAppTheme';
import type { AppSettings } from '../types';

const defaults = useSettingsStore.getInitialState().settings;
type BooleanKey = { [K in keyof AppSettings]: AppSettings[K] extends boolean ? K : never }[keyof AppSettings];
type NumberKey = { [K in keyof AppSettings]: AppSettings[K] extends number ? K : never }[keyof AppSettings];
function boolean(id: BooleanKey, label: string): SettingFieldDefinition {
  return { id, label, type: 'boolean', defaultValue: defaults[id], scope: 'device' };
}
function number(id: NumberKey, label: string, min: number, max: number, step = 1): SettingFieldDefinition {
  return { id, label, type: 'number', defaultValue: defaults[id], min, max, step, scope: 'device' };
}
const fonts = [
  ['system-ui', 'System UI'], ["'Noto Sans', sans-serif", 'Noto Sans'],
  ["'Noto Sans JP', sans-serif", 'Noto Sans JP (Japanese)'], ["'Noto Sans KR', sans-serif", 'Noto Sans KR (Korean)'],
  ["'Noto Sans SC', sans-serif", 'Noto Sans SC (Chinese Simplified)'], ["'Noto Sans TC', sans-serif", 'Noto Sans TC (Chinese Traditional)'],
  ['Arial, sans-serif', 'Arial'], ["'Times New Roman', serif", 'Times New Roman'],
].map(([value, label]) => ({ value: value!, label: label! }));

export function previewSettingsTheme(theme: string) {
  if (theme === 'light' || theme === 'dark' || theme === 'system') setThemePreview(theme);
}

/** The store reports save failures in state rather than rejecting its promise. */
export async function persistHousecatSettings(values: Partial<AppSettings>) {
  if (useSettingsStore.getState().isLoading) throw new Error('Settings are busy. Please try again.');
  await useSettingsStore.getState().saveSettings(values);
  const error = useSettingsStore.getState().error;
  if (error) throw new Error(error);
}

export function createHousecatSettingsRegistration(): SettingsRegistration {
  const categories: SettingsRegistration['categories'] = [
    { id: 'general', label: 'General', fields: [
      { id: 'theme', label: 'Theme', type: 'enum', defaultValue: defaults.theme, scope: 'device', choices: ['light', 'dark', 'system'].map(value => ({ value, label: value[0]!.toUpperCase() + value.slice(1) })) },
      boolean('auto_save', 'Auto-save translations'),
      number('auto_save_interval', 'Auto-save interval (seconds)', 10, 300, 10),
    ] },
    { id: 'editor', label: 'Editor', fields: [
      number('font_size', 'Editor font size', 10, 24),
      { id: 'editor_font_family', label: 'Editor font', type: 'enum', defaultValue: defaults.editor_font_family, scope: 'device', choices: ['JetBrains Mono', 'Fira Code', 'SF Mono', 'Consolas', 'Monaco'].map(value => ({ value, label: value })) },
      boolean('show_source_preview', 'Show source preview'), boolean('show_target_preview', 'Show target preview'),
      boolean('go_to_next_untranslated_after_confirm', 'Go to next untranslated segment after confirm'),
      boolean('insert_source_on_empty', 'Insert source text when target is empty'),
      boolean('allow_translation_equal_source', 'Allow translation equal to source'),
    ] },
    { id: 'display', label: 'Display', fields: [
      boolean('show_whitespace', 'Show whitespace characters (spaces, tabs)'),
      boolean('show_non_breaking_spaces', 'Show non-breaking spaces'),
      boolean('show_paragraph_markers', 'Show paragraph markers'),
      boolean('show_bidi_chars', 'Show bidirectional control characters'),
      number('source_font_size', 'Source font size', 10, 24), number('target_font_size', 'Target font size', 10, 24),
      { id: 'source_font_family', label: 'Source font', type: 'enum', defaultValue: defaults.source_font_family, scope: 'device', choices: fonts },
      { id: 'target_font_family', label: 'Target font', type: 'enum', defaultValue: defaults.target_font_family, scope: 'device', choices: fonts },
    ] },
  ];
  const keys = categories.flatMap(category => category.fields.map(field => field.id as keyof AppSettings));
  return {
    appId: 'housecat', version: 1, categories,
    appearance: { fieldId: 'theme', onValueChange: previewSettingsTheme },
    preferenceAdapter: {
      async read() {
        const settings = useSettingsStore.getState().settings;
        return { values: Object.fromEntries(keys.map(key => [key, settings[key]])) as Record<string, SettingValue> };
      },
      async write(_appId, _version, values) {
        try {
          const patch = Object.fromEntries(keys.filter(key => key in values).map(key => [key, values[key]])) as Partial<AppSettings>;
          await persistHousecatSettings(patch);
          return { ok: true };
        } catch (cause) {
          return { ok: false, error: cause instanceof Error ? cause : new Error('Failed to save settings') };
        }
      },
    },
  };
}
