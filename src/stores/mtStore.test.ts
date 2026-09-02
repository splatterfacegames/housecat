import { beforeEach, expect, it } from 'vitest';
import { hasOwnedMtResult, hasOwnedMtResultAtEvent, opaqueMtRequestIdentity, useMtStore, type MtResultOwner } from './mtStore';

const result = { translated_text: 'こんにちは', provider: 'deepl' };

beforeEach(() => {
  useMtStore.setState({
    currentResult: null,
    lastTranslatedSource: null,
    resultIdentity: null,
    resultOwned: false,
    resultOwnerToken: null,
    resultOwner: null,
    isTranslating: false,
    error: null,
    provider: 'deepl',
    configurationRevision: 0,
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

it('keeps configuration generations monotonic in shared state', () => {
  useMtStore.getState().bumpConfigurationRevision();
  expect(useMtStore.getState().configurationRevision).toBe(1);

  // A later panel observes the same generation rather than restarting at 0.
  useMtStore.getState().bumpConfigurationRevision();
  expect(useMtStore.getState().configurationRevision).toBe(2);
});

it('authorizes the global shortcut from an exact event snapshot, independent of layout ownership state', () => {
  const owner: MtResultOwner = {
    requestIdentity: opaqueMtRequestIdentity('request-a'),
    projectId: 'project-a', projectSourceLang: 'en', projectTargetLang: 'ja',
    fileId: 'file-a', segmentId: 'segment-a', segmentSource: 'Hello', segmentTarget: '',
    selectionGeneration: 3, selectionToken: 'selection-3', provider: 'deepl',
    configurationRevision: 2, glossaryIds: ['g1'], glossaryRevision: 4,
  };
  expect(hasOwnedMtResultAtEvent(result, 'request-a', false, owner, { ...owner })).toBe(true);
  expect(hasOwnedMtResultAtEvent(result, 'request-a', true, owner, { ...owner, segmentTarget: 'edited' })).toBe(false);
});

it('keeps request identity opaque in shared store ownership state', () => {
  const secretIdentity = JSON.stringify({ source: 'PRIVATE SOURCE', endpoint: 'http://private.invalid' });
  const owner: MtResultOwner = {
    requestIdentity: opaqueMtRequestIdentity(secretIdentity),
    projectId: 'p', projectSourceLang: 'en', projectTargetLang: 'ja', fileId: 'f', segmentId: 's',
    segmentSource: 'PRIVATE SOURCE', segmentTarget: '', selectionGeneration: 1, selectionToken: 'selection-1',
    provider: 'openai', configurationRevision: 1, glossaryIds: [], glossaryRevision: 0,
  };
  useMtStore.getState().setResult(result, 'PRIVATE SOURCE', secretIdentity, owner);
  expect(useMtStore.getState().resultOwner?.requestIdentity).toBe(opaqueMtRequestIdentity(secretIdentity));
  expect(useMtStore.getState().resultOwner?.requestIdentity).not.toContain('PRIVATE SOURCE');
  expect(useMtStore.getState().resultOwner?.requestIdentity).not.toContain('private.invalid');
});
