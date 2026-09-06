/**
 * Project Store
 * 
 * Manages project state including the current project, project list,
 * and project files.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { Project, ProjectFile, ImportResult } from '../types';
import { projectApi, fileApi } from '../lib/api';

interface ProjectState {
  // State
  projects: Project[];
  currentProject: Project | null;
  currentFile: ProjectFile | null;
  files: ProjectFile[];
  isLoading: boolean;
  error: string | null;

  // Actions
  loadProjects: () => Promise<void>;
  createProject: (
    name: string,
    sourceLang: string,
    targetLang: string,
    path: string
  ) => Promise<Project>;
  openProject: (id: string) => Promise<void>;
  refreshStats: () => Promise<void>;
  closeProject: () => void;
  updateProject: (project: Project) => Promise<void>;
  deleteProject: (id: string) => Promise<void>;
  
  // File actions
  importFile: (filePath: string) => Promise<ImportResult>;
  reimportFile: (fileId: string) => Promise<ImportResult>;
  refreshFiles: () => Promise<void>;
  selectFile: (file: ProjectFile | null) => void;
  saveProjectFiles: () => Promise<number>;

  // Utility
  clearError: () => void;
}

export const useProjectStore = create<ProjectState>()(
  devtools(
    (set, get) => ({
      // Initial state
      projects: [],
      currentProject: null,
      currentFile: null,
      files: [],
      isLoading: false,
      error: null,

      // Load all projects
      loadProjects: async () => {
        set({ isLoading: true, error: null });
        try {
          const projects = await projectApi.list();
          set({ projects, isLoading: false });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load projects',
            isLoading: false,
          });
        }
      },

      // Create a new project
      createProject: async (name, sourceLang, targetLang, path) => {
        set({ isLoading: true, error: null });
        try {
          const project = await projectApi.create(name, sourceLang, targetLang, path);
          set((state) => ({
            projects: [...state.projects, project],
            currentProject: project,
            currentFile: null,
            files: [], // New project has no files
            isLoading: false,
          }));
          return project;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to create project',
            isLoading: false,
          });
          throw error;
        }
      },

      // Open an existing project
      openProject: async (id) => {
        set({ isLoading: true, error: null });
        try {
          const project = await projectApi.get(id);
          if (project) {
            // Load project files
            const files = await fileApi.list(id);
            set({
              currentProject: project,
              currentFile: null,
              files,
              isLoading: false,
            });
          } else {
            set({
              error: 'Project not found',
              isLoading: false,
            });
          }
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to open project',
            isLoading: false,
          });
        }
      },

      // Close current project
      closeProject: () => {
        set({
          currentProject: null,
          currentFile: null,
          files: [],
        });
      },

      // Update project
      updateProject: async (project) => {
        set({ isLoading: true, error: null });
        try {
          await projectApi.update(project);
          set((state) => ({
            projects: state.projects.map((p) =>
              p.id === project.id ? project : p
            ),
            currentProject:
              state.currentProject?.id === project.id
                ? project
                : state.currentProject,
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to update project',
            isLoading: false,
          });
        }
      },

      // Delete project
      deleteProject: async (id) => {
        set({ isLoading: true, error: null });
        try {
          await projectApi.delete(id);
          set((state) => ({
            projects: state.projects.filter((p) => p.id !== id),
            currentProject:
              state.currentProject?.id === id ? null : state.currentProject,
            isLoading: false,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to delete project',
            isLoading: false,
          });
        }
      },

      // Re-read progress counters after editor mutations.
      refreshStats: async () => {
        const { currentProject } = get();
        if (!currentProject) return;

        try {
          const stats = await projectApi.getStats(currentProject.id);
          set((state) => ({
            currentProject:
              state.currentProject?.id === currentProject.id
                ? { ...state.currentProject, stats }
                : state.currentProject,
            projects: state.projects.map((project) =>
              project.id === currentProject.id ? { ...project, stats } : project
            ),
          }));
        } catch {
          // Keep the last known counters; the next edit or project load retries.
        }
      },

      // Import a file into current project
      importFile: async (filePath) => {
        const { currentProject } = get();
        if (!currentProject) {
          throw new Error('No project open');
        }

        set({ isLoading: true, error: null });
        try {
          const result = await fileApi.import(currentProject.id, filePath);
          // Refresh files list
          const files = await fileApi.list(currentProject.id);
          const importedFile = files.find((file) => file.id === result.file_id);
          set((state) => ({
            files: state.currentProject?.id === currentProject.id ? files : state.files,
            currentFile:
              state.currentProject?.id === currentProject.id && importedFile
                ? importedFile
                : state.currentFile,
            isLoading: false,
          }));
          if (get().currentProject?.id === currentProject.id) {
            await get().refreshStats();
          }
          return result;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to import file',
            isLoading: false,
          });
          throw error;
        }
      },

      // Reimport a file (refresh from disk)
      reimportFile: async (fileId: string) => {
        const { currentProject, currentFile } = get();
        if (!currentProject) {
          throw new Error('No project open');
        }

        set({ isLoading: true, error: null });
        try {
          const result = await fileApi.reimport(fileId);
          // Refresh files list
          const files = await fileApi.list(currentProject.id);
          set({ files, isLoading: false });

          // If this is the currently selected file, we need to trigger a segment reload
          // This is done by the editorStore listening to file changes
          if (currentFile?.id === fileId) {
            // Re-select the file to trigger segment reload
            const updatedFile = files.find(f => f.id === fileId);
            if (updatedFile) {
              set({ currentFile: updatedFile });
            }
          }

          return result;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to reimport file',
            isLoading: false,
          });
          throw error;
        }
      },

      // Refresh files list from backend
      refreshFiles: async () => {
        const { currentProject } = get();
        if (!currentProject) {
          return;
        }

        try {
          const files = await fileApi.list(currentProject.id);
          set({ files });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to refresh files',
          });
        }
      },

      // Select a file
      selectFile: (file) => {
        set({ currentFile: file });
      },

      // Save all project files to disk
      saveProjectFiles: async () => {
        const { currentProject } = get();
        if (!currentProject) {
          return 0;
        }

        try {
          const count = await fileApi.saveProjectFiles(currentProject.id);
          return count;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to save project files',
          });
          return 0;
        }
      },

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'project-store' }
  )
);
