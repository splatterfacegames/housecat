import { describe, expect, it, vi, beforeEach } from 'vitest';
import { afterEach } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { NewProjectModal } from './NewProjectModal';

const { createProject, importFile, getProjectSessionToken, closeNewProjectModal, setPendingImportPath, addNotification, openDialog } = vi.hoisted(() => ({
  createProject: vi.fn(), importFile: vi.fn(), getProjectSessionToken: vi.fn(), closeNewProjectModal: vi.fn(), setPendingImportPath: vi.fn(), addNotification: vi.fn(), openDialog: vi.fn(),
}));

vi.mock('../../stores/projectStore', () => ({ useProjectStore: () => ({ createProject, importFile, getProjectSessionToken, isLoading: false, error: null }) }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => ({ closeNewProjectModal, pendingImportPath: 'C:/dialogue.lua', setPendingImportPath, addNotification }) }));
vi.mock('../../lib/tauri', () => ({ openDialog }));

afterEach(cleanup);

describe('NewProjectModal pending import lifecycle', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    openDialog.mockResolvedValue('C:/project');
    createProject.mockResolvedValue(undefined);
    importFile.mockResolvedValue(undefined);
    getProjectSessionToken.mockReturnValue(1);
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

  it('keeps close controls disabled until deferred creation and import finish', async () => {
    let resolveCreate!: () => void;
    let resolveImport!: () => void;
    createProject.mockReturnValueOnce(new Promise<void>(resolve => { resolveCreate = resolve; }));
    importFile.mockReturnValueOnce(new Promise<void>(resolve => { resolveImport = resolve; }));

    render(<NewProjectModal />);
    fireEvent.change(screen.getByPlaceholderText('My Translation Project'), { target: { value: 'LocJAM' } });
    fireEvent.click(screen.getByRole('button', { name: /Browse folders/i }));
    await vi.waitFor(() => expect(screen.getByDisplayValue('C:/project')).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: 'Create project' }));
    await vi.waitFor(() => expect(createProject).toHaveBeenCalled());

    const cancel = screen.getAllByRole('button', { name: 'Cancel' }).at(-1)!;
    expect((cancel as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(cancel);
    expect(closeNewProjectModal).not.toHaveBeenCalled();

    resolveCreate();
    await vi.waitFor(() => expect(importFile).toHaveBeenCalledWith('C:/dialogue.lua'));
    expect(closeNewProjectModal).not.toHaveBeenCalled();
    resolveImport();
    await vi.waitFor(() => expect(closeNewProjectModal).toHaveBeenCalled());
  });

  it('does not toast or close after a retained import is invalidated by a project switch', async () => {
    createProject.mockResolvedValue({ id: 'project-a' });
    importFile.mockResolvedValue({ owned: false, file_id: '', filename: 'dialogue.lua', segment_count: 0, operationToken: '1:1' });

    render(<NewProjectModal />);
    fireEvent.change(screen.getByPlaceholderText('My Translation Project'), { target: { value: 'LocJAM' } });
    fireEvent.click(screen.getByRole('button', { name: /Browse folders/i }));
    await vi.waitFor(() => expect(screen.getByDisplayValue('C:/project')).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: 'Create project' }));

    await vi.waitFor(() => expect(importFile).toHaveBeenCalledWith('C:/dialogue.lua', { projectId: 'project-a', sessionToken: 1 }));
    expect(addNotification).not.toHaveBeenCalled();
    expect(closeNewProjectModal).not.toHaveBeenCalled();
    expect(setPendingImportPath).not.toHaveBeenCalledWith(null);
  });
});
