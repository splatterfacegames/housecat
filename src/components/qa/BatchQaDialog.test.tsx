import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { BatchQaResult, Project, ProjectFile, QaIssue, Segment } from '../../types';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';

const mocks = vi.hoisted(() => ({
  runBatch: vi.fn(),
}));

vi.mock('../../lib/api', async () => {
  const actual = await vi.importActual<typeof import('../../lib/api')>('../../lib/api');
  return {
    ...actual,
    qaApi: {
      ...actual.qaApi,
      runBatch: mocks.runBatch,
    },
  };
});

import { BatchQaDialog } from './BatchQaDialog';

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

function segment(projectId: string, fileId: string, id: string): Segment {
  return {
    id,
    file_id: fileId,
    project_id: projectId,
    segment_number: 0,
    source: 'Source',
    target: 'Target',
    target_present: true,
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

function batch(segmentId: string, issues: QaIssue[], totalSegments = 1): BatchQaResult {
  const hasError = issues.some(item => item.severity === 'error');
  const hasWarning = issues.some(item => item.severity === 'warning');
  return {
    total_segments: totalSegments,
    segments_with_errors: hasError ? 1 : 0,
    segments_with_warnings: hasWarning ? 1 : 0,
    segments_passed: hasError ? totalSegments - 1 : totalSegments,
    results: [{
      segment_id: segmentId,
      issues,
      passed: !hasError,
    }],
    category_summary: {},
  };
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

function load(projectId: string, fileId: string, segmentId: string) {
  const loadedProject = project(projectId);
  const loadedFile = file(projectId, fileId);
  const loadedSegment = segment(projectId, fileId, segmentId);
  useProjectStore.setState({ currentProject: loadedProject, currentFile: loadedFile, files: [loadedFile] });
  useEditorStore.setState({
    segments: [loadedSegment],
    filteredSegments: [loadedSegment],
    currentSegment: loadedSegment,
    currentSegmentIndex: 0,
    selectionGeneration: 1,
    selectionToken: `${projectId}-selection`,
    selectionOwnerToken: `${projectId}-selection`,
  });
}

describe('BatchQaDialog report correctness', () => {
  beforeEach(() => {
    mocks.runBatch.mockReset();
    load('batch-project', 'batch-file', 'batch-segment');
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('counts a warning-only result as a segment with issues', async () => {
    mocks.runBatch.mockResolvedValue(batch('batch-segment', [issue('warning', 'Warning-only finding')]));

    render(<BatchQaDialog isOpen onClose={vi.fn()} />);

    await screen.findByText('Warning-only finding');
    expect(screen.getByText('warnings').parentElement?.textContent).toBe('1warnings');
    expect(screen.getByText(/Checked/).textContent?.replace(/\s+/g, ' ').trim()).toBe('Checked 1 segments, 1 with issues');
    expect(screen.queryByText('All checks passed!')).toBeNull();
  });

  it('keeps findings from an unloaded segment visible and disables unresolved navigation', async () => {
    mocks.runBatch.mockResolvedValue(batch('unloaded-segment', [issue('warning', 'Unloaded warning')]));

    render(<BatchQaDialog isOpen onClose={vi.fn()} />);

    await screen.findByText('Unloaded warning');
    expect(screen.getByText('Unavailable')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Unavailable.*Unloaded warning/i })).toHaveProperty('disabled', true);
    expect(screen.queryByText('All checks passed!')).toBeNull();
  });

  it('clears a previous success on failure and clears the error after retry', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined);
    mocks.runBatch
      .mockResolvedValueOnce(batch('batch-segment', []))
      .mockRejectedValueOnce('batch service unavailable')
      .mockResolvedValueOnce(batch('batch-segment', [issue('note', 'Retry finding')]));

    render(<BatchQaDialog isOpen onClose={vi.fn()} />);
    await screen.findByText('All checks passed!');

    fireEvent.click(screen.getByRole('button', { name: 'Re-check' }));
    expect(screen.queryByText('All checks passed!')).toBeNull();
    const alert = await screen.findByRole('alert');
    expect(within(alert).getByText(/batch service unavailable/i)).toBeTruthy();

    fireEvent.click(within(alert).getByRole('button', { name: 'Retry batch QA' }));
    expect(await screen.findByText('Retry finding')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('ignores a stale failure after the project and file owner change', async () => {
    const oldRequest = deferred<BatchQaResult>();
    mocks.runBatch
      .mockImplementationOnce(() => oldRequest.promise)
      .mockResolvedValueOnce(batch('replacement-segment', [issue('note', 'Replacement finding')]));
    vi.spyOn(console, 'error').mockImplementation(() => undefined);

    render(<BatchQaDialog isOpen onClose={vi.fn()} />);
    act(() => { load('replacement-project', 'replacement-file', 'replacement-segment'); });
    await screen.findByText('Replacement finding');

    await act(async () => { oldRequest.reject(new Error('stale batch failure')); });

    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(screen.getByText('Replacement finding')).toBeTruthy();
  });

  it('automatically reruns for the replacement file while the dialog stays open', async () => {
    mocks.runBatch
      .mockResolvedValueOnce(batch('batch-segment', [issue('note', 'Original file finding')]))
      .mockResolvedValueOnce(batch('replacement-segment', [issue('warning', 'Replacement file finding')]));

    render(<BatchQaDialog isOpen onClose={vi.fn()} />);
    await screen.findByText('Original file finding');

    const replacementFile = file('batch-project', 'replacement-file');
    const replacementSegment = segment('batch-project', 'replacement-file', 'replacement-segment');
    act(() => {
      useProjectStore.setState({ currentFile: replacementFile, files: [replacementFile] });
      useEditorStore.setState({
        segments: [replacementSegment],
        filteredSegments: [replacementSegment],
        currentSegment: replacementSegment,
        currentSegmentIndex: 0,
        selectionGeneration: 2,
        selectionToken: 'replacement-file-selection',
        selectionOwnerToken: 'replacement-file-selection',
      });
    });

    expect(await screen.findByText('Replacement file finding')).toBeTruthy();
    expect(mocks.runBatch).toHaveBeenCalledTimes(2);
  });
});
