import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { HousecatWorkspace } from './HousecatWorkspace';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';

vi.mock('../tm/TMPanel', () => ({ TMPanel: () => <p>TM fixture</p> }));
vi.mock('../qa/QAPanel', () => ({ QAPanel: () => <p>QA fixture</p> }));
vi.mock('../glossary/GlossaryPanel', () => ({ GlossaryPanel: () => <p>Glossary fixture</p> }));
vi.mock('../mt/MTPanel', () => ({ MTPanel: () => <p>MT fixture</p> }));
vi.mock('../notes/NotesPanel', () => ({ NotesPanel: () => <p>Notes fixture</p> }));
vi.mock('../chat/LLMChatPanel', () => ({ LLMChatPanel: () => <p>Chat fixture</p> }));

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
  localStorage.clear();
  useUIStore.setState({ activeRightPanel: 'tm', rightPanelRequestId: 0 });
  useProjectStore.setState({ isTransitioning: false, currentFile: null, currentProject: {
    id: 'dock-fixture', name: 'Dock fixture', source_lang: 'en', target_lang: 'fr', path: 'B:\\fixture', created_at: '', modified_at: '',
    stats: { total_segments: 1, translated_segments: 0, reviewed_segments: 0, approved_segments: 0, total_words: 1, translated_words: 0 },
    settings: { tm_ids: [], glossary_ids: [], mt_enabled: false, auto_propagate: false, match_threshold: 70 },
  } });
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); useProjectStore.setState({ currentProject: null }); });

it('activates separate tool docks through existing commands without remounting the editor', async () => {
  const { container } = render(<HousecatWorkspace theme="light" navigation={<p>Files</p>}><textarea aria-label="Draft" defaultValue="Keep this text" /></HousecatWorkspace>);
  const draft = screen.getByRole('textbox', { name: 'Draft' });
  expect(container.querySelectorAll('[data-dock-panel]')).toHaveLength(8);
  const qa = screen.getByText('QA fixture').closest('article')!;
  await waitFor(() => expect(screen.getByText('TM fixture').closest('article')!.hidden).toBe(false));
  expect(qa.hidden).toBe(true);
  act(() => useUIStore.getState().setActiveRightPanel('qa'));
  await waitFor(() => expect(qa.hidden).toBe(false));
  expect(document.activeElement).toBe(qa);
  expect(screen.getByRole('textbox', { name: 'Draft' })).toBe(draft);
  expect((draft as HTMLTextAreaElement).value).toBe('Keep this text');
  act(() => useUIStore.getState().openConcordanceSearch());
  await waitFor(() => expect(screen.getByText('TM fixture').closest('article')!.hidden).toBe(false));
});
