import { describe, expect, it, vi, beforeEach } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { NewProjectModal } from './NewProjectModal';

const { createProject, importFile, closeNewProjectModal, setPendingImportPath, addNotification, openDialog } = vi.hoisted(() => ({
  createProject: vi.fn(), importFile: vi.fn(), closeNewProjectModal: vi.fn(), setPendingImportPath: vi.fn(), addNotification: vi.fn(), openDialog: vi.fn(),
}));

vi.mock('../../stores/projectStore', () => ({ useProjectStore: () => ({ createProject, importFile, isLoading: false, error: null }) }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => ({ closeNewProjectModal, pendingImportPath: 'C:/dialogue.lua', setPendingImportPath, addNotification }) }));
vi.mock('../../lib/tauri', () => ({ openDialog }));

describe('NewProjectModal pending import lifecycle', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    openDialog.mockResolvedValue('C:/project');
    createProject.mockResolvedValue(undefined);
    importFile.mockResolvedValue(undefined);
  });

  it('creates the project, imports the retained file, and clears pending state', async () => {
    render(<NewProjectModal />);
    fireEvent.change(screen.getByPlaceholderText('My Translation Project'), { target: { value: 'LocJAM' } });
    fireEvent.click(screen.getByRole('button', { name: /Browse folders/i }));
    await vi.waitFor(() => expect(screen.getByDisplayValue('C:/project')).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: 'Create project' }));
    await vi.waitFor(() => expect(importFile).toHaveBeenCalledWith('C:/dialogue.lua'));
    expect(setPendingImportPath).toHaveBeenCalledWith(null);
    expect(closeNewProjectModal).toHaveBeenCalled();
  });

  it('clears pending state when cancelled', () => {
    render(<NewProjectModal />);
    fireEvent.click(screen.getAllByRole('button', { name: 'Cancel' }).at(-1)!);
    expect(setPendingImportPath).toHaveBeenCalledWith(null);
    expect(closeNewProjectModal).toHaveBeenCalled();
    expect(createProject).not.toHaveBeenCalled();
  });
});
