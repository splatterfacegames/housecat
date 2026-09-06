import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { TargetEditor } from './TargetEditor';
import { useEditorStore } from '../../stores/editorStore';
import { useTmStore } from '../../stores/tmStore';
import type { Segment } from '../../types';

const base: Segment = {
  id: 'length-segment', revision: 0, file_id: 'file', project_id: 'project', segment_number: 0,
  source: 'Hello', target: '', status: 'draft', locked: false, staged: false,
  metadata: { properties: {} }, notes: [], created_at: '', modified_at: '',
};
beforeEach(() => {
  useEditorStore.setState(useEditorStore.getInitialState(), true);
  useTmStore.setState(useTmStore.getInitialState(), true);
});
afterEach(cleanup);

it('does not invent a zero-character limit from Rust null metadata', () => {
  // Rust Option serializes absence as null, although the legacy TS field is optional.
  const segment = JSON.parse(JSON.stringify({ ...base, metadata: { properties: {}, max_length: null } })) as Segment;
  useEditorStore.setState({ editingTarget: 'Bonjour', currentSegment: segment });
  render(<TargetEditor segment={segment} />);
  expect(screen.queryByText(/over limit/)).toBeNull();
  expect(screen.getByText(/7 chars/)).toBeTruthy();
});

it('displays and enforces an explicit zero-character limit', () => {
  const segment = { ...base, metadata: { properties: {}, max_length: 0 } };
  useEditorStore.setState({ editingTarget: 'A', currentSegment: segment });
  render(<TargetEditor segment={segment} />);
  expect(screen.getByText(/1\/0 chars \(over limit!\)/)).toBeTruthy();
});

it('counts supplementary Unicode characters like the Rust QA engine', () => {
  const segment = { ...base, metadata: { properties: {}, max_length: 1 } };
  useEditorStore.setState({ editingTarget: '😀', currentSegment: segment });
  render(<TargetEditor segment={segment} />);
  expect(screen.getByText(/1\/1 chars/)).toBeTruthy();
  expect(screen.queryByText(/over limit/)).toBeNull();
});
