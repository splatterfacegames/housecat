import { describe, expect, it, vi, beforeEach } from 'vitest';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { StrictMode } from 'react';
import { WelcomeView } from './WelcomeView';
const { openDialog, openNewProjectModal, setPendingImportPath, openNewTmModal } = vi.hoisted(() => ({
  openDialog: vi.fn(), openNewProjectModal: vi.fn(), setPendingImportPath: vi.fn(), openNewTmModal: vi.fn(),
}));
vi.mock('../../stores/projectStore', () => ({ useProjectStore: () => ({ projects: [], openProject: vi.fn() }) }));
vi.mock('../../lib/tauri', () => ({ openDialog }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => ({ openNewProjectModal, openNewTmModal, setPendingImportPath }) }));

describe('WelcomeView empty state', () => {
  beforeEach(() => { openDialog.mockReset(); openDialog.mockResolvedValue('C:/locjam/dialogue.lua'); openNewProjectModal.mockClear(); openNewTmModal.mockClear(); setPendingImportPath.mockClear(); });
  it('explains the model and offers import and Master TM setup', async () => {
    render(<WelcomeView />);
    expect(screen.getByText(/Your files stay local/i)).toBeTruthy();
    expect(screen.getByText('Master TM + Project TM')).toBeTruthy();
    await act(async () => { fireEvent.click(screen.getAllByRole('button', { name: /Import a file/i }).at(-1)!); });
    fireEvent.click(screen.getByRole('button', { name: /Set up Master TM/i }));
    expect(openNewProjectModal).toHaveBeenCalled();
    expect(openNewTmModal).toHaveBeenCalled();
    expect(openNewTmModal).toHaveBeenCalledWith('master');
  });

  it('retains the selected file before opening project creation', async () => {
    openDialog.mockResolvedValue('C:/locjam/dialogue.lua');
    render(<WelcomeView />);
    await act(async () => { fireEvent.click(screen.getAllByRole('button', { name: /Import a file/i }).at(-1)!); });
    await vi.waitFor(() => expect(setPendingImportPath).toHaveBeenCalledWith('C:/locjam/dialogue.lua'));
    expect(openNewProjectModal).toHaveBeenCalled();
  });

  it('keeps the picker owned after StrictMode effect replay', async () => {
    let resolvePicker!: (path: string) => void;
    openDialog.mockReturnValueOnce(new Promise<string>(resolve => { resolvePicker = resolve; }));
    render(<StrictMode><WelcomeView /></StrictMode>);
    fireEvent.click(screen.getAllByRole('button', { name: /Import a file/i }).at(-1)!);
    resolvePicker('C:/strict/dialogue.lua');
    await vi.waitFor(() => expect(setPendingImportPath).toHaveBeenCalledWith('C:/strict/dialogue.lua'));
    expect(openNewProjectModal).toHaveBeenCalledTimes(1);
  });
});
