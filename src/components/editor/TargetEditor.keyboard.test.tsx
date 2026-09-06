import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useKeyboardShortcuts } from '../../hooks/useKeyboardShortcuts';
import { segmentApi } from '../../lib/api';
import { mockTmMatches } from '../../lib/mockData';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import type { Segment } from '../../types';
import { AutoComplete } from './AutoComplete';
import { TargetEditor } from './TargetEditor';

const segment: Segment = {
  id: 'segment-1',
  revision: 0, file_id: 'file-1',
  project_id: 'project-1',
  segment_number: 1,
  source: 'Welcome',
  target: '',
  status: 'draft',
  locked: false,
  staged: false,
  metadata: { properties: {} },
  notes: [],
  created_at: '',
  modified_at: '',
};

function GlobalShortcuts() {
  useKeyboardShortcuts();
  return null;
}

describe('target editor keyboard ownership', () => {
  beforeEach(() => {
    useEditorStore.setState(useEditorStore.getInitialState(), true);
    useTmStore.setState(useTmStore.getInitialState(), true);
    useProjectStore.setState(useProjectStore.getInitialState(), true);
    useEditorStore.setState({
      currentSegment: segment,
      segments: [segment],
      filteredSegments: [segment],
      editingTarget: '',
    });
    useTmStore.setState({ currentMatches: [mockTmMatches[0]!] });
    HTMLElement.prototype.scrollIntoView = vi.fn();
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('confirms exactly once without accepting autocomplete on Ctrl+Enter', async () => {
    const confirmSegment = vi.fn().mockResolvedValue(undefined);
    useEditorStore.setState({ confirmSegment });
    render(
      <>
        <GlobalShortcuts />
        <TargetEditor segment={segment} />
      </>
    );
    const textarea = screen.getByPlaceholderText('Enter translation...');

    fireEvent.keyDown(textarea, { key: ' ', ctrlKey: true });
    expect(await screen.findByText(mockTmMatches[0]!.tu.target)).toBeTruthy();
    fireEvent.keyDown(textarea, { key: 'Enter', ctrlKey: true });

    expect(confirmSegment).toHaveBeenCalledOnce();
    expect(useEditorStore.getState().editingTarget).toBe('');
  });

  it('does not confirm while an IME composition is active', () => {
    const confirmSegment = vi.fn().mockResolvedValue(undefined);
    useEditorStore.setState({ confirmSegment });
    render(
      <>
        <GlobalShortcuts />
        <TargetEditor segment={segment} />
      </>
    );

    fireEvent.keyDown(screen.getByPlaceholderText('Enter translation...'), {
      key: 'Enter',
      ctrlKey: true,
      isComposing: true,
    });

    expect(confirmSegment).not.toHaveBeenCalled();
  });

  it('does not confirm the underlying segment from a modal input', () => {
    const confirmSegment = vi.fn().mockResolvedValue(undefined);
    useEditorStore.setState({ confirmSegment });
    render(
      <>
        <GlobalShortcuts />
        <div role="dialog" aria-modal="true">
          <input aria-label="Modal field" />
        </div>
      </>
    );

    fireEvent.keyDown(screen.getByRole('textbox', { name: 'Modal field' }), {
      key: 'Enter',
      ctrlKey: true,
    });

    expect(confirmSegment).not.toHaveBeenCalled();
  });

  it('does not save or navigate the background editor from a modal input', () => {
    const saveSegment = vi.fn().mockResolvedValue(undefined);
    const nextSegment = vi.fn().mockResolvedValue(undefined);
    const saveProjectFiles = vi.fn().mockResolvedValue(0);
    useEditorStore.setState({ saveSegment, nextSegment });
    useProjectStore.setState({ saveProjectFiles });
    render(
      <>
        <GlobalShortcuts />
        <div role="dialog" aria-modal="true">
          <input aria-label="Modal field" />
        </div>
      </>
    );
    const input = screen.getByRole('textbox', { name: 'Modal field' });

    fireEvent.keyDown(input, { key: 's', ctrlKey: true });
    fireEvent.keyDown(input, { key: 'ArrowDown', ctrlKey: true });

    expect(saveSegment).not.toHaveBeenCalled();
    expect(saveProjectFiles).not.toHaveBeenCalled();
    expect(nextSegment).not.toHaveBeenCalled();
  });

  it('skips translated rows with Ctrl+Shift+Down', async () => {
    const translated = { ...segment, id: 'segment-2', segment_number: 2, target: 'Translated' };
    const untranslated = { ...segment, id: 'segment-3', segment_number: 3 };
    useEditorStore.setState({
      currentSegment: segment,
      currentSegmentIndex: 0,
      segments: [segment, translated, untranslated],
      filteredSegments: [segment, translated, untranslated],
    });
    vi.spyOn(segmentApi, 'getWithContext').mockResolvedValue({ current: untranslated });
    render(
      <>
        <GlobalShortcuts />
        <TargetEditor segment={segment} />
      </>
    );

    fireEvent.keyDown(screen.getByPlaceholderText('Enter translation...'), {
      key: 'ArrowDown',
      ctrlKey: true,
      shiftKey: true,
    });

    await waitFor(() => expect(useEditorStore.getState().currentSegment?.id).toBe('segment-3'));
  });

  it.each(['Enter', 'Tab'])('does not accept autocomplete with %s during IME composition', async (key) => {
    const onSelect = vi.fn();
    render(
      <AutoComplete
        isOpen
        currentText=""
        cursorPosition={0}
        onSelect={onSelect}
        onClose={vi.fn()}
        position={{ top: 0, left: 0 }}
      />
    );
    expect(await screen.findByText(mockTmMatches[0]!.tu.target)).toBeTruthy();

    fireEvent.keyDown(window, { key, isComposing: true });
    expect(onSelect).not.toHaveBeenCalled();

    fireEvent.keyDown(window, { key });
    expect(onSelect).toHaveBeenCalledOnce();
  });
});
