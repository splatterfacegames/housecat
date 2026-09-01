import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import { gitApi } from '../lib/api';
import type { ChangeSummary } from '../types';

interface GitState {
  summary: ChangeSummary | null;
  summaryProjectId: string | null;
  isLoading: boolean;
  error: string | null;
  loadChanges: (projectId: string) => Promise<void>;
  stage: (segmentIds: string[]) => Promise<void>;
  unstage: (segmentIds: string[]) => Promise<void>;
  checkpoint: (projectId: string, message: string) => Promise<string | null>;
  clearError: () => void;
}

const errorText = (error: unknown): string => error instanceof Error ? error.message : String(error);

export const useGitStore = create<GitState>()(devtools((set, get) => ({
  summary: null, summaryProjectId: null, isLoading: false, error: null,
  loadChanges: async (projectId) => {
    set({ isLoading: true, error: null });
    try { set({ summary: await gitApi.getUncommittedChanges(projectId), summaryProjectId: projectId, isLoading: false }); }
    catch (error) { set({ error: errorText(error), isLoading: false }); }
  },
  stage: async (segmentIds) => { await gitApi.stageSegments(segmentIds); },
  unstage: async (segmentIds) => { await gitApi.unstageSegments(segmentIds); },
  checkpoint: async (projectId, message) => {
    set({ isLoading: true, error: null });
    try {
      const current = get().summaryProjectId === projectId && get().summary
        ? get().summary as ChangeSummary
        : await gitApi.getUncommittedChanges(projectId);
      const unstaged = current.changes.filter(change => !change.staged).map(change => change.segment_id);
      if (unstaged.length > 0) await gitApi.stageSegments(unstaged);
      if (current.changes.length === 0) { set({ summary: current, summaryProjectId: projectId, isLoading: false }); return null; }
      const commitId = await gitApi.commitTranslationChanges(projectId, message);
      set({ summary: await gitApi.getUncommittedChanges(projectId), summaryProjectId: projectId, isLoading: false });
      return commitId;
    } catch (error) { set({ error: errorText(error), isLoading: false }); return null; }
  },
  clearError: () => set({ error: null }),
}), { name: 'git-store' }));
