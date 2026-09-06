import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { WelcomeView } from './WelcomeView';

const openNewProjectModal = vi.fn();
const openImportFileModal = vi.fn();
const openNewTmModal = vi.fn();
const openProject = vi.fn();
const project = { id: 'sample', name: 'Sample game', source_lang: 'en', target_lang: 'ja', modified_at: '2026-09-06', stats: { total_segments: 100, translated_segments: 30 } };
let projects: typeof project[] = [];

afterEach(cleanup);

vi.mock('../../stores/projectStore', () => ({
  useProjectStore: () => ({ projects, openProject }),
}));

vi.mock('../../stores/uiStore', () => ({
  useUIStore: () => ({ openNewProjectModal, openImportFileModal, openNewTmModal }),
}));

describe('WelcomeView empty state', () => {
  beforeEach(() => {
    openNewProjectModal.mockClear();
    openImportFileModal.mockClear();
    openNewTmModal.mockClear();
    openProject.mockClear();
    projects = [];
  });

  it('names project actions and exposes the star toggle state without inert buttons', () => {
    projects = [project];
    render(<WelcomeView />);
    const star = screen.getByRole('button', { name: 'Star Sample game' });
    expect(star.getAttribute('aria-pressed')).toBe('false');
    star.focus();
    fireEvent.click(star);
    expect(star.getAttribute('aria-pressed')).toBe('true');
    expect(document.activeElement).toBe(star);
    fireEvent.click(star);
    expect(star.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(screen.getByRole('button', { name: 'Open project Sample game' }));
    expect(openProject).toHaveBeenCalledWith('sample');
    expect(screen.queryAllByRole('button', { name: '' })).toHaveLength(0);
    expect(screen.getAllByRole('button')).toHaveLength(4);
  });

  it('explains the HouseCat workflow and offers project, file, and Master TM actions', () => {
    render(<WelcomeView />);

    expect(screen.getByText(/Your files stay local/i)).toBeTruthy();
    expect(screen.getByText('Master TM + Project TM')).toBeTruthy();
    expect(screen.getAllByRole('button', { name: /Create project/i })).toHaveLength(2);
    expect(screen.getAllByRole('button', { name: /Import a file/i })).toHaveLength(2);
    expect(screen.getByRole('button', { name: /Set up Master TM/i })).toBeTruthy();

    fireEvent.click(screen.getAllByRole('button', { name: /Import a file/i })[0]!);
    fireEvent.click(screen.getByRole('button', { name: /Set up Master TM/i }));
    expect(openImportFileModal).toHaveBeenCalledOnce();
    expect(openNewTmModal).toHaveBeenCalledOnce();
  });
});
