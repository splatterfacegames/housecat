import { describe, expect, it, vi, beforeEach } from 'vitest';
import { afterEach } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { NewProjectModal } from './NewProjectModal';

const { createProject, importFile, getProjectSessionToken, isImportOperationOwned, closeNewProjectModal, setPendingImportPath, addNotification, openDialog } = vi.hoisted(() => ({
  createProject: vi.fn(), importFile: vi.fn(), getProjectSessionToken: vi.fn(), isImportOperationOwned: vi.fn(), closeNewProjectModal: vi.fn(), setPendingImportPath: vi.fn(), addNotification: vi.fn(), openDialog: vi.fn(),
}));
const projectState = vi.hoisted(() => ({ currentProject: null as { id: string } | null }));

vi.mock('../../stores/projectStore', () => ({
  useProjectStore: Object.assign(
    () => ({ createProject, importFile, getProjectSessionToken, isImportOperationOwned, isLoading: false, error: null }),
    { getState: () => ({ currentProject: projectState.currentProject }) },
  ),
}));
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
    isImportOperationOwned.mockReturnValue(true);
    projectState.currentProject = null;
  });

  it('creates the project, imports the retained file, and clears pending state', async () => {
    render(<NewProjectModal />);
    expect(screen.getByRole('dialog').getAttribute('aria-modal')).toBe('true');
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
    importFile.mockImplementationOnce(async () => {
      projectState.currentProject = { id: 'project-b' };
      return { owned: false, file_id: '', filename: 'dialogue.lua', segment_count: 0, operationToken: '1:1' };
    });
    projectState.currentProject = { id: 'project-a' };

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

  it('does not close for a same-session import completion superseded by a newer import', async () => {
    createProject.mockResolvedValue({ id: 'project-a', operationToken: 1 });
    importFile.mockResolvedValue({ owned: false, file_id: 'file-a', filename: 'dialogue.lua', segment_count: 1, operationToken: '1:1' });
    isImportOperationOwned.mockReturnValue(false);
    projectState.currentProject = { id: 'project-a' };

    render(<NewProjectModal />);
    fireEvent.change(screen.getByPlaceholderText('My Translation Project'), { target: { value: 'LocJAM' } });
    fireEvent.click(screen.getByRole('button', { name: /Browse folders/i }));
    await vi.waitFor(() => expect(screen.getByDisplayValue('C:/project')).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: 'Create project' }));

    await vi.waitFor(() => expect(importFile).toHaveBeenCalledWith('C:/dialogue.lua', { projectId: 'project-a', sessionToken: 1 }));
    expect(isImportOperationOwned).toHaveBeenCalledWith('1:1', 'project-a');
    expect(addNotification).not.toHaveBeenCalled();
    expect(closeNewProjectModal).not.toHaveBeenCalled();
  });
});
