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
  closeProject: () => void;
  updateProject: (project: Project) => Promise<void>;
  deleteProject: (id: string) => Promise<void>;
  
  // File actions
  importFile: (content: string, filename?: string) => Promise<ImportResult>;
  selectFile: (file: ProjectFile | null) => void;
  loadFiles: () => Promise<void>;
  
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
            set({
              currentProject: project,
              currentFile: null,
              files: [], // TODO: Load files from backend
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

      // Import a file into current project (web version - takes content directly)
      importFile: async (content: string, filename?: string) => {
        const { currentProject } = get();
        if (!currentProject) {
          throw new Error('No project open');
        }

        set({ isLoading: true, error: null });
        try {
          const result = await projectApi.importFile(
            currentProject.id,
            content,
            filename || 'imported.txt'
          );
          // Refresh files list
          const files = await projectApi.getFiles(currentProject.id);
          set({ files, isLoading: false });
          return result;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to import file',
            isLoading: false,
          });
          throw error;
        }
      },

      // Select a file
      selectFile: (file) => {
        set({ currentFile: file });
      },

      // Load files for current project
      loadFiles: async () => {
        const { currentProject } = get();
        if (!currentProject) return;

        try {
          const files = await projectApi.getFiles(currentProject.id);
          set({ files });
        } catch (error) {
          console.error('Failed to load files:', error);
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
