import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { emptyCardData, type CharacterCard, type StaleSegment } from '../../types';
import { useCharacterStore } from '../../stores/characterStore';
import { StaleLinesPrompt, useStalePromptSelection } from './StaleLinesPrompt';

const card: CharacterCard = {
  id: 'shared-card',
  project_id: 'project-a',
  data: emptyCardData('Ines'),
  avatar_path: null,
  revision: 2,
  created_at: '2026-01-01T00:00:00Z',
  modified_at: '2026-01-01T00:00:00Z',
};

const staleSegment: StaleSegment = {
  segment_id: 'stale-segment',
  index: 1,
  source: 'old source',
  target: 'old target',
  speaker: 'INES',
  modified_at: '2020-01-01T00:00:00Z',
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((promiseResolve) => {
    resolve = promiseResolve;
  });
  return { promise, resolve };
}

describe('StaleLinesPrompt project scope', () => {
  afterEach(cleanup);

  beforeEach(() => {
    vi.restoreAllMocks();
    useCharacterStore.setState({
      staleSegments: [staleSegment],
      loadStaleSegments: vi.fn().mockResolvedValue([staleSegment]),
      requestRework: vi.fn().mockResolvedValue(1),
      dismissStalePrompt: vi.fn(),
    });
  });

  it('resets expanded selection and note when project changes', async () => {
    const requestRework = vi.fn().mockResolvedValue(1);
    useCharacterStore.setState({ requestRework });
    const { rerender } = render(
      <StaleLinesPrompt card={card} count={1} projectId="project-a" />
    );

    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));
    await waitFor(() =>
      expect((screen.getByRole('checkbox') as HTMLInputElement).checked).toBe(true)
    );
    fireEvent.change(screen.getByPlaceholderText('Why this rework is needed (optional)'), {
      target: { value: 'old project note' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Request rework for 1 line/ }));
    await waitFor(() =>
      expect(requestRework).toHaveBeenCalledWith(
        card.id,
        [staleSegment.segment_id],
        'old project note',
        'project-a'
      )
    );

    rerender(<StaleLinesPrompt card={card} count={1} projectId="project-b" />);

    expect(screen.getByRole('button', { name: 'Review affected lines' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));
    await waitFor(() =>
      expect((screen.getByRole('checkbox') as HTMLInputElement).checked).toBe(true)
    );
    expect(
      (screen.getByPlaceholderText('Why this rework is needed (optional)') as HTMLInputElement)
        .value
    ).toBe('');
  });

  it('ignores a deferred review completion after the project changes', async () => {
    const review = deferred<StaleSegment[]>();
    useCharacterStore.setState({
      loadStaleSegments: vi.fn().mockReturnValue(review.promise),
    });
    const { rerender } = render(
      <StaleLinesPrompt card={card} count={1} projectId="project-a" />
    );

    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));
    rerender(<StaleLinesPrompt card={card} count={1} projectId="project-b" />);
    review.resolve([staleSegment]);
    await waitFor(() => expect(screen.getByRole('button', { name: 'Review affected lines' })).toBeTruthy());

    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(screen.queryByPlaceholderText('Why this rework is needed (optional)')).toBeNull();
  });

  it('does not consume stale IDs when the current review refresh fails', async () => {
    useCharacterStore.setState({
      loadStaleSegments: vi.fn().mockResolvedValue(null),
    });
    render(<StaleLinesPrompt card={card} count={1} projectId="project-a" />);

    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));

    await waitFor(() => expect(screen.getByRole('button', { name: 'Review affected lines' })).toBeTruthy());
    expect(screen.queryByRole('checkbox')).toBeNull();
  });

  it('clears the existing selection when the project identity changes', () => {
    const { result, rerender } = renderHook(
      ({ projectId }) => useStalePromptSelection(card.id, card.revision, projectId),
      { initialProps: { projectId: 'project-a' } }
    );
    act(() => result.current[1](new Set([staleSegment.segment_id])));
    expect(result.current[0]).toEqual(new Set([staleSegment.segment_id]));

    rerender({ projectId: 'project-b' });

    expect(result.current[0]).toEqual(new Set());
  });
});

describe('StaleLinesPrompt explicit rework action', () => {
  const requestRework = vi.fn();

  afterEach(cleanup);

  beforeEach(() => {
    vi.restoreAllMocks();
    requestRework.mockReset().mockResolvedValue(1);
    useCharacterStore.setState({
      staleSegments: [staleSegment],
      loadStaleSegments: vi.fn().mockResolvedValue([staleSegment]),
      requestRework,
      dismissStalePrompt: vi.fn(),
    });
  });

  it('never calls requestRework until the queue button is clicked', async () => {
    render(<StaleLinesPrompt card={card} count={1} projectId="project-a" />);

    // Rendering and expanding the review list are both inert.
    expect(requestRework).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));
    await waitFor(() => expect(screen.getByRole('checkbox')).toBeTruthy());
    expect(requestRework).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: /Request rework for 1 line/ }));
    await waitFor(() => expect(requestRework).toHaveBeenCalledWith(
      card.id,
      [staleSegment.segment_id],
      undefined,
      'project-a'
    ));
    await waitFor(() => expect(screen.getByText(/Queued 1 line for rework/)).toBeTruthy());
  });

  it('keeps the prompt open when the queue request comes back empty', async () => {
    requestRework.mockResolvedValue(null);
    render(<StaleLinesPrompt card={card} count={1} projectId="project-a" />);

    fireEvent.click(screen.getByRole('button', { name: 'Review affected lines' }));
    await waitFor(() => expect(screen.getByRole('checkbox')).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: /Request rework for 1 line/ }));

    await waitFor(() => expect(requestRework).toHaveBeenCalled());
    // A failed/stale queue must not fake a success or swallow the prompt.
    expect(screen.queryByText(/Queued .* line.* for rework/)).toBeNull();
    expect(screen.getByRole('button', { name: /Request rework for 1 line/ })).toBeTruthy();
  });
});
