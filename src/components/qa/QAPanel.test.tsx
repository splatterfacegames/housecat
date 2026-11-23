import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Project, ProjectFile, QaIssue, QaResult, Segment } from '../../types';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';

const mocks = vi.hoisted(() => ({
  runCheck: vi.fn(),
}));

vi.mock('../../lib/api', async () => {
  const actual = await vi.importActual<typeof import('../../lib/api')>('../../lib/api');
  return {
    ...actual,
    qaApi: {
      ...actual.qaApi,
      runCheck: mocks.runCheck,
    },
  };
});

import { QAPanel } from './QAPanel';

function project(id: string): Project {
  return {
    id,
    name: `Project ${id}`,
    source_lang: 'EN',
    target_lang: 'JA',
    path: `C:\\${id}`,
    created_at: '',
    modified_at: '',
    stats: {
      total_segments: 1,
      translated_segments: 1,
      reviewed_segments: 0,
      approved_segments: 0,
      total_words: 1,
      translated_words: 1,
    },
    settings: {
      tm_ids: [],
      glossary_ids: [],
      mt_enabled: false,
      auto_propagate: false,
      match_threshold: 70,
    },
  };
}

function file(projectId: string, id: string): ProjectFile {
  return {
    id,
    project_id: projectId,
    filename: `${id}.xliff`,
    format: 'xliff',
    relative_path: `${id}.xliff`,
    imported_at: '',
    modified_at: '',
    stats: { total_segments: 1, translated_segments: 1, total_words: 1, translated_words: 1 },
  };
}

function segment(projectId: string, fileId: string, id: string, target = 'Target'): Segment {
  return {
    id,
    file_id: fileId,
    project_id: projectId,
    segment_number: 0,
    source: 'Source',
    target,
    target_present: target !== '',
    status: 'translated',
    locked: false,
    staged: false,
    match_info: null,
    metadata: {
      original_id: null,
      context_group: null,
      resname: null,
      max_length: null,
      size_unit: null,
      state_qualifier: null,
      properties: {},
    },
    notes: [],
    created_at: '',
    modified_at: '',
    modified_by: null,
    revision: 0,
    speaker_raw: null,
    speaker_id: null,
    speaker_source: null,
    phase_id: null,
    phase_source: null,
  };
}

function issue(severity: QaIssue['severity'], message: string): QaIssue {
  return {
    rule_id: `${severity}-rule`,
    rule_name: `${severity} rule`,
    category: 'formatting',
    severity,
    message,
    auto_fixable: false,
  };
}

function result(segmentId: string, issues: QaIssue[], passed = !issues.some(item => item.severity === 'error')): QaResult {
  return { segment_id: segmentId, issues, passed };
}

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((promiseResolve, promiseReject) => {
    resolve = promiseResolve;
    reject = promiseReject;
  });
  return { promise, resolve, reject };
}

function select(owner: Segment, generation: number, token: string) {
  useProjectStore.setState({
    currentProject: project(owner.project_id),
    currentFile: file(owner.project_id, owner.file_id),
    files: [file(owner.project_id, owner.file_id)],
  });
  useEditorStore.setState({
    currentSegment: owner,
    currentSegmentIndex: 0,
    segments: [owner],
    filteredSegments: [owner],
    selectionGeneration: generation,
    selectionToken: token,
    selectionOwnerToken: token,
  });
}

describe('QAPanel report ownership and findings', () => {
  beforeEach(() => {
    mocks.runCheck.mockReset();
    useUIStore.setState(state => ({
      collapsedPanels: { ...state.collapsedPanels, qa: false },
    }));
    select(segment('qa-project', 'qa-file', `qa-segment-${Math.random()}`), 1, 'qa-selection-1');
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('shows warning and note findings, including their badge, when passed is true', async () => {
    mocks.runCheck.mockResolvedValue(result('qa-segment', [
      issue('warning', 'Warning remains visible'),
      issue('note', 'Note remains visible'),
    ], true));

    render(<QAPanel />);

    await screen.findByText('Warning remains visible');
    expect(screen.getByText('Note remains visible')).toBeTruthy();
    expect(screen.queryByText('All checks passed')).toBeNull();
    expect(screen.getAllByText('1')).toHaveLength(2);
  });

  it('shows success only for a successful zero-issue result', async () => {
    mocks.runCheck.mockResolvedValue(result('qa-segment', [], true));

    render(<QAPanel />);

    expect(await screen.findByText('All checks passed')).toBeTruthy();
  });

  it('clears an old success on refresh failure and clears the error after retry', async () => {
    const retry = deferred<QaResult>();
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    mocks.runCheck
      .mockResolvedValueOnce(result('qa-segment', [], true))
      .mockRejectedValueOnce('service unavailable')
      .mockImplementationOnce(() => retry.promise);

    render(<QAPanel />);
    await screen.findByText('All checks passed');

    fireEvent.click(screen.getByTitle('Re-run QA'));
    expect(screen.queryByText('All checks passed')).toBeNull();
    const alert = await screen.findByRole('alert');
    expect(within(alert).getByText(/service unavailable/i)).toBeTruthy();

    fireEvent.click(within(alert).getByRole('button', { name: 'Retry QA check' }));
    await act(async () => { retry.resolve(result('qa-segment', [issue('note', 'Retry result')], true)); });

    expect(await screen.findByText('Retry result')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('ignores a stale failure after the project and selection owner change', async () => {
    const oldRequest = deferred<QaResult>();
    mocks.runCheck
      .mockImplementationOnce(() => oldRequest.promise)
      .mockResolvedValueOnce(result('new-segment', [], true));
    vi.spyOn(console, 'error').mockImplementation(() => undefined);

    render(<QAPanel />);
    const replacement = segment('new-project', 'new-file', 'new-segment', 'New target');
    act(() => { select(replacement, 2, 'qa-selection-2'); });
    await screen.findByText('All checks passed');

    await act(async () => { oldRequest.reject(new Error('stale project failure')); });

    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(screen.getByText('All checks passed')).toBeTruthy();
  });

  it('ignores an old success after selection changes', async () => {
    const oldRequest = deferred<QaResult>();
    const newRequest = deferred<QaResult>();
    mocks.runCheck
      .mockImplementationOnce(() => oldRequest.promise)
      .mockImplementationOnce(() => newRequest.promise);

    render(<QAPanel />);
    const replacement = segment('qa-project', 'qa-file', 'replacement-segment', 'Replacement target');
    act(() => {
      useEditorStore.setState({
        currentSegment: replacement,
        currentSegmentIndex: 0,
        segments: [replacement],
        filteredSegments: [replacement],
        selectionGeneration: 2,
        selectionToken: 'qa-selection-2',
        selectionOwnerToken: 'qa-selection-2',
      });
    });

    await act(async () => {
      oldRequest.resolve(result('old-segment', [issue('warning', 'Delayed old finding')], true));
    });
    expect(screen.queryByText('Delayed old finding')).toBeNull();

    await act(async () => { newRequest.resolve(result('replacement-segment', [], true)); });
    expect(await screen.findByText('All checks passed')).toBeTruthy();
  });

  it('does not describe ignored findings as a successful check', async () => {
    mocks.runCheck.mockResolvedValue(result('qa-segment', [issue('warning', 'Ignored warning')], true));

    render(<QAPanel />);
    await screen.findByText('Ignored warning');
    fireEvent.click(screen.getByTitle('Ignore this warning'));

    expect(screen.queryByText('All checks passed')).toBeNull();
    expect(screen.getByText(/0 issues/)).toBeTruthy();
    expect(screen.getByText(/1 hidden/)).toBeTruthy();
  });
});
