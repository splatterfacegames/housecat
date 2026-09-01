import { describe, expect, it, vi, beforeEach } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { WelcomeView } from './WelcomeView';

const openNewProjectModal = vi.fn();
const openImportFileModal = vi.fn();
const openNewTmModal = vi.fn();

vi.mock('../../stores/projectStore', () => ({
  useProjectStore: () => ({ projects: [], openProject: vi.fn() }),
}));

vi.mock('../../stores/uiStore', () => ({
  useUIStore: () => ({ openNewProjectModal, openImportFileModal, openNewTmModal }),
}));

describe('WelcomeView empty state', () => {
  beforeEach(() => {
    openNewProjectModal.mockClear();
    openImportFileModal.mockClear();
    openNewTmModal.mockClear();
  });

  it('explains the HouseCat workflow and offers project, file, and Master TM actions', () => {
    render(<WelcomeView />);

    expect(screen.getByText(/Your files stay local/i)).toBeTruthy();
    expect(screen.getByText(/Master TM/i)).toBeTruthy();
    expect(screen.getByText(/Project TM/i)).toBeTruthy();
    expect(screen.getByRole('button', { name: /Create project/i })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Import a file/i })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Set up Master TM/i })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /Import a file/i }));
    fireEvent.click(screen.getByRole('button', { name: /Set up Master TM/i }));
    expect(openImportFileModal).toHaveBeenCalledOnce();
    expect(openNewTmModal).toHaveBeenCalledOnce();
  });
});
