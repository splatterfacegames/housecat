import { expect, it } from 'vitest';
import { isComposing } from './composition';

type Probe = Parameters<typeof isComposing>[0];
const native = (props: Partial<KeyboardEvent>) => props as Probe;
const react = (props: Partial<KeyboardEvent>) => ({ nativeEvent: props }) as Probe;

it('reports composition from a native event', () => {
  expect(isComposing(native({ isComposing: true, keyCode: 229 }))).toBe(true);
  expect(isComposing(native({ isComposing: false, keyCode: 13 }))).toBe(false);
});

it('reads through a React synthetic event rather than its wrapper', () => {
  expect(isComposing(react({ isComposing: true, keyCode: 229 }))).toBe(true);
  expect(isComposing(react({ isComposing: false, keyCode: 13 }))).toBe(false);
});

it('treats the legacy 229 code as composition when isComposing is unset', () => {
  expect(isComposing(native({ isComposing: false, keyCode: 229 }))).toBe(true);
  expect(isComposing(react({ isComposing: false, keyCode: 229 }))).toBe(true);
});
