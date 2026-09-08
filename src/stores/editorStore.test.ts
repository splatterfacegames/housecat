import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createElement } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ToastProvider } from '../components/ui/Toast';
import { projectApi, segmentApi, SegmentRevisionConflict } from '../lib/api';
import { batchEditApi } from '../lib/batchEditApi';
import type { BatchEditReceipt, BatchSegmentEditRequest, SegmentChangeReceipt, UndoSegmentBatchRequest } from '../types/batchOperation';
import type { SegmentSnapshot } from '../types/operation';
import { settleEditorWrites, useEditorStore } from './editorStore';
import { useSettingsStore } from './settingsStore';
import { useProjectStore } from './projectStore';
import { useTmStore } from './tmStore';
import { TargetEditor } from '../components/editor/TargetEditor';
import type { Segment } from '../types';
import { registerEditorAuthority } from '../lib/editorAuthority';
import { createStoreNativeWorkspaceDomain } from '../lib/nativeWorkspace';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const seg = (id: string, target = ''): Segment => ({ id, file_id: 'f', project_id: 'p', segment_number: Number(id.slice(1)), source: `Source ${id}`, target, status: target ? 'translated' : 'draft', locked: false, staged: false, match_info: null, metadata: { original_id: null, context_group: null, resname: null, max_length: null, size_unit: null, state_qualifier: null, properties: {} }, notes: [], created_at: '', modified_at: '', modified_by: null, revision: 0, speaker_raw: null, speaker_id: null, speaker_source: null, phase_id: null, phase_source: null });
const toIdentityForTest = (segment: Segment) => ({ projectId: segment.project_id, fileId: segment.file_id, segmentId: segment.id });
const batchReceipts = new Map<string, BatchEditReceipt>();
const toSnapshot = (segment: Segment, revision = segment.revision): SegmentSnapshot => ({
  segment_id: segment.id,
  revision,
  target: segment.target,
  status: segment.status,
  locked: segment.locked,
  staged: segment.staged,
  notes: segment.notes,
  match_info: segment.match_info,
  voice: {
    speaker_raw: segment.speaker_raw,
    speaker_id: segment.speaker_id,
    speaker_source: segment.speaker_source,
    phase_id: segment.phase_id,
    phase_source: segment.phase_source,
  },
  modified_by: segment.modified_by,
});
const mergeSnapshotForTest = (segment: Segment, snapshot: SegmentSnapshot): Segment => ({
  ...segment,
  target: snapshot.target,
  status: snapshot.status,
  locked: snapshot.locked,
  staged: snapshot.staged,
  notes: snapshot.notes,
  match_info: snapshot.match_info,
  speaker_raw: snapshot.voice.speaker_raw,
  speaker_id: snapshot.voice.speaker_id,
  speaker_source: snapshot.voice.speaker_source,
  phase_id: snapshot.voice.phase_id,
  phase_source: snapshot.voice.phase_source,
  revision: snapshot.revision,
  modified_by: snapshot.modified_by,
});

const appliedBatchResponse = (request: BatchSegmentEditRequest, rows = useEditorStore.getState().segments) => {
  const changes: SegmentChangeReceipt[] = request.changes.map(change => {
    const row = rows.find(segment => segment.id === change.segment_id)!;
    const before = toSnapshot(row, change.expected_revision);
    const target = (change.patch.target as { set: string }).set;
    const status = (change.patch.status as { set: Segment['status'] }).set;
    const changed = before.target !== target || before.status !== status;
    return {
      segment_id: row.id,
      changed,
      before,
      after: changed
        ? { ...before, target, status, revision: before.revision + 1, modified_by: 'desktop:local' }
        : before,
    };
  });
  const receipt = { changes };
  batchReceipts.set(request.operation_id, receipt);
  return { operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: receipt } } } as const;
};

const appliedUndoResponse = (request: UndoSegmentBatchRequest) => {
  const original = batchReceipts.get(request.original_operation_id)!;
  const changes = original.changes.filter(change => change.changed).map(change => ({
    segment_id: change.segment_id,
    changed: true,
    before: change.after,
    after: {
      ...change.before,
      revision: change.after.revision + 1,
      modified_by: 'desktop:local',
    },
  }));
  return { operation_id: request.operation_id, outcome: { applied: { operation_id: request.operation_id, value: { changes } } } } as const;
};

describe('editor store', () => {
  let releaseAuthority: () => void;
  beforeEach(() => {
    releaseAuthority = registerEditorAuthority({ canEdit: () => true, canSave: () => true });
    useEditorStore.setState({ segments: [], filteredSegments: [], currentSegment: null, currentSegmentIndex: 0, editingTarget: '', isDirty: false, error: null, committedConflict: null, segmentContext: null, segmentContextRequest: null, selectionGeneration: 0, selectionToken: 'selection-0', selectionOwnerToken: 'selection-0', navigationHistory: [], navigationHistoryIndex: -1 });
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [], isTransitioning: false });
    useSettingsStore.setState({ settings: { ...useSettingsStore.getState().settings, go_to_next_untranslated_after_confirm: true } });
    vi.restoreAllMocks();
    batchReceipts.clear();
    useEditorStore.setState({ pendingPropagationOperation: null, pendingUndoOperation: null, lastPropagation: null });
    vi.spyOn(batchEditApi, 'applySegmentBatch').mockImplementation(async request => appliedBatchResponse(request));
    vi.spyOn(batchEditApi, 'undoSegmentBatch').mockImplementation(async request => appliedUndoResponse(request));
    invoke.mockReset();
    invoke.mockImplementation((command: string) => {
      if (command === 'record_backend_failure') return Promise.resolve();
      return Promise.resolve();
    });
  });

  afterEach(() => {
    cleanup(); releaseAuthority();
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it('holds native handoff until a clean-buffer confirmation has committed', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'saved', isDirty: false });
    let acknowledge!: (value: Segment) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { acknowledge = resolve; }));
    const confirming = useEditorStore.getState().confirmSegment();
    let flushed = false;
    const flushing = createStoreNativeWorkspaceDomain().flushDraft().then(result => { flushed = result; });
    await Promise.resolve();
    expect(flushed).toBe(false);
    acknowledge({ ...segment, status: 'reviewed', revision: 1 });
    await Promise.all([confirming, flushing]);
    expect(flushed).toBe(true);
    expect(useEditorStore.getState().currentSegment?.revision).toBe(1);
  });

  it('refuses native handoff when the pending confirmation fails', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'saved', isDirty: false });
    let reject!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise((_, fail) => { reject = fail; }));
    const confirming = useEditorStore.getState().confirmSegment();
    const flushing = createStoreNativeWorkspaceDomain().flushDraft();
    reject(new Error('write failed'));
    await confirming;
    await expect(flushing).resolves.toBe(false);
  });

  it('advances queued saves only through their own acknowledged revisions', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'first', isDirty: true });
    let acknowledge!: (value: Segment) => void;
    const update = vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise(resolve => { acknowledge = resolve; }))
      .mockResolvedValueOnce({ ...segment, target: 'second', revision: 2 });
    const first = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('second');
    const second = useEditorStore.getState().saveSegment();
    acknowledge({ ...segment, target: 'first', revision: 1 });
    await Promise.all([first, second]);
    expect(update.mock.calls.map(call => call[4])).toEqual([0, 1]);
    expect(useEditorStore.getState()).toMatchObject({ isDirty: false, currentSegment: { target: 'second', revision: 2 } });
  });

  it('confirms the acknowledged draft revision and carries the confirmation revision forward', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ ...segment, target: 'draft', revision: 1 });
    const confirm = vi.spyOn(segmentApi, 'confirm').mockResolvedValue({ ...segment, target: 'draft', status: 'reviewed', revision: 2 });
    await useEditorStore.getState().confirmSegment();
    expect(confirm).toHaveBeenCalledWith('s1', { notification: 'interactive' }, 1);
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'draft', status: 'reviewed', revision: 2 });
  });

  it('preserves the draft and selection when confirmation conflicts with an external edit', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, segments: [segment], filteredSegments: [segment], editingTarget: 'saved', isDirty: false });
    vi.spyOn(segmentApi, 'confirm').mockRejectedValue(new SegmentRevisionConflict());
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'saved', currentSegment: segment });
    expect(useEditorStore.getState().committedConflict).toBeTruthy();
  });

  it('refuses direct draft edits and saves when another native window owns the editor', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, editingTarget: 'draft', isDirty: true });
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    const release = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      useEditorStore.getState().setEditingTarget('stale keystroke');
      useEditorStore.getState().copySourceToTarget();
      useEditorStore.getState().insertMatch('stale match');
      expect(useEditorStore.getState().editingTarget).toBe('draft');
      await expect(useEditorStore.getState().saveSegment()).resolves.toBe(false);
      expect(update).not.toHaveBeenCalled();
    } finally { release(); }
  });

  it('allows the frozen owner to flush its existing draft without accepting new edits', async () => {
    const segment = seg('s1', 'saved');
    useEditorStore.setState({ currentSegment: segment, editingTarget: 'draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    const release = registerEditorAuthority({ canEdit: () => false, canSave: () => true });
    try {
      useEditorStore.getState().setEditingTarget('late keystroke');
      await expect(useEditorStore.getState().saveSegment()).resolves.toBe(true);
      expect(segmentApi.updateTarget).toHaveBeenCalledWith('s1', 'draft', 'draft', { notification: 'interactive' }, 0);
    } finally { release(); }
  });

  it('navigates to the next and previous segment', async () => {
    const segments = [seg('s1'), seg('s2'), seg('s3')];
    useEditorStore.setState({ segments, filteredSegments: segments, currentSegment: segments[0]! });
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: segments[1]! });
    await useEditorStore.getState().nextSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    await useEditorStore.getState().previousSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
  });

  it('does not apply a stale select index after a dirty-save filter replacement', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, currentSegmentIndex: 0, editingTarget: 'edited', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: second });

    const selecting = useEditorStore.getState().selectSegment(1);
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveSave();
    await selecting;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().filteredSegments.map(s => s.id)).toEqual(['s1']);
  });

  it('does not apply a stale select index when an aggregate replaces the list without a generation change', async () => {
    const first = seg('s1', 'one');
    const requested = seg('s2', 'two');
    const replacement = seg('s3', 'three');
    useEditorStore.setState({
      segments: [first, requested, replacement], filteredSegments: [first, requested, replacement],
      currentSegment: first, currentSegmentIndex: 0, editingTarget: 'edited', isDirty: true,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: first });

    const selecting = useEditorStore.getState().selectSegment(1);
    await Promise.resolve();
    // An aggregate publisher may replace rows without changing the filter
    // generation. The requested composite is now absent and index 1 is C.
    useEditorStore.setState({
      filteredSegments: [first, replacement],
    });
    resolveSave();
    await selecting;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
  });

  it('does not navigate history to a row removed while the draft save waits', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: second,
      currentSegmentIndex: 1, editingTarget: 'edited', isDirty: true,
      navigationHistory: [toIdentityForTest(first), toIdentityForTest(second)], navigationHistoryIndex: -1,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const navigating = useEditorStore.getState().historyBack();
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s2');
    resolveSave();
    await navigating;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().navigationHistoryIndex).toBe(-1);
  });

  it('does not navigate to a bookmark removed while the draft save waits', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: first,
      currentSegmentIndex: 0, editingTarget: 'edited', isDirty: true,
      bookmarkedSegments: new Set(['p\u0000f\u0000s2']),
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const navigating = useEditorStore.getState().nextBookmark();
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveSave();
    await navigating;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
  });

  it('confirms and advances to the next untranslated segment when configured', async () => {
    const first = seg('s1', 'Bonjour'); const translated = seg('s2', 'Salut'); const untranslated = seg('s3');
    useEditorStore.setState({ segments: [first, translated, untranslated], filteredSegments: [first, translated, untranslated], currentSegment: first, editingTarget: 'Bonjour' });
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue(); vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: untranslated });
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s3');
  });

  it('confirms and advances to the immediate next segment when preference is disabled', async () => {
    const first = seg('s1', 'Bonjour'); const next = seg('s2', 'Salut'); const untranslated = seg('s3');
    useSettingsStore.setState({ settings: { ...useSettingsStore.getState().settings, go_to_next_untranslated_after_confirm: false } });
    useEditorStore.setState({ segments: [first, next, untranslated], filteredSegments: [first, next, untranslated], currentSegment: first, editingTarget: 'Bonjour' });
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue(); vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: next });
    await useEditorStore.getState().confirmSegment();
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
  });

  it('reconciles confirm status after the current segment is re-acquired', async () => {
    const segment = { ...seg('s1', 'v1'), status: 'translated' as const };
    const other = seg('s2', 'other');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment, other], filteredSegments: [segment, other], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveConfirm!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));

    const confirming = useEditorStore.getState().confirmSegment();
    useEditorStore.setState({ currentSegment: other, editingTarget: 'other', isDirty: false, selectionOwnerToken: 'selection-b' });
    useEditorStore.setState({ currentSegment: segment, currentSegmentIndex: 1, editingTarget: 'v1', isDirty: false, selectionOwnerToken: 'selection-a-again' });
    resolveConfirm();
    await confirming;

    expect(useEditorStore.getState().segments[0]?.status).toBe('reviewed');
    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's1', status: 'reviewed' });
  });

  it('does not auto-navigate when a confirm completes after A-B-A navigation', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: first,
      currentSegmentIndex: 0, editingTarget: 'one', isDirty: false,
    });
    let resolveConfirm!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: first });

    const confirming = useEditorStore.getState().confirmSegment();
    await useEditorStore.getState().selectSegment(1);
    await useEditorStore.getState().selectSegment(0);
    resolveConfirm();
    await confirming;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().currentSegment?.status).toBe('reviewed');
  });

  it('continues a dirty confirm when a filter retains the exact editor owner', async () => {
    const segment = seg('s1', 'v0');
    useEditorStore.setState({
      segments: [segment], filteredSegments: [segment], currentSegment: segment,
      currentSegmentIndex: 0, editingTarget: 'v1', isDirty: true,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue();
    const confirming = useEditorStore.getState().confirmSegment();
    await Promise.resolve();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveSave();
    await confirming;

    expect(useEditorStore.getState().currentSegment?.status).toBe('reviewed');
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
  });

  it('reconciles lock state after the current segment is re-acquired', async () => {
    const segment = seg('s1', 'v1');
    const other = seg('s2', 'other');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment, other], filteredSegments: [segment, other], currentSegment: segment, editingTarget: 'new draft', isDirty: true });
    let resolveLock!: () => void;
    vi.spyOn(segmentApi, 'lock').mockImplementation(() => new Promise(resolve => { resolveLock = resolve; }));

    const locking = useEditorStore.getState().lockSegment(true);
    useEditorStore.setState({ currentSegment: other, editingTarget: 'other', isDirty: false, selectionOwnerToken: 'selection-b' });
    useEditorStore.setState({ currentSegment: { ...segment, target: 'v1' }, editingTarget: 'new draft', isDirty: true, selectionOwnerToken: 'selection-a-again' });
    resolveLock();
    await locking;

    expect(useEditorStore.getState().segments[0]?.locked).toBe(true);
    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's1', locked: true, target: 'v1' });
    expect(useEditorStore.getState().editingTarget).toBe('new draft');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('updates target optimistically and inserts a match as dirty input', () => {
    useEditorStore.setState({ currentSegment: seg('s1'), editingTarget: '' });
    useEditorStore.getState().setEditingTarget('Draft');
    expect(useEditorStore.getState().isDirty).toBe(true);
    useEditorStore.getState().insertMatch('Bonjour');
    expect(useEditorStore.getState().editingTarget).toBe('Bonjour');
  });

  it('keeps selection while project statistics refresh is scheduled', async () => {
    vi.useFakeTimers();
    const segments = [seg('s1'), seg('s2')];
    useEditorStore.setState({ segments, filteredSegments: segments, currentSegment: segments[1]!, currentSegmentIndex: 1 });
    useEditorStore.getState().setEditingTarget('Deux');
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    const project = { id: 'p', name: 'P', source_lang: 'en', target_lang: 'fr', path: '/p', created_at: '', modified_at: '', stats: { total_segments: 2, translated_segments: 0, reviewed_segments: 0, approved_segments: 0, total_words: 2, translated_words: 0 }, settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 } };
    useProjectStore.setState({ currentProject: project, projects: [project] });
    const refresh = vi.spyOn(projectApi, 'getStats').mockResolvedValue({ ...project.stats, translated_segments: 1 });
    await useEditorStore.getState().saveSegment();
    await vi.advanceTimersByTimeAsync(400);
    expect(refresh).toHaveBeenCalledWith('p');
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().currentSegmentIndex).toBe(1);
    vi.useRealTimers();
  });

  it('keeps a successful selection when its silent context refresh fails', async () => {
    const segments = [seg('s1'), seg('s2')];
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      segmentContext: { current: segments[0]!, previous: segments[0]!, next: segments[0]! },
    });
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {}, configurable: true });
    invoke.mockImplementation((command: string) => {
      if (command === 'get_segment_with_context') {
        return Promise.reject(new Error('Context unavailable'));
      }
      if (command === 'record_backend_failure') return Promise.resolve();
      return Promise.resolve();
    });
    render(createElement(ToastProvider, null, createElement('div')));

    await useEditorStore.getState().selectSegment(1);

    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().error).toBeNull();
    await waitFor(() => {
      const recordBackendFailureCalls = invoke.mock.calls.filter(
        ([command]) => command === 'record_backend_failure'
      );
      expect(recordBackendFailureCalls).toHaveLength(1);
    });
    expect(useEditorStore.getState().segmentContext).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('rejects a late context response from the previously selected segment', async () => {
    const segments = [seg('s1'), seg('s2')];
    useProjectStore.setState({ currentProject: { id: 'p' } as never });
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      currentSegmentIndex: 0,
    });
    let resolveFirst!: (value: { current: Segment }) => void;
    let resolveSecond!: (value: { current: Segment }) => void;
    vi.spyOn(segmentApi, 'getWithContext')
      .mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise(resolve => { resolveSecond = resolve; }));

    const firstSelection = useEditorStore.getState().selectSegment(1);
    const secondSelection = useEditorStore.getState().selectSegment(0);
    resolveFirst({ current: segments[1]! });
    await firstSelection;
    expect(useEditorStore.getState().segmentContext).toBeNull();

    resolveSecond({ current: segments[0]! });
    await secondSelection;
    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().segmentContext?.current.id).toBe('s1');
  });

  it('does not restore a saved segment after a production filter replacement moves to B', async () => {
    const segments = [seg('s1', 'A'), seg('s2', 'B')];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      currentSegmentIndex: 0,
      editingTarget: 'A edited',
      isDirty: true,
      selectionGeneration: 1,
    });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const save = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s2');
    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    resolveSave();
    await save;

    expect(useEditorStore.getState().currentSegment?.id).toBe('s2');
    expect(useEditorStore.getState().editingTarget).toBe('B');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('invalidates TM results when the active project is torn down', () => {
    useTmStore.setState({
      currentMatches: [{ tu: { id: 'tu', target: 'stale' } } as never],
      matchRequest: { projectId: 'p', fileId: 'f', segmentId: 's1', selectionGeneration: 1, token: 'tm', status: 'ready' },
    });
    useProjectStore.getState().closeProject();
    expect(useTmStore.getState().currentMatches).toEqual([]);
    expect(useTmStore.getState().matchRequest).toBeNull();
    expect(useEditorStore.getState().currentSegment).toBeNull();
    expect(useEditorStore.getState().segmentContext).toBeNull();
  });

  it('advances selection identity and refreshes context on history navigation', async () => {
    const segments = [seg('same'), { ...seg('same'), file_id: 'file-b', source: 'Other' }];
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[1]!,
      currentSegmentIndex: 1,
      selectionGeneration: 9,
      navigationHistory: [0, 1],
      navigationHistoryIndex: -1,
      segmentContext: { current: segments[1]! },
    });
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    const getContext = vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: segments[0]! });

    await useEditorStore.getState().historyBack();

    expect(useEditorStore.getState().selectionGeneration).toBeGreaterThan(9);
    expect(useEditorStore.getState().segmentContext?.current.file_id).toBe('f');
    expect(getContext).toHaveBeenCalledTimes(1);
    expect(getContext).toHaveBeenCalledWith('same', expect.anything());
  });

  it('does not navigate history back when the dirty draft autosave fails', async () => {
    const first = seg('s1', 'first');
    const second = seg('s2', 'second');
    const context = { current: second };
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: second,
      currentSegmentIndex: 1, editingTarget: 'unsaved second', isDirty: true,
      navigationHistory: [toIdentityForTest(first), toIdentityForTest(second)], navigationHistoryIndex: -1,
      segmentContext: context as never,
    });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('save failed'));

    await useEditorStore.getState().historyBack();

    const state = useEditorStore.getState();
    expect(state.currentSegment?.id).toBe('s2');
    expect(state.editingTarget).toBe('unsaved second');
    expect(state.isDirty).toBe(true);
    expect(state.navigationHistoryIndex).toBe(-1);
    expect(state.segmentContext).toBe(context);
  });

  it('does not navigate history forward when the dirty draft autosave fails', async () => {
    const first = seg('s1', 'first');
    const second = seg('s2', 'second');
    useEditorStore.setState({
      segments: [first, second], filteredSegments: [first, second], currentSegment: first,
      currentSegmentIndex: 0, editingTarget: 'unsaved first', isDirty: true,
      navigationHistory: [toIdentityForTest(first), toIdentityForTest(second)], navigationHistoryIndex: 0,
    });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new Error('save failed'));

    await useEditorStore.getState().historyForward();

    const state = useEditorStore.getState();
    expect(state.currentSegment?.id).toBe('s1');
    expect(state.editingTarget).toBe('unsaved first');
    expect(state.isDirty).toBe(true);
    expect(state.navigationHistoryIndex).toBe(0);
  });

  it('truncates redo with the actual value when editing branches after undo', () => {
    const segment = seg('s1', '');
    useEditorStore.setState({
      currentSegment: segment,
      editingTarget: 'a',
      undoStack: [],
      redoStack: [],
    });

    useEditorStore.getState().pushHistory('a', 'ab');
    useEditorStore.getState().setEditingTarget('ab');
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().editingTarget).toBe('a');
    expect(useEditorStore.getState().canRedo()).toBe(true);

    // This is the first edit after undo. It must replace the redo branch,
    // even if the editor's de-duplication ref still contains "a".
    useEditorStore.getState().pushHistory('a', 'ac');
    useEditorStore.getState().setEditingTarget('ac');
    expect(useEditorStore.getState().redoStack).toHaveLength(0);
    expect(useEditorStore.getState().canRedo()).toBe(false);
    useEditorStore.getState().undo();
    useEditorStore.getState().redo();
    expect(useEditorStore.getState().editingTarget).toBe('ac');
  });

  it('TargetEditor pushes a real branch edit after undo instead of preserving stale redo', () => {
    const segment = seg('s1', '');
    useEditorStore.setState({
      currentSegment: segment, editingTarget: 'a', isDirty: true,
      undoStack: [], redoStack: [],
    });
    useProjectStore.setState({ currentProject: { id: 'p', source_lang: 'en', target_lang: 'fr', settings: { tm_ids: [], glossary_ids: [] } } as never, currentFile: null });
    const view = render(createElement(TargetEditor, { segment }));
    const textarea = view.container.querySelector('textarea')!;

    fireEvent.change(textarea, { target: { value: 'ab' } });
    useEditorStore.getState().undo();
    fireEvent.change(textarea, { target: { value: 'ac' } });

    const state = useEditorStore.getState();
    expect(state.undoStack.at(-1)?.newValue).toBe('ac');
    expect(state.redoStack).toHaveLength(0);
  });

  it('preserves a dirty draft when a filter retains the exact current segment', () => {
    const segments = [seg('s1', 'saved'), seg('s2', 'other')];
    useEditorStore.setState({
      segments,
      filteredSegments: segments,
      currentSegment: segments[0]!,
      currentSegmentIndex: 0,
      editingTarget: 'draft in s1',
      isDirty: true,
    });

    useEditorStore.getState().setSearchQuery('Source s1');

    expect(useEditorStore.getState().currentSegment?.id).toBe('s1');
    expect(useEditorStore.getState().editingTarget).toBe('draft in s1');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('does not repopulate segments when a project load resolves after teardown', async () => {
    const project = { id: 'p' } as never;
    useProjectStore.setState({ currentProject: project });
    let resolveList!: (value: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByProject').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const loading = useEditorStore.getState().loadProjectSegments('p');
    useProjectStore.getState().closeProject();
    resolveList([seg('late')]);
    await loading;

    expect(useEditorStore.getState().segments).toEqual([]);
    expect(useEditorStore.getState().currentSegment).toBeNull();
  });

  it('settles a failed context request and leaves TM lookup eligible with null context', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ currentSegment: segment, selectionGeneration: 4 });
    vi.spyOn(segmentApi, 'getWithContext').mockRejectedValue(new Error('context unavailable'));

    await useEditorStore.getState().refreshContext(segment, 4);

    expect(useEditorStore.getState().segmentContext).toBeNull();
    expect(useEditorStore.getState().segmentContextRequest?.status).toBe('failed');
  });

  it('rejects a direct file load without the matching active project and file', async () => {
    const list = vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([seg('late')]);
    useProjectStore.setState({ currentProject: null, currentFile: null });
    useEditorStore.setState({ currentSegment: seg('old'), editingTarget: 'old draft', isDirty: true });

    await useEditorStore.getState().loadSegments('file-a');

    expect(list).not.toHaveBeenCalled();
    expect(useEditorStore.getState().currentSegment).toBeNull();
    expect(useEditorStore.getState().editingTarget).toBe('');
  });

  it('rejects a late file-A load after the active file changes to B', async () => {
    const project = { id: 'p' } as never;
    useProjectStore.setState({ currentProject: project, currentFile: { id: 'file-a', project_id: 'p' } as never });
    let resolveList!: (value: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const loading = useEditorStore.getState().loadSegments('file-a');
    useProjectStore.setState({ currentFile: { id: 'file-b', project_id: 'p' } as never });
    resolveList([{ ...seg('s-a'), file_id: 'file-a' }]);
    await loading;

    expect(useEditorStore.getState().currentSegment).toBeNull();
    expect(useEditorStore.getState().segments).toEqual([]);
  });

  it('rejects file-load rows whose project or file identity is not requested', async () => {
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    vi.spyOn(segmentApi, 'listByFile').mockResolvedValue([{ ...seg('wrong'), project_id: 'other', file_id: 'other-file' }]);

    await useEditorStore.getState().loadSegments('f');

    expect(useEditorStore.getState().segments).toEqual([]);
    expect(useEditorStore.getState().filteredSegments).toEqual([]);
    expect(useEditorStore.getState().isLoading).toBe(false);
  });

  it('reconciles a durable save into canonical segments after leaving the selection', async () => {
    const segments = [seg('s1', 'saved A'), seg('s2', 'saved B')];
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments, filteredSegments: segments, currentSegment: segments[0]!, editingTarget: 'saved A draft', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s2');
    resolveSave();
    await saving;

    const afterSave = useEditorStore.getState();
    expect(afterSave.currentSegment?.id).toBe('s2');
    expect(afterSave.isDirty).toBe(false);
    expect(afterSave.segments.find(s => s.id === 's1')?.target).toBe('saved A draft');
    useEditorStore.getState().setSearchQuery('Source s1');
    expect(useEditorStore.getState().editingTarget).toBe('saved A draft');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('serializes overlapping same-segment saves so the newer intent wins', async () => {
    const segment = seg('s1', 'base');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveV1!: () => void;
    let resolveV2!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveV1 = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveV2 = () => resolve(null); }));

    const saveV1 = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('v2');
    const saveV2 = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(1);
    resolveV1();
    await Promise.resolve();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(2);
    resolveV2();
    await Promise.all([saveV1, saveV2]);

    expect(useEditorStore.getState().segments[0]?.target).toBe('v2');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('advances the persisted baseline while retaining a newer dirty draft', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s1');
    useEditorStore.getState().setEditingTarget('v2');
    resolveSave();
    await saving;
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);

    useEditorStore.getState().setEditingTarget('v0');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('does not let a stale save roll back a re-acquired segment baseline', async () => {
    const segment = seg('s1', 'v0');
    const other = seg('s2', 'other');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment, other], filteredSegments: [segment, other], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setSearchQuery('Source s2');
    useEditorStore.getState().setSearchQuery('Source s1');
    useEditorStore.setState({
      currentSegment: { ...segment, target: 'v2' },
      editingTarget: 'v2',
      isDirty: false,
    });
    resolveSave();
    await saving;

    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().filteredSegments[0]?.target).toBe('v1');
  });

  it('returns false for a superseded A to B to A selection invocation', async () => {
    const first = seg('s1');
    const second = seg('s2');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, currentSegmentIndex: 0 });
    const resolves: Array<(value: { current: Segment }) => void> = [];
    vi.spyOn(segmentApi, 'getWithContext').mockImplementation(() => new Promise(resolve => { resolves.push(resolve); }));
    const a = useEditorStore.getState().selectSegmentById('s1', { projectId: 'p', fileId: 'f' });
    const b = useEditorStore.getState().selectSegmentById('s2', { projectId: 'p', fileId: 'f' });
    const aAgain = useEditorStore.getState().selectSegmentById('s1', { projectId: 'p', fileId: 'f' });
    resolves[2]!({ current: first });
    resolves[1]!({ current: second });
    resolves[0]!({ current: first });
    await expect(a).resolves.toBe(false);
    await expect(b).resolves.toBe(false);
    await expect(aAgain).resolves.toBe(true);
  });

  it('serializes status after a save without reverting the newer target', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }))
      .mockResolvedValueOnce(null);
    const saving = useEditorStore.getState().saveSegment();
    const status = useEditorStore.getState().setSegmentStatus('s1', 'reviewed', { projectId: 'p', fileId: 'f' });
    resolveSave();
    await Promise.all([saving, status]);
    expect(segmentApi.updateTarget).toHaveBeenNthCalledWith(2, 's1', 'v1', 'reviewed');
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().currentSegment?.status).toBe('reviewed');
  });

  it('reconciles a dirty status target into the canonical and current baseline', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const updating = useEditorStore.getState().setSegmentStatus('s1', 'reviewed', { projectId: 'p', fileId: 'f' });
    useEditorStore.getState().setSearchQuery('Source s1');
    await updating;

    const state = useEditorStore.getState();
    expect(state.segments[0]).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.filteredSegments[0]).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.currentSegment).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.editingTarget).toBe('v1');
    expect(state.isDirty).toBe(false);
  });

  it('does not surface a failed status update after the dirty target changes', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let rejectStatus!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectStatus = reject; }));

    const updating = useEditorStore.getState().setSegmentStatus('s1', 'reviewed', { projectId: 'p', fileId: 'f' });
    useEditorStore.getState().setSearchQuery('Source s1');
    useEditorStore.getState().setEditingTarget('v2');
    await Promise.resolve();
    rejectStatus(new Error('old status failure'));
    await updating;

    expect(useEditorStore.getState().error).toBeNull();
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().segments[0]?.status).toBe('translated');
  });

  it('reconciles propagation into a clean current target baseline', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: '', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')).toMatchObject({ target: 'shared translation', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: 'shared translation', status: 'draft' });
    expect(state.editingTarget).toBe('shared translation');
    expect(state.isDirty).toBe(false);
  });

  it('propagates across files in project-wide scope using composite targets', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'file-a', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'file-b', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    expect(useEditorStore.getState().getIdenticalSegments('s1', { projectId: 'p', fileId: 'file-a' })).toEqual([target]);
    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(result.targetSegmentIds).toEqual(['s2']);
    expect(batchEditApi.applySegmentBatch).toHaveBeenCalledWith(expect.objectContaining({
      project_id: 'p',
      intent: expect.objectContaining({ source_segment_id: 's1', scope_file_id: null }),
      changes: [expect.objectContaining({
        segment_id: 's2',
        patch: { target: { set: 'shared translation' }, status: { set: 'draft' } },
      })],
    }));
  });

  it('keeps propagation file-scoped when a file is active', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'file-a', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'file-b', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'file-a', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    expect(useEditorStore.getState().getIdenticalSegments('s1', { projectId: 'p', fileId: 'file-a' })).toEqual([]);
    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(result.targetSegmentIds).toEqual([]);
    expect(segmentApi.updateTarget).not.toHaveBeenCalled();
  });

  it('batch propagates across files in project-wide scope', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'file-a', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'file-b', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const result = await useEditorStore.getState().batchPropagate();

    expect(result.propagated).toBe(1);
    expect(segmentApi.updateTarget).toHaveBeenCalledWith('s2', 'shared translation', 'draft', expect.anything());
  });

  it('reconciles confirm-all into a target selected mid-flight', async () => {
    const first = { ...seg('s1', 'one'), status: 'translated' as const };
    const second = { ...seg('s2', 'two'), status: 'translated' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'one', isDirty: false });
    let resolveFirst!: () => void;
    let resolveSecond!: () => void;
    vi.spyOn(segmentApi, 'confirm')
      .mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise(resolve => { resolveSecond = resolve; }));

    const confirming = useEditorStore.getState().confirmAllSegments();
    await Promise.resolve();
    resolveFirst();
    await Promise.resolve();
    useEditorStore.setState({ currentSegment: second, editingTarget: 'two', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolveSecond();
    await confirming;

    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's2', status: 'reviewed' });
  });

  it('reconciles clear-all into a target selected mid-flight', async () => {
    const first = seg('s1', 'one');
    const second = seg('s2', 'two');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: first, editingTarget: 'one', isDirty: false });
    let resolveFirst!: () => void;
    let resolveSecond!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveFirst = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSecond = () => resolve(null); }));

    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    resolveFirst();
    await Promise.resolve();
    useEditorStore.setState({ currentSegment: second, editingTarget: 'two', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolveSecond();
    await clearing;

    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's2', target: '' });
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('preserves a newer current draft while propagation advances its canonical baseline', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: 'new draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')?.target).toBe('shared translation');
    expect(state.currentSegment?.target).toBe('shared translation');
    expect(state.editingTarget).toBe('new draft');
    expect(state.isDirty).toBe(true);
  });

  it('reconciles propagation undo into canonical and current state', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', status: 'draft' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: target,
      editingTarget: 'shared translation', isDirty: false,
      lastPropagation: { projectId: 'p', fileId: 'f', sourceSegmentId: 's1', targetSegmentIds: ['s2'], translatedText: 'shared translation', count: 1, operationToken: 'propagation-undo-test', operationId: 'propagation-op' },
    });
    const before = toSnapshot({ ...target, target: '' });
    const after = toSnapshot(target, 1);
    batchReceipts.set('propagation-op', { changes: [{ segment_id: 's2', changed: true, before, after }] });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().undoLastPropagation();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')).toMatchObject({ target: '', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: '', status: 'draft' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
    expect(state.lastPropagation).toBeNull();
  });

  it('restores each propagated target exact target and status after undo and reload [L02 regression]', async () => {
    const donorA = { ...seg('s1', 'shared translation'), source: 'Repeated source', status: 'reviewed' as const, revision: 4 };
    const targetB = { ...seg('s2', 'B before propagation'), source: 'Repeated source', status: 'translated' as const, revision: 7, staged: true,
      notes: [{ id: 'nb', content: 'B note', author: null, created_at: '', note_type: 'instruction' as const }],
      speaker_raw: 'B speaker', speaker_source: 'parser' as const };
    const targetC = { ...seg('s3', 'C before propagation'), source: 'Repeated source', status: 'approved' as const, revision: 11,
      notes: [{ id: 'nc', content: 'C note', author: null, created_at: '', note_type: 'warning' as const }] };
    const before = new Map([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    const durable = new Map<string, Segment>([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    const editableSnapshot = (segment: Segment | undefined) => segment && ({
      id: segment.id,
      project_id: segment.project_id,
      file_id: segment.file_id,
      target: segment.target,
      status: segment.status,
      notes: segment.notes,
      staged: segment.staged,
      match_info: segment.match_info,
      speaker_raw: segment.speaker_raw,
      speaker_source: segment.speaker_source,
    });
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [donorA, targetB, targetC], filteredSegments: [donorA, targetB, targetC],
      currentSegment: donorA, editingTarget: donorA.target, isDirty: false, lastPropagation: null,
    });
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(async request => {
      const response = appliedBatchResponse(request, Array.from(durable.values()));
      for (const change of response.outcome.applied.value.changes) {
        durable.set(change.segment_id, mergeSnapshotForTest(durable.get(change.segment_id)!, change.after));
      }
      return response;
    });
    vi.mocked(batchEditApi.undoSegmentBatch).mockImplementation(async request => {
      const response = appliedUndoResponse(request);
      for (const change of response.outcome.applied.value.changes) {
        durable.set(change.segment_id, mergeSnapshotForTest(durable.get(change.segment_id)!, change.after));
      }
      return response;
    });
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(async () =>
      [donorA.id, targetB.id, targetC.id].map(id => ({ ...durable.get(id)! })));

    await useEditorStore.getState().propagateTranslation(donorA.id, [targetB.id, targetC.id]);
    await useEditorStore.getState().undoLastPropagation();
    await useEditorStore.getState().loadSegments('f');

    expect(editableSnapshot(durable.get(donorA.id))).toEqual(editableSnapshot(before.get(donorA.id)));
    expect(editableSnapshot(durable.get(targetB.id))).toEqual(editableSnapshot(before.get(targetB.id)));
    expect(editableSnapshot(durable.get(targetC.id))).toEqual(editableSnapshot(before.get(targetC.id)));
    expect(useEditorStore.getState().segments.map(editableSnapshot)).toEqual(
      [donorA.id, targetB.id, targetC.id].map(id => editableSnapshot(before.get(id))),
    );
  });

  it('conflicts atomically when a target is edited after propagation [L02 regression]', async () => {
    const donorA = { ...seg('s1', 'shared translation'), source: 'Repeated source', status: 'reviewed' as const, revision: 4 };
    const targetB = { ...seg('s2', 'B before propagation'), source: 'Repeated source', status: 'translated' as const, revision: 7 };
    const targetC = { ...seg('s3', 'C before propagation'), source: 'Repeated source', status: 'approved' as const, revision: 11 };
    const durable = new Map<string, Segment>([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [donorA, targetB, targetC], filteredSegments: [donorA, targetB, targetC],
      currentSegment: donorA, editingTarget: donorA.target, isDirty: false, lastPropagation: null,
    });
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(async request => {
      const response = appliedBatchResponse(request, Array.from(durable.values()));
      for (const change of response.outcome.applied.value.changes) {
        durable.set(change.segment_id, mergeSnapshotForTest(durable.get(change.segment_id)!, change.after));
      }
      return response;
    });
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(async () =>
      [donorA.id, targetB.id, targetC.id].map(id => ({ ...durable.get(id)! })));

    await useEditorStore.getState().propagateTranslation(donorA.id, [targetB.id, targetC.id]);
    const propagatedC = { ...durable.get(targetC.id)! };
    const externallyEditedB = {
      ...durable.get(targetB.id)!, target: 'B second edit', status: 'reviewed' as const,
      revision: durable.get(targetB.id)!.revision + 1,
    };
    durable.set(targetB.id, externallyEditedB);
    vi.mocked(batchEditApi.undoSegmentBatch).mockImplementation(async request => ({
      operation_id: request.operation_id,
      outcome: { conflict: { entity_ids: [targetB.id] } },
    }));

    await useEditorStore.getState().undoLastPropagation();
    const conflictError = useEditorStore.getState().error;
    await useEditorStore.getState().loadSegments('f');

    expect(durable.get(targetB.id)).toMatchObject(externallyEditedB);
    expect(durable.get(targetC.id)).toMatchObject(propagatedC);
    expect(useEditorStore.getState().lastPropagation).not.toBeNull();
    expect(conflictError).toContain('changed');
  });

  it('rolls back every propagation target when one database write fails [L02 regression]', async () => {
    const donorA = { ...seg('s1', 'shared translation'), source: 'Repeated source', status: 'reviewed' as const, revision: 4 };
    const targetB = { ...seg('s2', 'B before propagation'), source: 'Repeated source', status: 'translated' as const, revision: 7 };
    const targetC = { ...seg('s3', 'C before propagation'), source: 'Repeated source', status: 'approved' as const, revision: 11 };
    const before = new Map([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    const durable = new Map<string, Segment>([donorA, targetB, targetC].map(segment => [segment.id, { ...segment }]));
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [donorA, targetB, targetC], filteredSegments: [donorA, targetB, targetC],
      currentSegment: donorA, editingTarget: donorA.target, isDirty: false, lastPropagation: null,
    });
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(async request => ({
      operation_id: request.operation_id,
      outcome: { rejected: { code: 'database_write_failed', message: 'Atomic propagation rolled back after target C failed' } },
    }));
    vi.spyOn(segmentApi, 'listByFile').mockImplementation(async () =>
      [donorA.id, targetB.id, targetC.id].map(id => ({ ...durable.get(id)! })));

    const result = await useEditorStore.getState().propagateTranslation(donorA.id, [targetB.id, targetC.id]);
    await useEditorStore.getState().loadSegments('f');

    expect(result).toMatchObject({ count: 0, failed: 2 });
    expect(durable.get(targetB.id)).toMatchObject(before.get(targetB.id)!);
    expect(durable.get(targetC.id)).toMatchObject(before.get(targetC.id)!);
    expect(useEditorStore.getState().segments.find(segment => segment.id === targetB.id)).toMatchObject(before.get(targetB.id)!);
    expect(useEditorStore.getState().segments.find(segment => segment.id === targetC.id)).toMatchObject(before.get(targetC.id)!);
  });

  it('reconciles project-wide propagation undo to a cross-file target identity', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'fa', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'fb', source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: 'shared translation', isDirty: false,
    });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(useEditorStore.getState().lastPropagation?.targetIdentities).toEqual([
      { projectId: 'p', fileId: 'fb', segmentId: 's2' },
    ]);
    useEditorStore.setState({ currentSegment: { ...target, target: 'shared translation', status: 'draft' }, editingTarget: 'shared translation', isDirty: false });
    await useEditorStore.getState().undoLastPropagation();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.file_id === 'fb' && s.id === 's2')).toMatchObject({ target: '', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ file_id: 'fb', id: 's2', target: '' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
    expect(state.lastPropagation).toBeNull();
  });

  it('keeps project-wide Undo valid after selecting the target file', async () => {
    const source = { ...seg('s1', 'shared translation'), file_id: 'fa', source: 'Shared' };
    const target = { ...seg('s2'), file_id: 'fb', source: 'Shared' };
    const fileB = { id: 'fb', project_id: 'p', filename: 'b.po' } as never;
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [fileB] });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    useProjectStore.getState().selectFile(fileB);
    useEditorStore.setState({ segments: [target], filteredSegments: [target], currentSegment: { ...target, target: 'shared translation', status: 'draft' }, editingTarget: 'shared translation', isDirty: false });
    await useEditorStore.getState().undoLastPropagation();

    expect(useEditorStore.getState().segments[0]).toMatchObject({ file_id: 'fb', target: '' });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('suppresses late propagation errors after a selection replacement', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let rejectPropagation!: (error: Error) => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(() => new Promise((_, reject) => { rejectPropagation = reject; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    useEditorStore.getState().setSearchQuery('Source s2');
    rejectPropagation(new Error('late propagation failure'));
    await propagation;

    expect(useEditorStore.getState().error).toBeNull();
  });

  it('reconciles batch propagation into a clean current target', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: '', isDirty: false });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().batchPropagate();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')).toMatchObject({ target: 'shared translation', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: 'shared translation', status: 'draft' });
    expect(state.editingTarget).toBe('shared translation');
    expect(state.isDirty).toBe(false);
  });

  it('preserves a newer current draft during batch propagation', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: 'new draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().batchPropagate();

    const state = useEditorStore.getState();
    expect(state.segments.find(s => s.id === 's2')?.target).toBe('shared translation');
    expect(state.currentSegment?.target).toBe('shared translation');
    expect(state.editingTarget).toBe('new draft');
    expect(state.isDirty).toBe(true);
  });

  it('suppresses batch propagation errors after a selection replacement', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let rejectBatch!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectBatch = reject; }));

    const batch = useEditorStore.getState().batchPropagate();
    useEditorStore.getState().setSearchQuery('Source s2');
    await Promise.resolve();
    rejectBatch(new Error('late batch failure'));
    await batch;

    expect(useEditorStore.getState().error).toBeNull();
  });

  it('suppresses confirm-all errors after the project closes', async () => {
    const segment = seg('s1', 'translated');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'translated', isDirty: false });
    let rejectConfirm!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise((_, reject) => { rejectConfirm = reject; }));

    const confirming = useEditorStore.getState().confirmAllSegments();
    useProjectStore.getState().closeProject();
    await Promise.resolve();
    rejectConfirm(new Error('late confirm-all failure'));
    await confirming;

    expect(useEditorStore.getState().error).toBeNull();
    expect(useProjectStore.getState().currentProject).toBeNull();
  });

  it('does not overwrite a changed selection when propagation completes', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: '', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    const state = useEditorStore.getState();
    expect(state.segments.find(segment => segment.id === 's2')).toMatchObject({ target: 'shared translation' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: '' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
  });

  it('preserves a newer draft when propagation completes after target selection', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'shared translation', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: 'new draft', isDirty: true, selectionOwnerToken: 'selection-new' });
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    const state = useEditorStore.getState();
    expect(state.segments.find(segment => segment.id === 's2')?.target).toBe('shared translation');
    expect(state.currentSegment?.target).toBe('');
    expect(state.editingTarget).toBe('new draft');
    expect(state.isDirty).toBe(true);
  });

  it('updates a target selected during propagation undo to an empty clean baseline', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', status: 'draft' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: 'shared translation', isDirty: false,
      lastPropagation: { projectId: 'p', fileId: 'f', sourceSegmentId: 's1', targetSegmentIds: ['s2'], translatedText: 'shared translation', count: 1, operationToken: 'undo-selected-test', operationId: 'undo-selected-original' },
    });
    batchReceipts.set('undo-selected-original', { changes: [{
      segment_id: 's2', changed: true, before: toSnapshot({ ...target, target: '' }), after: toSnapshot(target, 1),
    }] });
    let resolveUndo!: (response: ReturnType<typeof appliedUndoResponse>) => void;
    vi.mocked(batchEditApi.undoSegmentBatch).mockImplementation(() => new Promise(resolve => { resolveUndo = resolve; }));

    const undo = useEditorStore.getState().undoLastPropagation();
    await vi.waitFor(() => expect(batchEditApi.undoSegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.undoSegmentBatch).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: 'shared translation', isDirty: false, selectionOwnerToken: 'selection-new' });
    resolveUndo(appliedUndoResponse(request));
    await undo;

    const state = useEditorStore.getState();
    expect(state.segments.find(segment => segment.id === 's2')).toMatchObject({ target: '' });
    expect(state.currentSegment).toMatchObject({ id: 's2', target: 'shared translation' });
    expect(state.editingTarget).toBe('shared translation');
    expect(state.isDirty).toBe(false);
  });

  it('does not let a later save be overwritten by a batch publisher', async () => {
    const source = { ...seg('s1', 'batch-old'), source: 'Shared' };
    const second = { ...seg('s2'), source: 'Shared' };
    const third = { ...seg('s3'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, second, third], filteredSegments: [source, second, third], currentSegment: source, editingTarget: 'batch-old', isDirty: false });
    let resolveSecond!: () => void;
    let resolveThird!: () => void;
    let resolveNewer!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSecond = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveThird = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveNewer = () => resolve(null); }));

    const batch = useEditorStore.getState().batchPropagate();
    await Promise.resolve();
    resolveSecond();
    await Promise.resolve();
    await Promise.resolve();
    useEditorStore.setState({ currentSegment: second, editingTarget: 'newer-save', isDirty: true, selectionOwnerToken: 'selection-new' });
    const newerSave = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(3);
    resolveNewer();
    await Promise.resolve();
    resolveThird();
    await Promise.all([batch, newerSave]);

    expect(useEditorStore.getState().segments.find(s => s.id === 's2')?.target).toBe('newer-save');
    expect(useEditorStore.getState().currentSegment?.target).toBe('newer-save');
    expect(useEditorStore.getState().editingTarget).toBe('newer-save');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('does not publish a batch failure after a newer same-key save intent', async () => {
    const source = { ...seg('s1', 'batch-old'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'batch-old', isDirty: false });
    let rejectBatch!: (error: Error) => void;
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise((_, reject) => { rejectBatch = reject; }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const batch = useEditorStore.getState().batchPropagate();
    await Promise.resolve();
    useEditorStore.setState({ currentSegment: target, editingTarget: 'newer-save', isDirty: true });
    const saving = useEditorStore.getState().saveSegment();
    rejectBatch(new Error('superseded batch failure'));
    await Promise.resolve();
    resolveSave();
    await Promise.all([batch, saving]);

    expect(useEditorStore.getState().error).toBeNull();
    expect(useEditorStore.getState().segments.find(s => s.id === 's2')?.target).toBe('newer-save');
  });

  it('reserves all propagation targets before a newer later-target save intent', async () => {
    const source = { ...seg('s1', 'aggregate-old'), source: 'Shared' };
    const firstTarget = { ...seg('s2'), source: 'Shared' };
    const laterTarget = { ...seg('s3'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, firstTarget, laterTarget], filteredSegments: [source, firstTarget, laterTarget], currentSegment: source, editingTarget: 'aggregate-old', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));
    const save = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue({ ...laterTarget, target: 'newer-save', revision: 2 });

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2', 's3']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: laterTarget, editingTarget: 'newer-save', isDirty: true });
    const saving = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(save).not.toHaveBeenCalled();
    resolvePropagation(appliedBatchResponse(request));
    await Promise.all([propagation, saving]);

    expect(save).toHaveBeenCalledWith('s3', 'newer-save', 'draft', { notification: 'interactive' }, 1);
    expect(useEditorStore.getState().segments.find(s => s.id === 's3')?.target).toBe('newer-save');
  });

  it('orders a pending donor save, one atomic batch, and a later target save', async () => {
    const source = { ...seg('s1', 'old donor'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared', revision: 0 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'saved donor', isDirty: true });
    let resolveDonorSave!: () => void;
    const update = vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise(resolve => { resolveDonorSave = () => resolve({ ...source, target: 'saved donor', revision: 5 }); }))
      .mockResolvedValueOnce({ ...target, target: 'later target draft', revision: 2 });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const donorSave = useEditorStore.getState().saveSegment();
    useEditorStore.setState({ currentSegment: target, editingTarget: '', isDirty: false, selectionOwnerToken: 'target-owner' });
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    useEditorStore.getState().setEditingTarget('later target draft');
    const targetSave = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
    expect(update).toHaveBeenCalledTimes(1);

    resolveDonorSave();
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0];
    expect(request).toMatchObject({
      intent: { source_expected_revision: 5 },
      changes: [{ expected_revision: 0, patch: { target: { set: 'saved donor' }, status: { set: 'draft' } } }],
    });
    expect(update).toHaveBeenCalledTimes(1);
    resolvePropagation(appliedBatchResponse(request));
    await Promise.all([donorSave, propagation, targetSave]);
    expect(update.mock.calls[1]?.[4]).toBe(1);
    expect(useEditorStore.getState()).toMatchObject({
      editingTarget: 'later target draft',
      isDirty: false,
      currentSegment: { id: 's2', target: 'later target draft', revision: 2 },
    });
  });

  it('cancels before dispatch when the donor draft changes behind a predecessor', async () => {
    const source = { ...seg('s1', 'old donor'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'saved donor', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise(resolve => {
      resolveSave = () => resolve({ ...source, target: 'saved donor', revision: 5 });
    }));

    const saving = useEditorStore.getState().saveSegment();
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    useEditorStore.getState().setEditingTarget('changed after propagation click');
    resolveSave();
    const result = await propagation;
    await saving;

    expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
    expect(result).toMatchObject({ count: 0, failed: 1 });
    expect(useEditorStore.getState().editingTarget).toBe('changed after propagation click');
  });

  it('merges the acknowledged batch baseline without replacing a draft edited while awaiting it', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: target, editingTarget: '', isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0];
    useEditorStore.getState().setEditingTarget('new draft while pending');
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    expect(useEditorStore.getState().segments[1]).toMatchObject({ target: 'shared translation', revision: 1 });
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'shared translation', revision: 1 });
    expect(useEditorStore.getState()).toMatchObject({ editingTarget: 'new draft while pending', isDirty: true });
  });

  it('retries an uncertain propagation with the exact durable operation ID', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatch)
      .mockRejectedValueOnce(new Error('transport timeout'))
      .mockImplementationOnce(async request => appliedBatchResponse(request));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const firstId = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0].operation_id;
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ uncertain: true });
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const secondId = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[1]![0].operation_id;

    expect(secondId).toBe(firstId);
    expect(useEditorStore.getState().lastPropagation?.operationId).toBe(firstId);
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
  });

  it('does not dispatch propagation without editor write authority', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const releaseDenied = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      await useEditorStore.getState().propagateTranslation('s1', ['s2']);
      expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
    } finally {
      releaseDenied();
    }
  });

  it('rechecks write authority after queued predecessors before dispatch', async () => {
    const source = { ...seg('s1', 'old donor'), source: 'Shared', revision: 4 };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: 'saved donor', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise(resolve => {
      resolveSave = () => resolve({ ...source, target: 'saved donor', revision: 5 });
    }));

    const saving = useEditorStore.getState().saveSegment();
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const releaseDenied = registerEditorAuthority({ canEdit: () => false, canSave: () => false });
    try {
      resolveSave();
      await Promise.all([saving, propagation]);
      expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
    } finally {
      releaseDenied();
    }
  });

  it('retries an uncertain undo with the exact durable operation ID', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatch)
      .mockRejectedValueOnce(new Error('transport timeout'))
      .mockImplementationOnce(async request => appliedUndoResponse(request));

    await useEditorStore.getState().undoLastPropagation(propagation);
    const firstId = vi.mocked(batchEditApi.undoSegmentBatch).mock.calls[0]![0].operation_id;
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ uncertain: true });
    await useEditorStore.getState().undoLastPropagation();
    const secondId = vi.mocked(batchEditApi.undoSegmentBatch).mock.calls[1]![0].operation_id;

    expect(secondId).toBe(firstId);
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('does not replay a queued duplicate undo after a deterministic rejection', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    let rejectUndo!: () => void;
    vi.mocked(batchEditApi.undoSegmentBatch).mockImplementation(request => new Promise(resolve => {
      rejectUndo = () => resolve({
        operation_id: request.operation_id,
        outcome: { rejected: { code: 'test', message: 'undo rejected' } },
      });
    }));

    const first = useEditorStore.getState().undoLastPropagation(propagation);
    const duplicate = useEditorStore.getState().undoLastPropagation(propagation);
    await vi.waitFor(() => expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledTimes(1));
    rejectUndo();
    await Promise.all([first, duplicate]);

    expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledTimes(1);
    expect(useEditorStore.getState().lastPropagation?.operationId).toBe(propagation.operationId);
  });

  it('blocks an overlapping undo while propagation outcome is unresolved', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    const olderPropagation = {
      projectId: 'p', fileId: 'f', sourceSegmentId: 'older-source', targetSegmentIds: ['s2'],
      targetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 's2' }],
      translatedText: 'older', count: 1, operationId: 'older-operation',
    };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({
      segments: [source, target], filteredSegments: [source, target], currentSegment: source,
      editingTarget: source.target, isDirty: false, lastPropagation: olderPropagation,
    });
    vi.mocked(batchEditApi.applySegmentBatch).mockRejectedValueOnce(new Error('transport timeout'));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await useEditorStore.getState().undoLastPropagation(olderPropagation);

    expect(batchEditApi.undoSegmentBatch).not.toHaveBeenCalled();
    expect(useEditorStore.getState().error).toContain('already pending');
    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ uncertain: true });
  });

  it('blocks overlapping propagation while an undo outcome is unresolved', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const propagation = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.applySegmentBatch).mockClear();
    vi.mocked(batchEditApi.undoSegmentBatch).mockRejectedValueOnce(new Error('transport timeout'));

    await useEditorStore.getState().undoLastPropagation(propagation);
    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
    expect(result).toMatchObject({ count: 0, failed: 1 });
    expect(useEditorStore.getState().error).toContain('already pending');
    expect(useEditorStore.getState().pendingUndoOperation).toMatchObject({ uncertain: true });
  });

  it('blocks native handoff after an uncertain durable propagation settles', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatch).mockRejectedValueOnce(new Error('transport timeout'));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(useEditorStore.getState().pendingPropagationOperation).toMatchObject({ uncertain: true });
    await expect(settleEditorWrites()).resolves.toBe(false);
  });

  it('does not dispatch a never-started duplicate after its project session detaches', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    let session = useProjectStore.getState().getProjectSessionToken();
    vi.spyOn(useProjectStore.getState(), 'getProjectSessionToken').mockImplementation(() => session);
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });

    const first = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const duplicate = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    session += 1;
    await Promise.all([first, duplicate]);

    expect(batchEditApi.applySegmentBatch).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
  });

  it('does not dispatch undo after its project session detaches', async () => {
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', revision: 1 };
    const session = useProjectStore.getState().getProjectSessionToken();
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({
      segments: [target], filteredSegments: [target], currentSegment: target, editingTarget: target.target,
      lastPropagation: {
        projectId: 'p', fileId: 'f', sourceSegmentId: 's1', targetSegmentIds: ['s2'],
        targetIdentities: [toIdentityForTest(target)], translatedText: target.target, count: 1,
        operationId: 'original-propagation', operationToken: 'toast', projectSessionToken: session,
        scopeFileId: null,
      },
    });

    const undo = useEditorStore.getState().undoLastPropagation();
    useProjectStore.setState({ currentProject: null });
    await undo;

    expect(batchEditApi.undoSegmentBatch).not.toHaveBeenCalled();
    expect(useEditorStore.getState().pendingUndoOperation).toBeNull();
  });

  it('does not publish a late rejection into a replacement project session', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    let finish!: () => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(request => new Promise(resolve => {
      finish = () => resolve({
        operation_id: request.operation_id,
        outcome: { rejected: { code: 'test', message: 'old operation rejected' } },
      });
    }));

    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    useProjectStore.setState({ currentProject: { id: 'other' } as never });
    useEditorStore.setState({ error: 'new project message' });
    finish();
    await propagation;

    expect(useEditorStore.getState().error).toBe('new project message');
  });

  it('replays the same uncertain ID after a project session reopens without publishing into it', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    vi.mocked(batchEditApi.applySegmentBatch)
      .mockRejectedValueOnce(new Error('transport timeout'))
      .mockImplementationOnce(async request => appliedBatchResponse(request));

    await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const originalId = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0].operation_id;
    useProjectStore.getState().closeProject();
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false, selectionOwnerToken: 'reopened-owner' });
    await useEditorStore.getState().propagateTranslation('s1', ['s2']);

    expect(vi.mocked(batchEditApi.applySegmentBatch).mock.calls[1]![0].operation_id).toBe(originalId);
    expect(useEditorStore.getState().pendingPropagationOperation).toBeNull();
    expect(useEditorStore.getState().lastPropagation).toBeNull();
    expect(useEditorStore.getState().segments[1]?.target).toBe('');
  });

  it('keeps no-op receipt targets as durable undo guards', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2', 'shared translation'), source: 'Shared', status: 'draft' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });

    const result = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    expect(result).toMatchObject({ count: 0, targetSegmentIds: ['s2'] });
    await useEditorStore.getState().undoLastPropagation(result);
    expect(batchEditApi.undoSegmentBatch).toHaveBeenCalledWith(expect.objectContaining({
      original_operation_id: result.operationId,
    }));
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('ignores an Undo action bound to an older propagation toast', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    const first = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    const second = await useEditorStore.getState().propagateTranslation('s1', ['s2']);
    vi.mocked(batchEditApi.undoSegmentBatch).mockClear();

    await useEditorStore.getState().undoLastPropagation(first);

    expect(batchEditApi.undoSegmentBatch).not.toHaveBeenCalled();
    expect(useEditorStore.getState().lastPropagation?.operationId).toBe(second.operationId);
  });

  it('does not publish an A to B to A propagation response into the reacquired selection', async () => {
    const source = { ...seg('s1', 'shared translation'), source: 'Shared' };
    const target = { ...seg('s2'), source: 'Shared' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [source, target], filteredSegments: [source, target], currentSegment: source, editingTarget: source.target, isDirty: false });
    let resolvePropagation!: (response: ReturnType<typeof appliedBatchResponse>) => void;
    vi.mocked(batchEditApi.applySegmentBatch).mockImplementation(() => new Promise(resolve => { resolvePropagation = resolve; }));
    const propagation = useEditorStore.getState().propagateTranslation('s1', ['s2']);
    await vi.waitFor(() => expect(batchEditApi.applySegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.applySegmentBatch).mock.calls[0]![0];
    useEditorStore.setState({ currentSegment: target, editingTarget: '', selectionOwnerToken: 'selection-b' });
    useEditorStore.setState({ currentSegment: source, editingTarget: source.target, selectionOwnerToken: 'selection-a-reacquired' });
    resolvePropagation(appliedBatchResponse(request));
    await propagation;

    expect(useEditorStore.getState().segments[1]?.target).toBe('shared translation');
    expect(useEditorStore.getState().currentSegment).toMatchObject({ id: 's1', target: 'shared translation' });
    expect(useEditorStore.getState().lastPropagation).toBeNull();
  });

  it('publishes save and lock independently when save starts first', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    vi.spyOn(segmentApi, 'lock').mockResolvedValue();

    const saving = useEditorStore.getState().saveSegment();
    const locking = useEditorStore.getState().lockSegment(true);
    await Promise.resolve();
    resolveSave();
    await Promise.all([saving, locking]);

    expect(useEditorStore.getState().segments[0]).toMatchObject({ target: 'v1', locked: true });
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'v1', locked: true });
  });

  it('publishes lock and save independently when lock starts first', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    vi.spyOn(segmentApi, 'lock').mockResolvedValue();
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const locking = useEditorStore.getState().lockSegment(true);
    const saving = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    await Promise.all([locking, saving]);

    expect(useEditorStore.getState().segments[0]).toMatchObject({ target: 'v1', locked: true });
  });

  it('keeps a durable v1 baseline when a queued v2 save fails', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveV1!: () => void;
    let rejectV2!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveV1 = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise((_, reject) => { rejectV2 = reject; }));

    const savingV1 = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('v2');
    const savingV2 = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    resolveV1();
    await Promise.resolve();
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
    await new Promise(resolve => setTimeout(resolve, 0));
    rejectV2(new Error('v2 failed'));
    await Promise.all([savingV1, savingV2]);

    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().currentSegment?.target).toBe('v1');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('preserves an undo baseline when a newer queued save fails', async () => {
    const segment = seg('s1', 'v1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false,
      lastPropagation: { projectId: 'p', fileId: 'f', sourceSegmentId: 'source', targetSegmentIds: ['s1'], targetIdentities: [{ projectId: 'p', fileId: 'f', segmentId: 's1' }], translatedText: 'v1', count: 1, operationId: 'undo-baseline-original' } });
    batchReceipts.set('undo-baseline-original', { changes: [{
      segment_id: 's1', changed: true, before: toSnapshot({ ...segment, target: '' }), after: toSnapshot(segment, 1),
    }] });
    let resolveUndo!: (response: ReturnType<typeof appliedUndoResponse>) => void;
    let rejectSave!: (error: Error) => void;
    vi.mocked(batchEditApi.undoSegmentBatch).mockImplementation(() => new Promise(resolve => { resolveUndo = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));
    const undo = useEditorStore.getState().undoLastPropagation();
    await vi.waitFor(() => expect(batchEditApi.undoSegmentBatch).toHaveBeenCalled());
    const request = vi.mocked(batchEditApi.undoSegmentBatch).mock.calls[0]![0];
    useEditorStore.getState().setEditingTarget('v2');
    const save = useEditorStore.getState().saveSegment();
    resolveUndo(appliedUndoResponse(request));
    await Promise.resolve();
    await new Promise(resolve => setTimeout(resolve, 0));
    rejectSave(new Error('new save failed'));
    await Promise.all([undo, save]);
    expect(useEditorStore.getState().segments[0]?.target).toBe('');
    expect(useEditorStore.getState().currentSegment?.target).toBe('');
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('preserves reviewed baseline when a newer queued draft save fails', async () => {
    const segment = seg('s1', 'v1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveConfirm!: () => void;
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));
    const confirming = useEditorStore.getState().confirmSegment();
    useEditorStore.getState().setEditingTarget('v2');
    const saving = useEditorStore.getState().saveSegment();
    resolveConfirm();
    await Promise.resolve();
    rejectSave(new Error('new save failed'));
    await Promise.all([confirming, saving]);
    expect(useEditorStore.getState().segments[0]?.status).toBe('reviewed');
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(useEditorStore.getState().editingTarget).toBe('v2');
    expect(useEditorStore.getState().isDirty).toBe(true);
  });

  it('preserves the confirm-all baseline when a newer queued draft save fails', async () => {
    const segment = { ...seg('s1', 'v1'), status: 'translated' as const };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveConfirm!: () => void;
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));

    const confirming = useEditorStore.getState().confirmAllSegments();
    useEditorStore.getState().setEditingTarget('v2');
    const saving = useEditorStore.getState().saveSegment();
    resolveConfirm();
    await Promise.resolve();
    rejectSave(new Error('new save failed'));
    await Promise.all([confirming, saving]);

    const state = useEditorStore.getState();
    expect(state.segments[0]).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.currentSegment).toMatchObject({ target: 'v1', status: 'reviewed' });
    expect(state.editingTarget).toBe('v2');
    expect(state.isDirty).toBe(true);
  });

  it('saves a dirty current row before confirming all', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'new draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    vi.spyOn(segmentApi, 'confirm').mockResolvedValue();

    const result = await useEditorStore.getState().confirmAllSegments();

    expect(result.confirmed).toBe(1);
    // The editor's own save presents the revision it read, so the write is
    // revision-checked; a bulk write over rows nobody is editing is not.
    expect(segmentApi.updateTarget).toHaveBeenCalledWith(
      's1', 'new draft', 'draft', expect.anything(), 0);
    expect(segmentApi.confirm).toHaveBeenCalledWith('s1', expect.anything());
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: 'new draft', status: 'reviewed' });
    expect(useEditorStore.getState().editingTarget).toBe('new draft');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('serializes clear before a later save intent', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveClear!: () => void;
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const clearing = useEditorStore.getState().clearAllTargets();
    const saving = useEditorStore.getState().saveSegment();
    resolveClear();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(2);
    resolveSave();
    await Promise.all([clearing, saving]);
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
  });

  it('serializes save before clear and leaves the current editor empty and clean', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let resolveSave!: () => void;
    let resolveClear!: () => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    resolveSave();
    await Promise.resolve();
    await Promise.resolve();
    expect(segmentApi.updateTarget).toHaveBeenNthCalledWith(2, 's1', '', expect.anything(), expect.anything());
    resolveClear();
    await Promise.all([saving, clearing]);

    const state = useEditorStore.getState();
    expect(state.segments[0]?.target).toBe('');
    expect(state.currentSegment?.target).toBe('');
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
  });

  it('reconciles clear into a retained filtered current selection', async () => {
    const segment = seg('s1', 'v1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveClear!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }));

    const clearing = useEditorStore.getState().clearAllTargets();
    useEditorStore.getState().setSearchQuery('Source s1');
    resolveClear();
    await clearing;

    const state = useEditorStore.getState();
    expect(state.currentSegment).toMatchObject({ id: 's1', target: '' });
    expect(state.editingTarget).toBe('');
    expect(state.isDirty).toBe(false);
  });

  it('preserves the clear-all baseline when a newer queued draft save fails', async () => {
    const segment = seg('s1', 'v1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: false });
    let resolveClear!: () => void;
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget')
      .mockImplementationOnce(() => new Promise<Segment | null>(resolve => { resolveClear = () => resolve(null); }))
      .mockImplementationOnce(() => new Promise((_, reject) => { rejectSave = reject; }));

    const clearing = useEditorStore.getState().clearAllTargets();
    useEditorStore.getState().setEditingTarget('v2');
    const saving = useEditorStore.getState().saveSegment();
    resolveClear();
    await Promise.resolve();
    rejectSave(new Error('new save failed'));
    await Promise.all([clearing, saving]);

    const state = useEditorStore.getState();
    expect(state.segments[0]).toMatchObject({ target: '', status: 'draft' });
    expect(state.currentSegment).toMatchObject({ target: '', status: 'draft' });
    expect(state.editingTarget).toBe('v2');
    expect(state.isDirty).toBe(true);
  });

  it('clears the canonical target when the live draft is already empty', async () => {
    const segment = seg('s1', 'persisted');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: '', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const result = await useEditorStore.getState().clearAllTargets();

    expect(result.cleared).toBe(1);
    expect(segmentApi.updateTarget).toHaveBeenCalledTimes(1);
    expect(segmentApi.updateTarget).toHaveBeenCalledWith('s1', '', expect.anything(), expect.anything());
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: '', status: 'draft' });
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('resets a nonempty draft even when its canonical target is already empty', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'draft only', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    const result = await useEditorStore.getState().clearAllTargets();

    expect(result.cleared).toBe(1);
    expect(segmentApi.updateTarget).not.toHaveBeenCalled();
    expect(useEditorStore.getState().currentSegment).toMatchObject({ target: '', status: 'draft' });
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('queues clear behind an already pending save for a canonical-empty dirty draft', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'draft', isDirty: true });
    let resolveSave!: () => void;
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget').mockImplementation((_id, target) => {
      if (target === 'draft') return new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); });
      return Promise.resolve(null);
    });

    const saving = useEditorStore.getState().saveSegment();
    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    expect(updateTarget).toHaveBeenCalledTimes(1);
    resolveSave();
    await Promise.all([saving, clearing]);

    expect(updateTarget.mock.calls.map(call => call[1])).toEqual(['draft', '']);
    expect(useEditorStore.getState().currentSegment?.target).toBe('');
    expect(useEditorStore.getState().editingTarget).toBe('');
    expect(useEditorStore.getState().isDirty).toBe(false);
  });

  it('clears a noncurrent row whose durable save is queued behind an empty canonical baseline', async () => {
    const first = seg('s1');
    const second = seg('s2');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: second, editingTarget: 'queued draft', isDirty: true });
    let resolveSave!: () => void;
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget').mockImplementation((_id, target) => {
      if (target === 'queued draft') return new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); });
      return Promise.resolve(null);
    });

    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.setState({ currentSegment: first, editingTarget: '', isDirty: false, selectionOwnerToken: 'selection-other' });
    const clearing = useEditorStore.getState().clearAllTargets();
    await Promise.resolve();
    expect(updateTarget).toHaveBeenCalledTimes(1);
    resolveSave();
    await Promise.all([saving, clearing]);

    expect(updateTarget.mock.calls.map(call => call[1])).toEqual(['queued draft', '']);
  });

  it('waits for project mutation tails before a durable replacement can proceed', async () => {
    const segment = seg('s1');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'pending save', isDirty: true });
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'updateTarget').mockReturnValue(new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));

    const saving = useEditorStore.getState().saveSegment();
    let released = false;
    const barrier = useEditorStore.getState().awaitProjectMutations('p').then(() => { released = true; });
    await Promise.resolve();
    expect(released).toBe(false);
    resolveSave();
    await Promise.all([saving, barrier]);
    expect(released).toBe(true);
  });

  it('reconciles replacement rows without clobbering a newer live draft', async () => {
    const segment = seg('s1', 'old canonical');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'old canonical', isDirty: false });
    let resolveList!: (value: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByProject').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const reconciling = useEditorStore.getState().reconcileProjectSegments('p');
    useEditorStore.getState().setEditingTarget('newer user draft');
    resolveList([{ ...segment, target: 'replacement canonical' }]);
    await reconciling;

    const state = useEditorStore.getState();
    expect(state.currentSegment?.target).toBe('replacement canonical');
    expect(state.editingTarget).toBe('newer user draft');
    expect(state.isDirty).toBe(true);
  });

  it('does not mark a newer draft reviewed after confirm completes', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v0', isDirty: false });
    let resolveConfirm!: () => void;
    let resolveSave!: () => void;
    vi.spyOn(segmentApi, 'confirm').mockImplementation(() => new Promise(resolve => { resolveConfirm = resolve; }));
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise<Segment | null>(resolve => { resolveSave = () => resolve(null); }));
    const confirming = useEditorStore.getState().confirmSegment();
    useEditorStore.getState().setEditingTarget('v1');
    const saving = useEditorStore.getState().saveSegment();
    await Promise.resolve();
    resolveConfirm();
    await Promise.resolve();
    resolveSave();
    await Promise.all([confirming, saving]);
    expect(useEditorStore.getState().segments[0]?.target).toBe('v1');
    expect(useEditorStore.getState().segments[0]?.status).toBe('draft');
  });

  it('does not surface a failed old save after a newer edit', async () => {
    const segment = seg('s1', 'v0');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'f', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'v1', isDirty: true });
    let rejectSave!: (error: Error) => void;
    vi.spyOn(segmentApi, 'updateTarget').mockImplementation(() => new Promise((_, reject) => { rejectSave = reject; }));
    const saving = useEditorStore.getState().saveSegment();
    useEditorStore.getState().setEditingTarget('v2');
    await Promise.resolve();
    rejectSave(new Error('old failure'));
    await saving;
    expect(useEditorStore.getState().error).toBeNull();
    expect(useEditorStore.getState().editingTarget).toBe('v2');
  });

  it('cannot undo propagation owned by another project', async () => {
    const update = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);
    useEditorStore.setState({
      lastPropagation: { projectId: 'project-p', fileId: 'file-p', sourceSegmentId: 's1', targetSegmentIds: ['s2'], translatedText: 'P', count: 1 },
      currentSegment: { ...seg('s1'), project_id: 'project-q', file_id: 'file-q' },
    });
    useProjectStore.setState({ currentProject: { id: 'project-q' } as never });

    await useEditorStore.getState().undoLastPropagation();

    expect(update).not.toHaveBeenCalled();
    expect(useEditorStore.getState().lastPropagation?.projectId).toBe('project-p');
  });

  it('does not apply history from the same segment id in another file', () => {
    const first = { ...seg('same'), file_id: 'file-a' };
    const second = { ...seg('same'), file_id: 'file-b', target: 'B' };
    useEditorStore.setState({ currentSegment: first, editingTarget: 'A', undoStack: [], redoStack: [] });
    useEditorStore.getState().pushHistory('A', 'A draft');
    useEditorStore.setState({ currentSegment: second, editingTarget: 'B' });

    useEditorStore.getState().undo();

    expect(useEditorStore.getState().editingTarget).toBe('B');
  });

  it('mutates only the active composite row when segment ids collide', async () => {
    const first = { ...seg('same'), file_id: 'file-a' };
    const second = { ...seg('same'), file_id: 'file-b' };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: { id: 'file-b', project_id: 'p' } as never });
    useEditorStore.setState({ segments: [first, second], filteredSegments: [first, second], currentSegment: second });
    vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    await useEditorStore.getState().setSegmentStatus('same', 'reviewed', { projectId: 'p', fileId: 'file-b' });

    expect(useEditorStore.getState().segments.find(s => s.file_id === 'file-a')?.status).toBe('draft');
    expect(useEditorStore.getState().segments.find(s => s.file_id === 'file-b')?.status).toBe('reviewed');
  });

  it('records a conflict when the committed segment moved under the draft', async () => {
    const segment = seg('s1', 'committed');
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true });
    vi.spyOn(segmentApi, 'updateTarget').mockRejectedValue(new SegmentRevisionConflict());

    expect(await useEditorStore.getState().saveSegment()).toBe(false);

    const state = useEditorStore.getState();
    expect(state.committedConflict).toContain('Your draft is preserved');
    // The draft is the only copy of what the translator typed.
    expect(state.editingTarget).toBe('my draft');
    expect(state.isDirty).toBe(true);
  });

  it('refuses to save again while a conflict stands', async () => {
    const segment = seg('s1', 'committed');
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: 'Translation conflict: earlier' });
    const updateTarget = vi.spyOn(segmentApi, 'updateTarget').mockResolvedValue(null);

    expect(await useEditorStore.getState().saveSegment()).toBe(false);

    // Writing now would overwrite whatever landed in the meantime.
    expect(updateTarget).not.toHaveBeenCalled();
    expect(useEditorStore.getState().error).toBe('Translation conflict: earlier');
  });

  it('refreshes committed segments without disturbing an open draft', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'someone else', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true });
    vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([moved]);

    await useEditorStore.getState().refreshCommittedSegments();

    const state = useEditorStore.getState();
    // The list takes the committed text; the editing buffer does not.
    expect(state.segments[0]?.target).toBe('someone else');
    expect(state.editingTarget).toBe('my draft');
    expect(state.committedConflict).toContain('Your draft is preserved');
  });

  it('leaves a clean editor to follow the committed text', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'updated elsewhere', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'committed', isDirty: false });
    vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([moved]);

    await useEditorStore.getState().refreshCommittedSegments();

    const state = useEditorStore.getState();
    expect(state.editingTarget).toBe('updated elsewhere');
    expect(state.committedConflict).toBeNull();
  });

  it('discards a conflicted draft and takes the committed text', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'someone else', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: 'Translation conflict: earlier' });
    vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([moved]);

    expect(await useEditorStore.getState().discardConflictedDraft()).toBe(true);

    const state = useEditorStore.getState();
    expect(state.editingTarget).toBe('someone else');
    expect(state.currentSegment?.revision).toBe(5);
    expect(state.isDirty).toBe(false);
    expect(state.committedConflict).toBeNull();
    expect(state.error).toBeNull();
  });

  it('does not discard a draft when there is no conflict to resolve', async () => {
    const segment = seg('s1', 'committed');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: null });
    const listByProject = vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([segment]);

    expect(await useEditorStore.getState().discardConflictedDraft()).toBe(false);

    expect(listByProject).not.toHaveBeenCalled();
    expect(useEditorStore.getState().editingTarget).toBe('my draft');
  });

  it('abandons a discard when the draft moves while the read is in flight', async () => {
    const segment = seg('s1', 'committed');
    const moved = { ...segment, target: 'someone else', revision: 5 };
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [] });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, editingTarget: 'my draft', isDirty: true, committedConflict: 'Translation conflict: earlier' });
    let resolveList!: (segments: Segment[]) => void;
    vi.spyOn(segmentApi, 'listByProject').mockImplementation(() => new Promise(resolve => { resolveList = resolve; }));

    const discarding = useEditorStore.getState().discardConflictedDraft();
    // The translator rescues the text while the read is still out.
    useEditorStore.getState().setEditingTarget('rescued');
    resolveList([moved]);

    expect(await discarding).toBe(false);
    expect(useEditorStore.getState().editingTarget).toBe('rescued');
  });

  it('does not reconcile into a project that is being replaced', async () => {
    const segment = seg('s1', 'committed');
    useProjectStore.setState({ currentProject: { id: 'p' } as never, currentFile: null, files: [], isTransitioning: true });
    useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment });
    const listByProject = vi.spyOn(segmentApi, 'listByProject').mockResolvedValue([]);

    await useEditorStore.getState().refreshCommittedSegments();

    expect(listByProject).not.toHaveBeenCalled();
    expect(useEditorStore.getState().segments).toHaveLength(1);
  });
});
