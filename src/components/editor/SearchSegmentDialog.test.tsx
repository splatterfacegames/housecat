import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterAll, afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest';
import { SearchSegmentDialog } from './SearchSegmentDialog';
import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';
import type { Segment } from '../../types';

const segment: Segment = {
  id: 's1', revision: 0, project_id: 'p1', file_id: 'f1', segment_number: 1,
  source: 'Hello', target: 'Bonjour', status: 'draft', locked: false, staged: false,
  metadata: { properties: {} }, notes: [], created_at: '', modified_at: '',
};

// JSDOM does not implement the browser's scrolling API.
const scrollDescriptor = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollIntoView');
beforeAll(() => Object.defineProperty(Element.prototype, 'scrollIntoView', { configurable: true, value: vi.fn() }));
afterAll(() => {
  if (scrollDescriptor) Object.defineProperty(Element.prototype, 'scrollIntoView', scrollDescriptor);
  else Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
});

beforeEach(() => {
  useEditorStore.setState({ segments: [segment], filteredSegments: [segment], currentSegment: segment, isDirty: false });
  useUIStore.setState({ lastSearch: null });
});
afterEach(cleanup);

it('applies the shared scope selector to the real segment search', async () => {
  render(<SearchSegmentDialog isOpen onClose={vi.fn()} />);
  fireEvent.change(screen.getByRole('textbox', { name: 'Search segments' }), { target: { value: 'Hello' } });
  await screen.findByText('1', { selector: 'span' });
  fireEvent.change(screen.getByRole('combobox', { name: 'Search in' }), { target: { value: 'target' } });
  await screen.findByText('No matches found');
  fireEvent.change(screen.getByRole('combobox', { name: 'Search in' }), { target: { value: 'source' } });
  await screen.findByText('1', { selector: 'span' });
});

it('keeps whole-word matching unavailable while the shared regex checkbox is selected', () => {
  render(<SearchSegmentDialog isOpen onClose={vi.fn()} />);
  fireEvent.click(screen.getByRole('checkbox', { name: 'Regex' }));
  expect((screen.getByRole('checkbox', { name: 'Whole word' }) as HTMLInputElement).disabled).toBe(true);
  fireEvent.click(screen.getByRole('checkbox', { name: 'Regex' }));
  expect((screen.getByRole('checkbox', { name: 'Whole word' }) as HTMLInputElement).disabled).toBe(false);
});
