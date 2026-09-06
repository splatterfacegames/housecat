import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { NewProjectModal } from './NewProjectModal';
import { SettingsModal } from './SettingsModal';
import { ImportFileModal } from './ImportFileModal';
import { ExportFileModal } from './ExportFileModal';
import { useSettingsStore } from '../../stores/settingsStore';

const mocks = vi.hoisted(() => ({ close: vi.fn(), create: vi.fn(), importFile: vi.fn(), open: vi.fn(), transitioning: false }));
vi.mock('../../lib/tauri', () => ({ openDialog: mocks.open, saveDialog: mocks.open }));
vi.mock('../../stores/uiStore', () => ({ useUIStore: () => ({
  closeNewProjectModal: mocks.close, closeSettingsModal: mocks.close,
  closeImportFileModal: mocks.close, addNotification: vi.fn(),
}) }));
vi.mock('../../stores/projectStore', () => ({ useProjectStore: () => ({
  currentProject: { id: 'project' }, createProject: mocks.create, importFile: mocks.importFile, isLoading: false, isTransitioning: mocks.transitioning, error: null,
}) }));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.transitioning = false;
  useSettingsStore.setState(state => ({ settings: { ...state.settings, theme: 'light', preferred_languages: ['en', 'de'] } }));
});
afterEach(cleanup);

describe('Actual application modal shells', () => {
  it('Export file contains keyboard focus and closes with Escape', () => {
    render(<ExportFileModal fileId="file" filename="strings.xml" onClose={mocks.close} />);
    const dialog = screen.getByRole('dialog', { name: 'Export file' });
    const exportButton = screen.getByRole('button', { name: 'Export' });
    exportButton.focus();
    fireEvent.keyDown(exportButton, { key: 'Tab' });
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Close modal' }));
    expect(screen.getByText('strings.xml')).toBeTruthy();
    fireEvent.keyDown(dialog, { key: 'Escape' });
    expect(mocks.close).toHaveBeenCalledOnce();
  });
  for (const [name, Component] of [['Create project', NewProjectModal], ['Settings', SettingsModal], ['Import file', ImportFileModal]] as const) {
    it(`${name} is a named dialog with keyboard containment and Escape dismissal`, () => {
      render(<Component />);
      const dialog = screen.getByRole('dialog', { name });
      const firstControl = name === 'Settings'
        ? screen.getByRole('searchbox', { name: 'Search settings' })
        : screen.getByRole('button', { name: 'Close modal' });
      const buttons = Array.from(dialog.querySelectorAll<HTMLButtonElement>('button')).filter(button => !button.disabled);
      const last = buttons.at(-1)!;
      last.focus();
      fireEvent.keyDown(last, { key: 'Tab' });
      expect(document.activeElement).toBe(firstControl);
      fireEvent.keyDown(firstControl, { key: 'Escape' });
      expect(mocks.close).toHaveBeenCalledOnce();
    });
  }

  it('preserves the real project form and create action', async () => {
    mocks.open.mockResolvedValue('C:/projects/example');
    render(<NewProjectModal />);
    fireEvent.change(screen.getByLabelText('Project Name'), { target: { value: 'Example' } });
    fireEvent.click(screen.getByRole('button', { name: 'Browse folders' }));
    await screen.findByDisplayValue('C:/projects/example');
    fireEvent.click(screen.getByRole('button', { name: 'Create project' }));
    expect(mocks.create).toHaveBeenCalledWith('Example', 'en', 'de', 'C:/projects/example');
  });

  it('prevents another creation from the modal while a project transition is pending', async () => {
    mocks.transitioning = true;
    mocks.open.mockResolvedValue('B:\\projects\\example');
    render(<NewProjectModal />);
    fireEvent.change(screen.getByLabelText('Project Name'), { target: { value: 'Example' } });
    fireEvent.click(screen.getByRole('button', { name: 'Browse folders' }));
    await screen.findByDisplayValue('B:\\projects\\example');
    const create = screen.getByRole('button', { name: /Create project|Creating/ });
    expect((create as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(create);
    expect(mocks.create).not.toHaveBeenCalled();
  });

  it('cancels an actual Settings theme preview through Escape', () => {
    render(<SettingsModal />);
    fireEvent.change(screen.getByLabelText('Theme'), { target: { value: 'dark' } });
    expect(document.documentElement.getAttribute('data-theme')).toBe('dark');
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(document.documentElement.getAttribute('data-theme')).toBe('light');
    expect(mocks.close).toHaveBeenCalledOnce();
  });
});
