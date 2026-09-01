import { beforeEach, expect, it } from 'vitest';
import { hasOwnedMtResult, useMtStore } from './mtStore';

const result = { translated_text: 'こんにちは', provider: 'deepl' };

beforeEach(() => {
  useMtStore.setState({
    currentResult: null,
    lastTranslatedSource: null,
    resultIdentity: null,
    resultOwned: false,
    resultOwnerToken: null,
    isTranslating: false,
    error: null,
    provider: 'deepl',
  });
});

it('shares one ownership guard for result insertion surfaces', () => {
  expect(hasOwnedMtResult(null, null, false)).toBe(false);
  expect(hasOwnedMtResult(result, 'request-a', false)).toBe(false);
  expect(hasOwnedMtResult(result, 'request-a', true)).toBe(true);
});

it('does not let an older panel release a newer result ownership claim', () => {
  const store = useMtStore.getState();
  store.setResult(result, 'Hello', 'request-a');
  store.setResultOwnership('request-a', true, 'panel-a');
  store.setResultOwnership('request-a', true, 'panel-b');
  store.setResultOwnership('request-a', false, 'panel-a');

  expect(useMtStore.getState().resultOwned).toBe(true);
  expect(useMtStore.getState().resultOwnerToken).toBe('panel-b');
});
