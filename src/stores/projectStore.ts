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

export type ImportOperationResult = ImportResult & {
  /** True only for the invocation that still owns the active project/file UI. */
  owned: boolean;
  operationToken: string;
};
export type ImportRequestOwner = { projectId: string; sessionToken: number };

export interface ProjectProgress { segment: number; word: number; }

let projectOpenRequestToken = 0;
let projectListRequestToken = 0;
let projectFileRequestToken = 0;
let projectFileOperationsPending = 0;
let projectPendingOperations = 0;
// Refresh queues belong to a project session, not merely a project ID. A
// detached A-session refresh must never block a later A session after
// A→B→A, even though the durable project identity is the same.
const fileRefreshTails = new Map<string, Promise<ProjectFile[]>>();
const fileDurableCompletionVersions = new Map<string, number>();
// List reads must not roll back a successful durable project mutation that
// started after the read.  This is intentionally separate from list ordering.
let projectMutationRequestToken = 0;
let projectDurableCompletionToken = 0;

function refreshProjectFilesAfterMutation(projectId: string, projectOwnerToken: number, completionVersion: number): Promise<ProjectFile[]> {
  const sessionKey = `${projectId}:${projectOwnerToken}`;
  const refresh = async (): Promise<ProjectFile[]> => {
    const files = await fileApi.list(projectId);
    const ownsProject = () => projectOpenRequestToken === projectOwnerToken && useProjectStore.getState().currentProject?.id === projectId;
    if (!ownsProject()) return files;
    // A newer mutation may have completed while this snapshot was in flight.
    // Let that mutation's queued refresh publish the authoritative result.
    if (fileDurableCompletionVersions.get(sessionKey) !== completionVersion) return files;
    if (files.some(file => file.project_id !== projectId)) {
      throw new Error('Loaded files belong to another project');
    }
    useProjectStore.setState({ files });
    return files;
  };
  const previous = fileRefreshTails.get(sessionKey);
  const next = previous ? previous.then(refresh, refresh) : refresh();
  fileRefreshTails.set(sessionKey, next);
  const cleanup = () => {
    if (fileRefreshTails.get(sessionKey) === next) fileRefreshTails.delete(sessionKey);
  };
  void next.then(cleanup, cleanup);
  return next;
}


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
  importFile: (filePath: string, owner?: ImportRequestOwner) => Promise<ImportOperationResult>;
  reimportFile: (fileId: string, owner?: { projectId: string; fileId: string }) => Promise<ImportOperationResult>;
  isImportOperationOwned: (operationToken: string, projectId: string, fileId?: string) => boolean;
  getProjectSessionToken: () => number;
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
        projectPendingOperations += 1;
        const finish = () => {
          projectPendingOperations = Math.max(0, projectPendingOperations - 1);
          if (projectPendingOperations === 0 && projectFileOperationsPending === 0) set({ isLoading: false });
        };
        const requestToken = ++projectListRequestToken;
        const mutationToken = projectMutationRequestToken;
        const durableCompletionToken = projectDurableCompletionToken;
        set({ isLoading: true, error: null });
        try {
          const projects = await projectApi.list();
          if (requestToken !== projectListRequestToken || mutationToken !== projectMutationRequestToken || durableCompletionToken !== projectDurableCompletionToken) { finish(); return; }
          set({ projects });
          finish();
        } catch (error) {
          if (requestToken !== projectListRequestToken || mutationToken !== projectMutationRequestToken || durableCompletionToken !== projectDurableCompletionToken) { finish(); return; }
          set({
            error: error instanceof Error ? error.message : 'Failed to load projects',
          });
          finish();
        }
      },

      // Create a new project
      createProject: async (name, sourceLang, targetLang, path) => {
        projectPendingOperations += 1;
        const finish = () => {
          projectPendingOperations = Math.max(0, projectPendingOperations - 1);
          if (projectPendingOperations === 0 && projectFileOperationsPending === 0) set({ isLoading: false });
        };
        const requestToken = ++projectOpenRequestToken;
        const mutationToken = ++projectMutationRequestToken;
        projectListRequestToken += 1;
        projectFileRequestToken += 1;
        // Invalidate the editor before the new project becomes visible. This
        // keeps a late segment/context completion from authorizing the old
        // project's rows during the transition.
        useEditorStore.getState().clearSelectionOwnership();
        useTmStore.getState().clearMatches();
        useTmStore.getState().clearConcordance();
        set({ isLoading: true, error: null });
        try {
          const project = await projectApi.create(name, sourceLang, targetLang, path);
          projectDurableCompletionToken += 1;
          const ownsUi = requestToken === projectOpenRequestToken && mutationToken === projectMutationRequestToken;
          set((state) => ({
            projects: state.projects.some(item => item.id === project.id)
              ? state.projects.map(item => item.id === project.id ? project : item)
              : [...state.projects, project],
            ...(ownsUi ? {
              currentProject: project,
              currentFile: null,
              files: [], // New project has no files
            } : {}),
          }));
          finish();
          // Return durable success even when a newer open/create owns the UI;
          // callers decide whether their continuation is still relevant.
          return project;
        } catch (error) {
          if (requestToken !== projectOpenRequestToken || mutationToken !== projectMutationRequestToken) {
            finish();
            throw error;
          }
          set({
            error: error instanceof Error ? error.message : 'Failed to create project',
          });
          finish();
          throw error;
        }
      },

      // Open an existing project
      openProject: async (id) => {
        projectPendingOperations += 1;
        const finish = () => {
          projectPendingOperations = Math.max(0, projectPendingOperations - 1);
          if (projectPendingOperations === 0 && projectFileOperationsPending === 0) set({ isLoading: false });
        };
        const requestToken = ++projectOpenRequestToken;
        projectListRequestToken += 1;
        projectFileRequestToken += 1;
        // Opening a project is a synchronous ownership boundary even though
        // fetching the project/files is asynchronous.
        useEditorStore.getState().clearSelectionOwnership();
        useTmStore.getState().clearMatches();
        useTmStore.getState().clearConcordance();
        set({ isLoading: true, error: null });
        try {
          const project = await projectApi.get(id);
          if (project) {
            if (requestToken !== projectOpenRequestToken) { finish(); return; }
            // Load project files
            const files = await fileApi.list(id);
            if (requestToken !== projectOpenRequestToken) { finish(); return; }
            set({
              currentProject: project,
              currentFile: null,
              files,
            });
            finish();
          } else {
            if (requestToken !== projectOpenRequestToken) { finish(); return; }
            set({
              error: 'Project not found',
            });
            finish();
          }
        } catch (error) {
          if (requestToken !== projectOpenRequestToken) { finish(); return; }
          set({
            error: error instanceof Error ? error.message : 'Failed to open project',
          });
          finish();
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
        useTmStore.getState().clearConcordance();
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
        projectPendingOperations += 1;
        const finish = () => {
          projectPendingOperations = Math.max(0, projectPendingOperations - 1);
          if (projectPendingOperations === 0 && projectFileOperationsPending === 0) set({ isLoading: false });
        };
        const mutationToken = ++projectMutationRequestToken;
        const projectOwnerToken = projectOpenRequestToken;
        const ownsUi = () => mutationToken === projectMutationRequestToken && projectOwnerToken === projectOpenRequestToken;
        const current = get().currentProject;
        if (current?.id === project.id && JSON.stringify(current.settings) !== JSON.stringify(project.settings)) {
          // Settings are an ownership boundary for TM/concordance requests,
          // even while the project update is still awaiting the backend.
          useTmStore.getState().clearMatches();
          useTmStore.getState().clearConcordance();
        }
        set({ isLoading: true, error: null });
        try {
          await projectApi.update(project);
          projectDurableCompletionToken += 1;
          const ownsCurrent = ownsUi();
          set((state) => ({
            projects: state.projects.map((p) =>
              p.id === project.id ? project : p
            ),
            currentProject:
              ownsCurrent && state.currentProject?.id === project.id
                ? project
                : state.currentProject,
          }));
          finish();
        } catch (error) {
          if (ownsUi()) set({
              error: error instanceof Error ? error.message : 'Failed to update project',
            });
          finish();
        }
      },

      // Delete project
      deleteProject: async (id) => {
        projectPendingOperations += 1;
        const finish = () => {
          projectPendingOperations = Math.max(0, projectPendingOperations - 1);
          if (projectPendingOperations === 0 && projectFileOperationsPending === 0) set({ isLoading: false });
        };
        const mutationToken = ++projectMutationRequestToken;
        const projectOwnerToken = projectOpenRequestToken;
        const ownsUi = () => mutationToken === projectMutationRequestToken && projectOwnerToken === projectOpenRequestToken;
        set({ isLoading: true, error: null });
        try {
          await projectApi.delete(id);
          projectDurableCompletionToken += 1;
          const ownsCurrent = ownsUi();
          set((state) => ({
            projects: state.projects.filter((p) => p.id !== id),
            currentProject:
              ownsCurrent && state.currentProject?.id === id ? null : state.currentProject,
          }));
          finish();
        } catch (error) {
          if (ownsUi()) set({
              error: error instanceof Error ? error.message : 'Failed to delete project',
            });
          finish();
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
      importFile: async (filePath, owner) => {
        const { currentProject } = get();
        if (!currentProject) throw new Error('No project open');
        if (owner && (owner.projectId !== currentProject.id || owner.sessionToken !== projectOpenRequestToken)) {
          return { file_id: '', filename: filePath.split(/[\\/]/).pop() || filePath, segment_count: 0, owned: false, operationToken: `${owner.sessionToken}:stale` };
        }

        const projectId = currentProject.id;
        const projectOwnerToken = projectOpenRequestToken;
        const requestToken = ++projectFileRequestToken;
        const operationToken = `${projectOwnerToken}:${requestToken}`;
        projectFileOperationsPending += 1;
        let settled = false;
        const ownsRequest = () =>
          requestToken === projectFileRequestToken &&
          projectOpenRequestToken === projectOwnerToken &&
          get().currentProject?.id === projectId;
        const settle = () => {
          if (settled) return;
          settled = true;
          projectFileOperationsPending = Math.max(0, projectFileOperationsPending - 1);
          if (projectFileOperationsPending === 0 && projectPendingOperations === 0 && ownsRequest()) set({ isLoading: false });
        };

        set({ isLoading: true, error: null });
        try {
          const result = await fileApi.import(projectId, filePath);
          const sessionKey = `${projectId}:${projectOwnerToken}`;
          const completionVersion = (fileDurableCompletionVersions.get(sessionKey) ?? 0) + 1;
          fileDurableCompletionVersions.set(sessionKey, completionVersion);
          // Every durable success gets a serialized authoritative refresh. A
          // newer UI request may own loading, but must not suppress this
          // project's canonical file-list reconciliation.
          let files: ProjectFile[];
          try {
            files = await refreshProjectFilesAfterMutation(projectId, projectOwnerToken, completionVersion);
          } catch {
            // The import itself is durable even if an authoritative refresh
            // fails. Return success with an unowned UI result; the caller may
            // retry/reload without surfacing a false import failure.
            settle();
            return { ...result, owned: false, operationToken };
          }
          const owned = ownsRequest() && files.some(file => file.id === result.file_id && file.project_id === projectId);
          settle();
          return { ...result, owned, operationToken };
        } catch (error) {
          if (!ownsRequest()) {
            settle();
            return {
              file_id: '',
              filename: filePath.split(/[\\/]/).pop() || filePath,
              segment_count: 0,
              owned: false,
              operationToken,
            };
          }
          set({
            error: `${filePath.split(/[\\/]/).pop() || filePath}: ${errorMessage(error, 'Failed to import file')}`,
          });
          settle();
          throw error;
        }
      },

      // Reimport a file (refresh from disk)
      reimportFile: async (fileId: string, owner) => {
        const { currentProject, currentFile } = get();
        if (!currentProject) {
          throw new Error('No project open');
        }
        if (owner && (owner.projectId !== currentProject.id || owner.fileId !== fileId ||
          !get().files.some(file => file.id === fileId && file.project_id === currentProject.id))) {
          throw new Error('Reimport request is stale');
        }

        const projectId = currentProject.id;
        const projectOwnerToken = projectOpenRequestToken;
        const requestToken = ++projectFileRequestToken;
        const operationToken = `${projectOwnerToken}:${requestToken}`;
        projectFileOperationsPending += 1;
        let settled = false;
        const ownsRequest = () =>
          requestToken === projectFileRequestToken &&
          projectOpenRequestToken === projectOwnerToken &&
          get().currentProject?.id === projectId;
        const settle = () => {
          if (settled) return;
          settled = true;
          projectFileOperationsPending = Math.max(0, projectFileOperationsPending - 1);
          if (projectFileOperationsPending === 0 && projectPendingOperations === 0 && ownsRequest()) set({ isLoading: false });
        };

        set({ isLoading: true, error: null });
        try {
          const result = await fileApi.reimport(fileId);
          const sessionKey = `${projectId}:${projectOwnerToken}`;
          const completionVersion = (fileDurableCompletionVersions.get(sessionKey) ?? 0) + 1;
          fileDurableCompletionVersions.set(sessionKey, completionVersion);
          let files: ProjectFile[];
          try {
            files = await refreshProjectFilesAfterMutation(projectId, projectOwnerToken, completionVersion);
          } catch {
            settle();
            return { ...result, owned: false, operationToken };
          }
          settle();

          // If this is the currently selected file, we need to trigger a segment reload
          // This is done by the editorStore listening to file changes
          if (ownsRequest() && currentFile?.id === fileId) {
            // Re-select the file to trigger segment reload
            const updatedFile = files.find(f => f.id === fileId);
            if (updatedFile) {
              set({ currentFile: updatedFile });
            }
          }

          return { ...result, owned: ownsRequest(), operationToken };
        } catch (error) {
          if (!ownsRequest()) {
            settle();
            return {
              file_id: fileId,
              filename: fileId,
              segment_count: 0,
              owned: false,
              operationToken,
            };
          }
          set({
            error: error instanceof Error ? error.message : 'Failed to reimport file',
          });
          settle();
          throw error;
        }
      },

      // Select a file
      selectFile: (file) => {
        projectFileRequestToken += 1;
        const activeProject = get().currentProject;
        useEditorStore.getState().clearSelectionOwnership();
        useTmStore.getState().clearMatches();
        useTmStore.getState().clearConcordance();
        if (!file || !activeProject || file.project_id !== activeProject.id) {
          set({ currentFile: null, isLoading: projectFileOperationsPending === 0 && projectPendingOperations === 0 });
          return;
        }
        set({ currentFile: file, isLoading: projectFileOperationsPending === 0 && projectPendingOperations === 0 });
      },

      isImportOperationOwned: (operationToken, projectId, fileId) => {
        const [ownerToken, requestToken] = operationToken.split(':').map(Number);
        const ownsProjectSession = Number.isFinite(ownerToken) &&
          ownerToken === projectOpenRequestToken &&
          get().currentProject?.id === projectId;
        if (!ownsProjectSession) return false;
        // A successful import intentionally selects its returned file. That
        // selection increments the file-request token, so after selection the
        // stable project session plus exact current file is the ownership
        // proof; before selection require the original request token.
        const selectedFile = get().currentFile;
        return fileId
          ? selectedFile?.id === fileId && selectedFile.project_id === projectId
          : Number.isFinite(requestToken) && requestToken === projectFileRequestToken;
      },

      getProjectSessionToken: () => projectOpenRequestToken,

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'project-store' }
  )
);
