import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { QAPanel } from './QAPanel';
import { qaApi } from '../../lib/api';
import { useEditorStore } from '../../stores/editorStore';
import type { Segment } from '../../types';

beforeEach(() => {
  useEditorStore.setState({ currentSegment: { id: 'qa-segment', source: 'Hello', target: 'Hello' } as Segment });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('shows warning-only results even when native QA passes without errors', async () => {
  vi.spyOn(qaApi, 'runCheck').mockResolvedValue({
    segment_id: 'qa-segment', passed: true,
    issues: [{ rule_type: 'untranslated', severity: 'warning', message: 'Translation is identical to source' }],
  });
  render(<QAPanel />);
  expect(await screen.findByText('Translation is identical to source')).toBeTruthy();
  expect(screen.queryByText('All checks passed')).toBeNull();
});

it('shows success when QA returns no issues', async () => {
  vi.spyOn(qaApi, 'runCheck').mockResolvedValue({ segment_id: 'qa-segment', passed: true, issues: [] });
  render(<QAPanel />);
  expect(await screen.findByText('All checks passed')).toBeTruthy();
});

it('reruns checks from the tool toolbar without a second collapsible panel', async () => {
  vi.spyOn(qaApi, 'runCheck')
    .mockResolvedValueOnce({ segment_id: 'qa-segment', passed: true, issues: [] })
    .mockResolvedValueOnce({ segment_id: 'qa-segment', passed: true, issues: [{ rule_type: 'untranslated', severity: 'warning', message: 'Review this translation' }] });
  render(<QAPanel />);
  await screen.findByText('All checks passed');
  fireEvent.click(screen.getByRole('button', { name: 'Re-run QA' }));
  expect(await screen.findByText('Review this translation')).toBeTruthy();
  expect(screen.getByRole('toolbar', { name: 'QA actions' })).toBeTruthy();
  expect(screen.queryByText('QA Check')).toBeNull();
});
