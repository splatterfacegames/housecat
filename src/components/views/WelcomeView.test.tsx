import { describe, expect, it, vi, beforeEach } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { WelcomeView } from './WelcomeView';

const openNewProjectModal = vi.fn();
const openNewTmModal = vi.fn();
vi.mock('../../stores/projectStore', () => ({ useProjectStore: () => ({ projects: [], openProject: vi.fn() }) }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => ({ openNewProjectModal, openNewTmModal }) }));

describe('WelcomeView empty state', () => {
  beforeEach(() => { openNewProjectModal.mockClear(); openNewTmModal.mockClear(); });
  it('explains the model and offers import and Master TM setup', () => {
    render(<WelcomeView />);
    expect(screen.getByText(/Your files stay local/i)).toBeTruthy();
    expect(screen.getByText(/Master TM/i)).toBeTruthy();
    fireEvent.click(screen.getAllByRole('button', { name: /Import a file/i }).at(-1)!);
    fireEvent.click(screen.getByRole('button', { name: /Set up Master TM/i }));
    expect(openNewProjectModal).toHaveBeenCalled();
    expect(openNewTmModal).toHaveBeenCalled();
    expect(openNewTmModal).toHaveBeenCalledWith('master');
  });
});
