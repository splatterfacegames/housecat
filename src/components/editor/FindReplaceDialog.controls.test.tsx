import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { FindReplaceDialog } from './FindReplaceDialog';
import { JumpToSegmentDialog } from './JumpToSegmentDialog';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { segmentApi } from '../../lib/api';
import { mockProjects } from '../../lib/mockData';
import type { Segment } from '../../types';

beforeEach(() => {
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useProjectStore.setState({ currentProject: mockProjects[0]! });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

it('passes text and checkbox options through shared find controls, retaining text after failure', async () => {
  const find = vi.spyOn(segmentApi, 'findInProject').mockRejectedValue(new Error('Search unavailable'));
  render(<FindReplaceDialog isOpen onClose={() => {}} />);
  fireEvent.change(screen.getByLabelText('Find'), { target: { value: 'hello.*' } });
  fireEvent.click(screen.getByLabelText('Regular expression'));
  fireEvent.click(screen.getByLabelText('Search in source'));
  fireEvent.click(screen.getAllByRole('button', { name: 'Find' }).at(-1)!);
  await screen.findByText('Search unavailable');
  expect(find).toHaveBeenCalledWith(mockProjects[0]!.id, expect.objectContaining({ find_text: 'hello.*', use_regex: true, search_in_source: true }));
  expect((screen.getByLabelText('Find') as HTMLInputElement).value).toBe('hello.*');
});

it('focuses the forwarded jump input and navigates by ID with Enter', async () => {
  const select = vi.fn().mockResolvedValue(undefined);
  const close = vi.fn();
  useEditorStore.setState({ filteredSegments: [{ id: 'one', segment_number: 0, metadata: { original_id: 'greeting' } } as Segment], selectSegment: select });
  render(<JumpToSegmentDialog isOpen onClose={close} />);
  const input = screen.getByLabelText('Segment Number or ID');
  await waitFor(() => expect(document.activeElement).toBe(input));
  fireEvent.change(input, { target: { value: 'greeting' } });
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(select).toHaveBeenCalledWith(0);
  expect(close).toHaveBeenCalledOnce();
});
