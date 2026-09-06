import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { VoiceView } from './VoiceView';
import { UnattributedSpeakersPanel } from './UnattributedSpeakersPanel';
import { MarkPhaseBoundaryDialog } from '../editor/MarkPhaseBoundaryDialog';
import type { Segment } from '../../types';
const state = vi.hoisted(() => ({
  characters: [{ id: 'c', name: 'Miyako', key: 'miyako', is_placeholder: false }],
  phasesByCharacter: { c: [{ id: 'phase', name: 'Act two', phase_index: 1 }] },
  unattributed: [{ speaker_raw: 'VOICE', count: 3 }], isLoading: false, error: null,
  setProjectId: vi.fn(), reload: vi.fn(), createCharacter: vi.fn(), createPhase: vi.fn(),
  loadUnattributed: vi.fn(), mapSpeakerToCharacter: vi.fn(() => new Promise<never>(() => {})),
  loadPhases: vi.fn(), markBoundary: vi.fn(() => new Promise<never>(() => {})),
}));
vi.mock('../../stores/voiceStore', () => ({ useVoiceStore: (selector: (value: typeof state) => unknown) => selector(state) }));
vi.mock('../../stores/projectStore', () => ({ useProjectStore: (selector: (value: { currentProject: { id: string } }) => unknown) => selector({ currentProject: { id: 'p' } }) }));
vi.mock('./PhaseTimeline', () => ({ PhaseTimeline: () => <div>Timeline</div> }));
beforeEach(() => vi.clearAllMocks());
afterEach(cleanup);
it('uses shared voice buttons while keeping reload and tab actions', () => {
  render(<VoiceView />);
  const reload = screen.getByRole('button', { name: 'Reload characters, phases and boundaries' });
  expect(reload.classList.contains('atelier-button')).toBe(true);
  fireEvent.click(reload); expect(state.reload).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole('button', { name: 'Unattributed speakers (1)' }));
  expect(screen.getByText('1 unattributed speaker tag')).toBeTruthy();
});
it('maps a selected speaker with shared controls and preserves alias scope', async () => {
  render(<UnattributedSpeakersPanel />);
  const select = screen.getByRole('combobox'); expect(select.classList.contains('atelier-input')).toBe(true);
  fireEvent.change(select, { target: { value: 'c' } });
  fireEvent.click(screen.getByRole('checkbox'));
  fireEvent.click(screen.getByRole('button', { name: 'Map 3' }));
  await waitFor(() => expect(state.mapSpeakerToCharacter).toHaveBeenCalledWith({ alias: 'VOICE', characterId: 'c', projectOnly: false }));
});
it('requires explicit shared character and phase choices and preserves the boundary anchor', async () => {
  const segment = { id: 'segment', file_id: 'file', segment_number: 4, source: 'Anchor line', metadata: { properties: {} } } as Segment;
  render(<MarkPhaseBoundaryDialog isOpen onClose={vi.fn()} segment={segment} />);
  const character = screen.getByLabelText('Character (required)');
  expect(character.classList.contains('atelier-input')).toBe(true);
  const mark = screen.getByRole('button', { name: 'Mark boundary' }) as HTMLButtonElement;
  expect(mark.disabled).toBe(true);
  fireEvent.change(character, { target: { value: 'c' } });
  fireEvent.change(screen.getByLabelText('Phase that starts here (required)'), { target: { value: 'phase' } });
  fireEvent.change(screen.getByLabelText('Note'), { target: { value: ' Reveal ' } });
  fireEvent.click(mark);
  await waitFor(() => expect(state.markBoundary).toHaveBeenCalledWith({ fileId: 'file', characterId: 'c', phaseId: 'phase', fromSegmentId: 'segment', note: 'Reveal', decidedBy: 'human' }));
});
it('keeps the character name and phase count in one row with a shrinkable name', () => {
  render(<VoiceView />);
  const count = screen.getByTitle('1 phase');
  const name = screen.getAllByText('Miyako').find(node => node.tagName === 'SPAN')!;
  expect(count.parentElement).toBe(name.parentElement);
  expect(count.parentElement?.style.display).toBe('flex');
  expect(name.style.minWidth).toBe('0');
});
