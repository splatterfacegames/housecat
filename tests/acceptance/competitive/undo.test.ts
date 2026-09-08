import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { segmentApi } from '../../../src/lib/api';
import { registerEditorAuthority } from '../../../src/lib/editorAuthority';
import { useEditorStore } from '../../../src/stores/editorStore';
import { useProjectStore } from '../../../src/stores/projectStore';
import type { Segment } from '../../../src/types';

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const segment = (id: string, target: string, status: Segment['status']): Segment => ({
  id, file_id: 'acceptance-file', project_id: 'acceptance-project', segment_number: 0,
  source: 'Shared source', target, status, locked: false, staged: false, match_info: null,
  metadata: { original_id: id, context_group: null, resname: null, max_length: null,
    size_unit: null, state_qualifier: null, properties: {} },
  notes: [], created_at: '', modified_at: '', modified_by: null, revision: 0,
  speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null,
});

let release: () => void;
let persisted: Map<string, Segment>;
let original: Segment[];
beforeEach(() => {
  release = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
  original = [segment('A', 'Donor', 'translated'), segment('B', 'Original B', 'reviewed'),
    segment('C', 'Original C', 'translated')];
  persisted = new Map(original.map(s => [s.id, structuredClone(s)]));
  useProjectStore.setState({ currentProject: { id: 'acceptance-project' } as never,
    currentFile: { id: 'acceptance-file', project_id: 'acceptance-project' } as never,
    files: [], isTransitioning: false });
  useEditorStore.setState({ segments: structuredClone(original), filteredSegments: structuredClone(original),
    currentSegment: original[0], editingTarget: 'Donor', isDirty: false, error: null,
    lastPropagation: null, selectionOwnerToken: 'acceptance-owner' });
  vi.spyOn(segmentApi, 'updateTarget').mockImplementation(async (id, target, status) => {
    const prior = persisted.get(id)!;
    const next = { ...prior, target, status: status ?? prior.status, revision: prior.revision + 1 };
    persisted.set(id, next);
    return structuredClone(next);
  });
});
afterEach(() => { release(); vi.restoreAllMocks(); });

it('restores distinct preexisting text and states after overwrite propagation and undo', async () => {
  const result = await useEditorStore.getState().propagateTranslation('A', ['B', 'C']);
  expect(result.count).toBe(2);
  expect(persisted.get('B')?.target).toBe('Donor');
  await useEditorStore.getState().undoLastPropagation(result);
  const fields = (s: Segment) => ({ id: s.id, target: s.target, status: s.status });
  // This is the original acceptance oracle. Baseline failure is deliberately visible.
  expect([...persisted.values()].map(fields)).toEqual(original.map(fields));
});

it('keeps store and mocked persistence aligned after one propagation write fails', async () => {
  vi.mocked(segmentApi.updateTarget).mockImplementationOnce(async () => { throw new Error('injected write failure B'); });
  const result = await useEditorStore.getState().propagateTranslation('A', ['B', 'C']);
  expect(result.targetSegmentIds).toEqual(['C']);
  expect(persisted.get('B')?.target).toBe('Original B');
  for (const current of useEditorStore.getState().segments) {
    expect({ target: current.target, status: current.status }).toEqual({
      target: persisted.get(current.id)?.target, status: persisted.get(current.id)?.status,
    });
  }
});
