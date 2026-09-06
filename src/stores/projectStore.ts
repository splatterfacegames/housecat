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
import { useEditorStore } from './editorStore';

let transitionQueue: Promise<unknown> = Promise.resolve();
let projectGeneration = 0;
let filesRequest = 0;
let statsRequest = 0;
let projectsRequest = 0;
let activeLoads = 0;

function beginLoading(): () => void {
  activeLoads += 1;
  useProjectStore.setState({ isLoading: true, error: null });
  return () => {
    activeLoads -= 1;
    useProjectStore.setState({ isLoading: activeLoads > 0 });
  };
}

export interface ProjectTransition {
  fromProjectId: string | null;
  toProjectId: string | null;
  kind: 'open' | 'create' | 'close' | 'delete';
}

const beforeProjectTransition = new Set<(transition: ProjectTransition) => Promise<void>>();

/** Release app-owned sessions after persistence, before replacing the project.
 * A failed create/delete may require the session owner to reconnect the old project.
 */
export function registerBeforeProjectTransition(hook: (transition: ProjectTransition) => Promise<void>): () => void {
  beforeProjectTransition.add(hook);
  return () => { beforeProjectTransition.delete(hook); };
}

function serializeTransition<T>(operation: () => Promise<T>): Promise<T> {
  const result = transitionQueue.then(async () => {
    useProjectStore.setState({ isTransitioning: true });
    try { return await operation(); }
    finally { useProjectStore.setState({ isTransitioning: false }); }
  });
  transitionQueue = result.catch(() => {});
  return result;
}

function assertDraftSaved(): void {
  if (useEditorStore.getState().isDirty) {
    throw new Error('Save the current draft before changing projects');
  }
}

async function prepareTransition(kind: ProjectTransition['kind'], toProjectId: string | null): Promise<void> {
  if (!await useEditorStore.getState().saveSegment()) {
    throw new Error(useEditorStore.getState().error || 'Failed to save the current draft');
  }
  assertDraftSaved();
  const transition = { kind, fromProjectId: useProjectStore.getState().currentProject?.id ?? null, toProjectId };
  for (const hook of beforeProjectTransition) {
    await hook(transition);
    assertDraftSaved();
  }
  projectGeneration += 1;
}

interface ProjectState {
  // State
  projects: Project[];
  currentProject: Project | null;
  currentFile: ProjectFile | null;
  files: ProjectFile[];
  isLoading: boolean;
  isTransitioning: boolean;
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
  closeProject: () => Promise<void>;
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
      isTransitioning: false,
      error: null,

      // Load all projects
      loadProjects: async () => {
        const request = ++projectsRequest;
        const finishLoading = beginLoading();
        try {
          const projects = await projectApi.list();
          if (request !== projectsRequest) return;
          set({ projects });
        } catch (error) {
          if (request !== projectsRequest) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to load projects',
          });
        } finally {
          finishLoading();
        }
      },

      // Create a new project
      createProject: (name, sourceLang, targetLang, path) => serializeTransition(async () => {
        set({ error: null });
        try {
          await prepareTransition('create', null);
          const project = await projectApi.create(name, sourceLang, targetLang, path);
          assertDraftSaved();
          projectsRequest += 1;
          set((state) => ({
            projects: [...state.projects, project],
            currentProject: project,
            currentFile: null,
            files: [], // New project has no files
          }));
          return project;
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to create project',
          });
          throw error;
        }
      }),

      // Open an existing project
      openProject: (id) => serializeTransition(async () => {
        if (get().currentProject?.id === id) return;
        set({ error: null });
        try {
          const project = await projectApi.get(id);
          if (project) {
            // Load project files
            const files = await fileApi.list(id);
            await prepareTransition('open', id);
            assertDraftSaved();
            set({
              currentProject: project,
              currentFile: null,
              files,
            });
          } else {
            set({
              error: 'Project not found',
            });
          }
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to open project',
          });
        }
      }),

      // Close current project
      closeProject: () => serializeTransition(async () => {
        set({ error: null });
        try {
          await prepareTransition('close', null);
          set({ currentProject: null, currentFile: null, files: [] });
        } catch (error) {
          set({ error: error instanceof Error ? error.message : 'Failed to close project' });
        }
      }),

      // Update project
      updateProject: async (project) => {
        const finishLoading = beginLoading();
        try {
          await projectApi.update(project);
          projectsRequest += 1;
          set((state) => ({
            projects: state.projects.map((p) =>
              p.id === project.id ? project : p
            ),
            currentProject:
              state.currentProject?.id === project.id
                ? project
                : state.currentProject,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to update project',
          });
        } finally {
          finishLoading();
        }
      },

      // Delete project
      deleteProject: (id) => serializeTransition(async () => {
        set({ error: null });
        try {
          if (get().currentProject?.id === id) await prepareTransition('delete', null);
          await projectApi.delete(id);
          projectsRequest += 1;
          set((state) => ({
            projects: state.projects.filter((p) => p.id !== id),
            currentProject:
              state.currentProject?.id === id ? null : state.currentProject,
            currentFile: state.currentProject?.id === id ? null : state.currentFile,
            files: state.currentProject?.id === id ? [] : state.files,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to delete project',
          });
        }
      }),

      // Re-read progress counters after editor mutations.
      refreshStats: async () => {
        const generation = projectGeneration;
        const request = ++statsRequest;
        const { currentProject } = get();
        if (!currentProject) return;

        try {
          const stats = await projectApi.getStats(currentProject.id);
          if (generation !== projectGeneration || request !== statsRequest) return;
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
        const generation = projectGeneration;
        let request: number | null = null;
        const { currentProject } = get();
        if (!currentProject) {
          throw new Error('No project open');
        }

        const finishLoading = beginLoading();
        try {
          const result = await fileApi.import(currentProject.id, filePath);
          if (generation !== projectGeneration || get().currentProject?.id !== currentProject.id) return result;
          // Refresh files list
          request = ++filesRequest;
          const files = await fileApi.list(currentProject.id);
          if (generation !== projectGeneration || request !== filesRequest) return result;
          const importedFile = files.find((file) => file.id === result.file_id);
          set((state) => ({
            files: state.currentProject?.id === currentProject.id ? files : state.files,
            currentFile:
              state.currentProject?.id === currentProject.id && importedFile
                ? importedFile
                : state.currentFile,
          }));
          if (get().currentProject?.id === currentProject.id) {
            await get().refreshStats();
          }
          return result;
        } catch (error) {
          if (generation !== projectGeneration || (request !== null && request !== filesRequest)) throw error;
          set({
            error: error instanceof Error ? error.message : 'Failed to import file',
          });
          throw error;
        } finally {
          finishLoading();
        }
      },

      // Reimport a file (refresh from disk)
      reimportFile: async (fileId: string) => {
        const generation = projectGeneration;
        let request: number | null = null;
        const { currentProject, currentFile } = get();
        if (!currentProject) {
          throw new Error('No project open');
        }

        const finishLoading = beginLoading();
        try {
          const result = await fileApi.reimport(fileId);
          if (generation !== projectGeneration || get().currentProject?.id !== currentProject.id) return result;
          // Refresh files list
          request = ++filesRequest;
          const files = await fileApi.list(currentProject.id);
          if (generation !== projectGeneration || request !== filesRequest || get().currentProject?.id !== currentProject.id) return result;
          set({ files });

          // If this is the currently selected file, we need to trigger a segment reload
          // This is done by the editorStore listening to file changes
          if (currentFile?.id === fileId && get().currentFile?.id === fileId) {
            // Re-select the file to trigger segment reload
            const updatedFile = files.find(f => f.id === fileId);
            if (updatedFile) {
              set({ currentFile: updatedFile });
            }
          }

          return result;
        } catch (error) {
          if (generation !== projectGeneration || (request !== null && request !== filesRequest)) throw error;
          set({
            error: error instanceof Error ? error.message : 'Failed to reimport file',
          });
          throw error;
        } finally {
          finishLoading();
        }
      },

      // Refresh files list from backend
      refreshFiles: async () => {
        const generation = projectGeneration;
        const request = ++filesRequest;
        const { currentProject } = get();
        if (!currentProject) {
          return;
        }

        try {
          const files = await fileApi.list(currentProject.id);
          if (generation !== projectGeneration || request !== filesRequest || get().currentProject?.id !== currentProject.id) return;
          set({ files });
        } catch (error) {
          if (generation !== projectGeneration || request !== filesRequest) return;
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
