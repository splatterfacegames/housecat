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
import type { ProjectStats } from '../types';
import { errorMessage } from '../lib/errors';
import { useTmStore } from './tmStore';
import { useEditorStore } from './editorStore';

export interface ProjectProgress { segment: number; word: number; }

let projectOpenRequestToken = 0;
let projectListRequestToken = 0;
let projectFileRequestToken = 0;

export const deriveProjectProgress = (stats: ProjectStats): ProjectProgress => ({
  segment: stats.total_segments === 0 ? 0 : stats.translated_segments / stats.total_segments * 100,
  word: stats.total_words === 0 ? 0 : stats.translated_words / stats.total_words * 100,
});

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
  selectFile: (file: ProjectFile | null) => void;
  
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
        const requestToken = ++projectListRequestToken;
        set({ isLoading: true, error: null });
        try {
          const projects = await projectApi.list();
          if (requestToken !== projectListRequestToken) return;
          set({ projects, isLoading: false });
        } catch (error) {
          if (requestToken !== projectListRequestToken) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to load projects',
            isLoading: false,
          });
        }
      },

      // Create a new project
      createProject: async (name, sourceLang, targetLang, path) => {
        const requestToken = ++projectOpenRequestToken;
        projectListRequestToken += 1;
        projectFileRequestToken += 1;
        // Invalidate the editor before the new project becomes visible. This
        // keeps a late segment/context completion from authorizing the old
        // project's rows during the transition.
        useEditorStore.getState().clearSelectionOwnership();
        useTmStore.getState().clearMatches();
        set({ isLoading: true, error: null });
        try {
          const project = await projectApi.create(name, sourceLang, targetLang, path);
          if (requestToken !== projectOpenRequestToken) throw new Error('Project creation superseded');
          set((state) => ({
            projects: [...state.projects, project],
            currentProject: project,
            currentFile: null,
            files: [], // New project has no files
            isLoading: false,
          }));
          return project;
        } catch (error) {
          if (requestToken !== projectOpenRequestToken) throw error;
          set({
            error: error instanceof Error ? error.message : 'Failed to create project',
            isLoading: false,
          });
          throw error;
        }
      },

      // Open an existing project
      openProject: async (id) => {
        const requestToken = ++projectOpenRequestToken;
        projectListRequestToken += 1;
        projectFileRequestToken += 1;
        // Opening a project is a synchronous ownership boundary even though
        // fetching the project/files is asynchronous.
        useEditorStore.getState().clearSelectionOwnership();
        useTmStore.getState().clearMatches();
        set({ isLoading: true, error: null });
        try {
          const project = await projectApi.get(id);
          if (project) {
            if (requestToken !== projectOpenRequestToken) return;
            // Load project files
            const files = await fileApi.list(id);
            if (requestToken !== projectOpenRequestToken) return;
            set({
              currentProject: project,
              currentFile: null,
              files,
              isLoading: false,
            });
          } else {
            if (requestToken !== projectOpenRequestToken) return;
            set({
              error: 'Project not found',
              isLoading: false,
            });
          }
        } catch (error) {
          if (requestToken !== projectOpenRequestToken) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to open project',
            isLoading: false,
          });
        }
      },

      // Close current project
      closeProject: () => {
        projectOpenRequestToken += 1;
        projectListRequestToken += 1;
        projectFileRequestToken += 1;
        // Teardown invalidates any pending TM result before the editor view is
        // unmounted; stale buttons/shortcuts must not remain actionable.
        useTmStore.getState().clearMatches();
        useEditorStore.getState().clearSelectionOwnership();
        set({
          currentProject: null,
          currentFile: null,
          files: [],
          isLoading: false,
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

      // Re-read progress counters for the open project
      refreshStats: async () => {
        const { currentProject } = get();
        if (!currentProject) return;
        try {
          const stats = await projectApi.getStats(currentProject.id);
          set((state) => ({
            currentProject:
              state.currentProject && state.currentProject.id === currentProject.id
                ? { ...state.currentProject, stats }
                : state.currentProject,
            projects: state.projects.map((p) =>
              p.id === currentProject.id ? { ...p, stats } : p
            ),
          }));
        } catch {
          // Progress display is non-critical; keep the previous counters
        }
      },

      // Import a file into current project
      importFile: async (filePath) => {
        const { currentProject } = get();
        if (!currentProject) {
          throw new Error('No project open');
        }

        const projectId = currentProject.id;
        const requestToken = ++projectFileRequestToken;
        const ownsRequest = () =>
          requestToken === projectFileRequestToken &&
          get().currentProject?.id === projectId;

        set({ isLoading: true, error: null });
        try {
          const result = await fileApi.import(projectId, filePath);
          // Refresh files list
          const files = await fileApi.list(projectId);
          if (!ownsRequest()) return result;
          if (files.some(file => file.project_id !== projectId)) {
            set({ files: [], isLoading: false, error: 'Loaded files belong to another project' });
            return result;
          }
          set({ files, isLoading: false });
          return result;
        } catch (error) {
          if (!ownsRequest()) throw error;
          set({
            error: `${filePath.split(/[\\/]/).pop() || filePath}: ${errorMessage(error, 'Failed to import file')}`,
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

        const projectId = currentProject.id;
        const requestToken = ++projectFileRequestToken;
        const ownsRequest = () =>
          requestToken === projectFileRequestToken &&
          get().currentProject?.id === projectId;

        set({ isLoading: true, error: null });
        try {
          const result = await fileApi.reimport(fileId);
          // Refresh files list
          const files = await fileApi.list(projectId);
          if (!ownsRequest()) return result;
          if (files.some(file => file.project_id !== projectId)) {
            set({ files: [], isLoading: false, error: 'Loaded files belong to another project' });
            return result;
          }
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
          if (!ownsRequest()) throw error;
          set({
            error: error instanceof Error ? error.message : 'Failed to reimport file',
            isLoading: false,
          });
          throw error;
        }
      },

      // Select a file
      selectFile: (file) => {
        projectFileRequestToken += 1;
        const activeProject = get().currentProject;
        useEditorStore.getState().clearSelectionOwnership();
        useTmStore.getState().clearMatches();
        if (!file || !activeProject || file.project_id !== activeProject.id) {
          set({ currentFile: null, isLoading: false });
          return;
        }
        set({ currentFile: file, isLoading: false });
      },

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'project-store' }
  )
);
