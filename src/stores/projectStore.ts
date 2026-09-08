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
  /** Durable backend success whose authoritative file refresh could not be
   * published for the current session. */
  reconciliationPending?: boolean;
};
export type ImportRequestOwner = { projectId: string; sessionToken: number };
export type CreateProjectResult = Project & { operationToken?: number };

export interface ProjectProgress { segment: number; word: number; }

let projectOpenRequestToken = 0;
let projectListRequestToken = 0;
let projectFileRequestToken = 0;
let activeImportOperationToken: string | null = null;
const importSelectionRequestTokens = new Map<string, number>();
let projectFileOperationsPending = 0;
let projectPendingOperations = 0;
// Refresh queues belong to a project session, not merely a project ID. A
// detached A-session refresh must never block a later A session after
// A→B→A, even though the durable project identity is the same.
const fileRefreshTails = new Map<string, Promise<FileRefreshResult>>();
const fileDurableCompletionVersions = new Map<string, number>();
// List reads must not roll back a successful durable project mutation that
// started after the read.  This is intentionally separate from list ordering.
let projectMutationRequestToken = 0;
let projectDurableCompletionToken = 0;

/** A project is about to be replaced, and by what. */
export interface ProjectTransition {
  fromProjectId: string | null;
  toProjectId: string | null;
  kind: 'open' | 'create' | 'close' | 'delete';
}

const beforeProjectTransition = new Set<(transition: ProjectTransition) => Promise<void>>();

/**
 * Run something after the current project's work is persisted but before it is
 * replaced — releasing an owned native session, for instance. A hook that
 * throws aborts the transition, leaving the current project in place, because
 * a session owner that could not release must not be left pointing at a
 * project that is no longer open.
 */
export function registerBeforeProjectTransition(
  hook: (transition: ProjectTransition) => Promise<void>,
): () => void {
  beforeProjectTransition.add(hook);
  return () => {
    beforeProjectTransition.delete(hook);
  };
}

/**
 * Run a transition with the workspace marked busy.
 *
 * Deliberately not a queue. Overlapping opens are resolved here by session
 * token — a late loader recognises it has been superseded and declines to
 * publish — and serializing transitions would replace that with ordering,
 * discarding the races this store was hardened against.
 */
export async function withProjectTransition<T>(operation: () => Promise<T>): Promise<T> {
  useProjectStore.setState({ isTransitioning: true });
  try {
    return await operation();
  } finally {
    useProjectStore.setState({ isTransitioning: false });
  }
}

function assertDraftSaved(): void {
  if (useEditorStore.getState().isDirty) {
    throw new Error('Save the current draft before changing projects');
  }
}

/**
 * Persist the open draft, then let every hook release what it owns. Checked
 * again after each hook: a hook that reopened an editor must not smuggle an
 * unsaved draft past the transition.
 *
 * Called *before* `openProject`, `createProject` or `deleteProject`, never
 * inside them. Those actions establish ownership synchronously - the token
 * bump has to happen before any await, so that a `closeProject` racing behind
 * it supersedes correctly - and awaiting hooks inside would break that
 * boundary. Persisting and releasing first is also the right order regardless:
 * a draft must reach disk while the project that owns it is still open.
 */
export async function prepareProjectTransition(
  kind: ProjectTransition['kind'],
  toProjectId: string | null,
): Promise<void> {
  // Only a dirty draft needs persisting. Demanding a successful save
  // unconditionally would abort every transition made with nothing open,
  // since saveSegment reports false when there is nothing to write.
  if (useEditorStore.getState().isDirty && !(await useEditorStore.getState().saveSegment())) {
    throw new Error(useEditorStore.getState().error || 'Failed to save the current draft');
  }
  assertDraftSaved();
  const transition: ProjectTransition = {
    kind,
    fromProjectId: useProjectStore.getState().currentProject?.id ?? null,
    toProjectId,
  };
  for (const hook of beforeProjectTransition) {
    await hook(transition);
    assertDraftSaved();
  }
}

interface FileRefreshResult { files: ProjectFile[]; published: boolean; }

function refreshProjectFilesAfterMutation(projectId: string, projectOwnerToken: number, completionVersion: number): Promise<FileRefreshResult> {
  const sessionKey = `${projectId}:${projectOwnerToken}`;
  const refresh = async (): Promise<FileRefreshResult> => {
    const files = await fileApi.list(projectId);
    const ownsProject = () => projectOpenRequestToken === projectOwnerToken && useProjectStore.getState().currentProject?.id === projectId;
    if (!ownsProject()) return { files, published: false };
    // A newer mutation may have completed while this snapshot was in flight.
    // Let that mutation's queued refresh publish the authoritative result.
    if (fileDurableCompletionVersions.get(sessionKey) !== completionVersion) return { files, published: false };
    if (files.some(file => file.project_id !== projectId)) {
      throw new Error('Loaded files belong to another project');
    }
    useProjectStore.setState({ files });
    return { files, published: true };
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
  /** A project transition is running; the workspace freezes while it does. */
  isTransitioning: boolean;
  error: string | null;

  // Actions
  loadProjects: () => Promise<void>;
  createProject: (
    name: string,
    sourceLang: string,
    targetLang: string,
    path: string
  ) => Promise<CreateProjectResult>;
  openProject: (id: string) => Promise<void>;
  refreshStats: () => Promise<void>;
  closeProject: () => void;
  updateProject: (project: Project) => Promise<void>;
  deleteProject: (id: string) => Promise<void>;
  backupProject: (projectId: string, destination: string) => Promise<void>;
  restoreProject: (archive: string, destination?: string) => Promise<string>;
  
  // File actions
  importFile: (filePath: string, owner?: ImportRequestOwner) => Promise<ImportOperationResult>;
  reimportFile: (fileId: string, owner?: { projectId: string; fileId: string }) => Promise<ImportOperationResult>;
  isImportOperationOwned: (operationToken: string, projectId: string, fileId?: string) => boolean;
  getProjectSessionToken: () => number;
  /** Re-read the file list, for when another window changed it. */
  refreshFiles: () => Promise<void>;
  selectFile: (file: ProjectFile | null, importOperationToken?: string) => void;
  
  // Utility
  clearError: () => void;
}

export const useProjectStore = create<ProjectState>()(
  devtools(
    (set, get) => ({
      // Initial state
      projects: [],
      isTransitioning: false,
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
        const durableCompletionToken = projectDurableCompletionToken;
        set({ isLoading: true, error: null });
        try {
          const projects = await projectApi.list();
          if (requestToken !== projectListRequestToken || durableCompletionToken !== projectDurableCompletionToken) { finish(); return; }
          set({ projects });
          finish();
        } catch (error) {
          if (requestToken !== projectListRequestToken || durableCompletionToken !== projectDurableCompletionToken) { finish(); return; }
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
        activeImportOperationToken = null;
        const mutationToken = ++projectMutationRequestToken;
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
            ...(ownsUi ? { error: null } : {}),
          }));
          finish();
          // Return durable success even when a newer open/create owns the UI;
          // callers decide whether their continuation is still relevant.
          // Carry the exact open/session lineage to callers.  The durable
          // project remains useful even if its UI ownership was superseded,
          // while canonical store rows retain the backend shape.
          return { ...project, operationToken: requestToken };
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
        activeImportOperationToken = null;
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
        activeImportOperationToken = null;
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
        const ownsProjectSession = () => projectOwnerToken === projectOpenRequestToken && get().currentProject?.id === project.id;
        const ownsUi = () => mutationToken === projectMutationRequestToken && ownsProjectSession();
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
          // A newer unrelated mutation must not prevent an active project's
          // durable update from reconciling the current project.  UI error
          // ownership remains operation-specific, but current identity is
          // session/project scoped.
          const ownsCurrent = ownsProjectSession();
          set((state) => ({
            projects: state.projects.map((p) =>
              p.id === project.id ? project : p
            ),
            currentProject:
              ownsCurrent && state.currentProject?.id === project.id
                ? project
                : state.currentProject,
            // Error/UI publication remains owned by the latest mutation;
            // durable canonical/current reconciliation above is independent.
            ...(ownsUi() ? { error: null } : {}),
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
        const ownsProjectSession = () => projectOwnerToken === projectOpenRequestToken && get().currentProject?.id === id;
        const ownsUi = () => mutationToken === projectMutationRequestToken && ownsProjectSession();
        set({ isLoading: true, error: null });
        try {
          await projectApi.delete(id);
          projectDurableCompletionToken += 1;
          const ownsCurrent = ownsProjectSession();
          set((state) => ({
            projects: state.projects.filter((p) => p.id !== id),
            ...(ownsCurrent && state.currentProject?.id === id ? {
              currentProject: null,
              currentFile: null,
              files: [],
            } : {}),
            ...(ownsUi() ? { error: null } : {}),
          }));
          finish();
        } catch (error) {
          if (ownsUi()) set({
              error: error instanceof Error ? error.message : 'Failed to delete project',
            });
          finish();
        }
      },

      backupProject: async (projectId, destination) => {
        if (get().currentProject?.id !== projectId) {
          throw new Error('The selected project is no longer active');
        }
        await projectApi.backup(projectId, destination);
      },

      restoreProject: async (archive, destination) => {
        const restoredId = destination
          ? await projectApi.restorePortable(archive, destination)
          : await projectApi.restore(archive);
        // Refresh only after durable backend success. A restore never silently
        // replaces the currently edited project; the caller may explicitly
        // open the returned ID when its UI session still owns the action.
        await get().loadProjects();
        return restoredId;
      },

      // Re-read progress counters for the open project
      refreshStats: async () => {
        const { currentProject } = get();
        if (!currentProject) return;
        const projectSessionToken = projectOpenRequestToken;
        try {
          const stats = await projectApi.getStats(currentProject.id);
          set((state) => ({
            currentProject:
              state.currentProject && state.currentProject.id === currentProject.id && projectOpenRequestToken === projectSessionToken
                ? { ...state.currentProject, stats }
                : state.currentProject,
            projects: state.projects.map((p) =>
              p.id === currentProject.id && projectOpenRequestToken === projectSessionToken ? { ...p, stats } : p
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
        activeImportOperationToken = operationToken;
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
          // Loading is a shared counter-derived concern.  A stale operation
          // still owns one of the counters, so its settlement must be able to
          // clear the spinner when it is the final operation even after a
          // newer file request has taken ownership of the UI.
          if (projectFileOperationsPending === 0 && projectPendingOperations === 0) set({ isLoading: false });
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
            const refreshed = await refreshProjectFilesAfterMutation(projectId, projectOwnerToken, completionVersion);
            files = refreshed.files;
            if (!refreshed.published) {
              settle();
              return { ...result, owned: false, reconciliationPending: true, operationToken };
            }
          } catch {
            // The import itself is durable even if an authoritative refresh
            // fails. Return success with an unowned UI result; the caller may
            // retry/reload without surfacing a false import failure.
            settle();
            return { ...result, owned: false, reconciliationPending: true, operationToken };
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
        activeImportOperationToken = operationToken;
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
          if (projectFileOperationsPending === 0 && projectPendingOperations === 0) set({ isLoading: false });
        };

        set({ isLoading: true, error: null });
        try {
          const result = await fileApi.reimport(fileId);
          const sessionKey = `${projectId}:${projectOwnerToken}`;
          const completionVersion = (fileDurableCompletionVersions.get(sessionKey) ?? 0) + 1;
          fileDurableCompletionVersions.set(sessionKey, completionVersion);
          let files: ProjectFile[];
          try {
            const refreshed = await refreshProjectFilesAfterMutation(projectId, projectOwnerToken, completionVersion);
            files = refreshed.files;
            if (!refreshed.published) {
              settle();
              return { ...result, owned: false, reconciliationPending: true, operationToken };
            }
          } catch {
            settle();
            return { ...result, owned: false, reconciliationPending: true, operationToken };
          }
          settle();

          // If this is the currently selected file, refresh its exact row. If
          // the authoritative list omitted it, clear the detached selection
          // instead of returning an owned continuation for a stale file.
          const updatedFile = files.find(f => f.id === fileId);
          if (ownsRequest() && currentFile?.id === fileId) {
            set({ currentFile: updatedFile ?? null });
          }

          return { ...result, owned: ownsRequest() && Boolean(updatedFile), operationToken };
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

      // Re-read the file list for the open project.
      //
      // Guarded by the same session token the import path uses: a refresh that
      // began under a previous project session must never publish into a newer
      // one, which is how a file imported in another window used to appear
      // under the wrong project.
      refreshFiles: async () => {
        const project = get().currentProject;
        if (!project) return;
        const projectOwnerToken = projectOpenRequestToken;
        const request = ++projectFileRequestToken;
        try {
          const files = await fileApi.list(project.id);
          if (
            request !== projectFileRequestToken ||
            projectOwnerToken !== projectOpenRequestToken ||
            get().currentProject?.id !== project.id
          ) {
            return;
          }
          if (files.some(file => file.project_id !== project.id)) {
            throw new Error('Loaded files belong to another project');
          }
          set({ files });
        } catch (error) {
          if (request !== projectFileRequestToken || projectOwnerToken !== projectOpenRequestToken) return;
          set({ error: error instanceof Error ? error.message : 'Failed to refresh files' });
        }
      },

      // Select a file
      selectFile: (file, importOperationToken) => {
        projectFileRequestToken += 1;
        if (importOperationToken) importSelectionRequestTokens.set(importOperationToken, projectFileRequestToken);
        const activeProject = get().currentProject;
        useEditorStore.getState().clearSelectionOwnership(true);
        useTmStore.getState().clearMatches();
        useTmStore.getState().clearConcordance();
        if (!file || !activeProject || file.project_id !== activeProject.id) {
          set({ currentFile: null, isLoading: projectFileOperationsPending > 0 || projectPendingOperations > 0 });
          return;
        }
        set({ currentFile: file, isLoading: projectFileOperationsPending > 0 || projectPendingOperations > 0 });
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
          ? activeImportOperationToken === operationToken &&
            importSelectionRequestTokens.get(operationToken) === projectFileRequestToken &&
            selectedFile?.id === fileId && selectedFile.project_id === projectId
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
